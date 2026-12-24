//! The data directory: loading the ledger from disk and writing changes back.
//!
//! Every write goes through [`DataDir::update`] (or [`DataDir::rebuild`]): take the lock, read the
//! files, apply the change in memory, render, and write back only the files whose contents
//! changed. Files are replaced atomically (temporary file, `fsync`, rename).

use std::{
    collections::BTreeSet,
    fs::{self, File, OpenOptions, TryLockError},
    io::{self, Write},
    path::{Path, PathBuf},
    thread,
    time::{Duration, Instant},
};

use crate::{
    tsv::{FileName, Files},
    Ledger, LedgerError, Problem, Shortcut,
};

const LOCK_FILE: &str = ".fernico.lock";
const DEFAULT_LOCK_TIMEOUT: Duration = Duration::from_secs(5);
const LOCK_RETRY: Duration = Duration::from_millis(50);

/// Reading or writing the data directory failed.
#[derive(thiserror::Error, Debug)]
pub enum StoreError {
    #[error("{path}: {source}")]
    Io { path: PathBuf, source: io::Error },

    #[error("the data files have problems:\n{}", list(.0))]
    Invalid(Vec<Problem>),

    #[error("another Fernico process is writing to {0}; try again")]
    Locked(PathBuf),

    #[error(transparent)]
    Ledger(#[from] LedgerError),
}

fn list(problems: &[Problem]) -> String {
    problems
        .iter()
        .map(|problem| format!("  {problem}"))
        .collect::<Vec<_>>()
        .join("\n")
}

/// The files a write changed.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Changes {
    pub written: Vec<String>,
    pub removed: Vec<String>,
}

impl Changes {
    pub fn is_empty(&self) -> bool {
        self.written.is_empty() && self.removed.is_empty()
    }
}

/// Holds the write lock of a data directory until dropped.
#[derive(Debug)]
pub struct Lock {
    _file: File,
}

/// A directory with Fernico's data files.
#[derive(Debug, Clone)]
pub struct DataDir {
    path: PathBuf,
    lock_timeout: Duration,
}

impl DataDir {
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self {
            path: path.into(),
            lock_timeout: DEFAULT_LOCK_TIMEOUT,
        }
    }

    /// How long to wait for another process to finish writing. Defaults to 5 seconds.
    pub fn with_lock_timeout(self, lock_timeout: Duration) -> Self {
        Self {
            lock_timeout,
            ..self
        }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Reads every Fernico file in the directory. Other files are ignored. A missing directory
    /// reads as empty.
    pub fn read_files(&self) -> Result<Files, StoreError> {
        let mut files = Files::new();
        let listing = match fs::read_dir(&self.path) {
            Ok(listing) => listing,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(files),
            Err(error) => return Err(self.io_error(&self.path, error)),
        };

        let mut problems = Vec::new();
        for item in listing {
            let item = item.map_err(|e| self.io_error(&self.path, e))?;
            let Some(name) = item.file_name().to_str().map(String::from) else {
                continue;
            };
            if FileName::parse(&name).is_none() {
                continue;
            }
            let path = item.path();
            if !path.is_file() {
                continue;
            }
            match fs::read_to_string(&path) {
                Ok(text) => {
                    files.insert(name, text);
                }
                Err(error) if error.kind() == io::ErrorKind::InvalidData => {
                    problems.push(Problem::in_file(&name, "the file is not valid UTF-8"));
                }
                Err(error) => return Err(self.io_error(&path, error)),
            }
        }

        if problems.is_empty() {
            Ok(files)
        } else {
            problems.sort();
            Err(StoreError::Invalid(problems))
        }
    }

    /// Loads the ledger, without taking the lock. For reading only: changes go through
    /// [`DataDir::update`].
    pub fn load(&self) -> Result<Ledger, StoreError> {
        Ledger::from_files(&self.read_files()?).map_err(StoreError::Invalid)
    }

    /// Takes the write lock, waiting up to the lock timeout if another process holds it. The
    /// directory is created if it does not exist.
    pub fn lock(&self) -> Result<Lock, StoreError> {
        fs::create_dir_all(&self.path).map_err(|e| self.io_error(&self.path, e))?;
        let path = self.path.join(LOCK_FILE);
        let file = OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .open(&path)
            .map_err(|e| self.io_error(&path, e))?;

        let deadline = Instant::now() + self.lock_timeout;
        loop {
            match file.try_lock() {
                Ok(()) => return Ok(Lock { _file: file }),
                Err(TryLockError::WouldBlock) if Instant::now() < deadline => {
                    thread::sleep(LOCK_RETRY)
                }
                Err(TryLockError::WouldBlock) => return Err(StoreError::Locked(self.path.clone())),
                Err(TryLockError::Error(error)) => return Err(self.io_error(&path, error)),
            }
        }
    }

    /// Applies a change to the ledger and writes the files it affects, all under the lock. If the
    /// change fails, nothing is written.
    ///
    /// Every write also brings derived data that is out of date (account files, Previous balance
    /// lines) back in line with the month files.
    pub fn update<T>(
        &self,
        change: impl FnOnce(&mut Ledger) -> Result<T, LedgerError>,
    ) -> Result<(T, Changes), StoreError> {
        let _lock = self.lock()?;
        let files = self.read_files()?;
        let mut ledger = Ledger::from_files(&files).map_err(StoreError::Invalid)?;
        let before = shortcuts(&ledger);
        let result = change(&mut ledger)?;
        let changes = self.save(&files, &before, &ledger, false)?;
        Ok((result, changes))
    }

    /// Regenerates all derived data from `accounts.tsv` and the month files: sorts accounts
    /// by shortcut and entries by day, fills in missing months, rewrites every account file and Previous balance line, and
    /// removes account files of accounts that are no longer in `accounts.tsv`.
    ///
    /// Refuses to run, writing nothing, if the month files have problems. Running it twice in a
    /// row changes nothing the second time.
    pub fn rebuild(&self) -> Result<Changes, StoreError> {
        let _lock = self.lock()?;
        let files = self.read_files()?;
        let ledger = Ledger::from_files(&files).map_err(StoreError::Invalid)?;
        let before = shortcuts(&ledger);
        self.save(&files, &before, &ledger, true)
    }

    /// Writes the files that differ from what is on disk.
    ///
    /// Account files that are not rendered any more are removed if their account was removed by
    /// this change, or always when `prune` is set (rebuild). Month files are never removed.
    ///
    /// Order: month files, then account files, then removals, so that an interrupted write leaves
    /// the real data either fully old or fully new and only derived data out of date.
    /// `accounts.tsv` goes first when accounts were added (so new entries never point to an
    /// unknown account) and last otherwise (so removed accounts disappear only at the end).
    fn save(
        &self,
        on_disk: &Files,
        before: &BTreeSet<Shortcut>,
        ledger: &Ledger,
        prune: bool,
    ) -> Result<Changes, StoreError> {
        let rendered = ledger.render();
        let after = shortcuts(ledger);

        let mut to_write: Vec<(FileName, &str, &str)> = rendered
            .iter()
            .filter(|(name, text)| on_disk.get(*name) != Some(*text))
            .filter_map(|(name, text)| Some((FileName::parse(name)?, name.as_str(), text.as_str())))
            .collect();
        to_write.sort_by(|a, b| a.0.cmp(&b.0));

        let to_remove: Vec<&str> = on_disk
            .keys()
            .filter(|name| !rendered.contains_key(*name))
            .filter(|name| match FileName::parse(name) {
                Some(FileName::Account(shortcut, _)) => {
                    prune || (before.contains(&shortcut) && !after.contains(&shortcut))
                }
                _ => false,
            })
            .map(String::as_str)
            .collect();

        let accounts_first = !after.is_subset(before);
        let (accounts, others): (Vec<_>, Vec<_>) = to_write
            .into_iter()
            .partition(|(name, _, _)| *name == FileName::Accounts);

        let mut changes = Changes::default();
        if accounts_first {
            self.write_all(&accounts, &mut changes)?;
        }
        self.write_all(&others, &mut changes)?;
        for name in to_remove {
            let path = self.path.join(name);
            fs::remove_file(&path).map_err(|e| self.io_error(&path, e))?;
            changes.removed.push(name.to_string());
        }
        if !accounts_first {
            self.write_all(&accounts, &mut changes)?;
        }
        if !changes.is_empty() {
            self.sync_dir()?;
        }
        Ok(changes)
    }

    fn write_all(
        &self,
        files: &[(FileName, &str, &str)],
        changes: &mut Changes,
    ) -> Result<(), StoreError> {
        for (_, name, text) in files {
            self.write_atomic(name, text)?;
            changes.written.push(name.to_string());
        }
        Ok(())
    }

    fn write_atomic(&self, name: &str, text: &str) -> Result<(), StoreError> {
        let temporary = self.path.join(format!(".{name}.tmp"));
        let target = self.path.join(name);
        let write = || -> io::Result<()> {
            let mut file = File::create(&temporary)?;
            file.write_all(text.as_bytes())?;
            file.sync_all()
        };
        write().map_err(|e| self.io_error(&temporary, e))?;
        fs::rename(&temporary, &target).map_err(|e| self.io_error(&target, e))
    }

    fn sync_dir(&self) -> Result<(), StoreError> {
        File::open(&self.path)
            .and_then(|dir| dir.sync_all())
            .map_err(|e| self.io_error(&self.path, e))
    }

    fn io_error(&self, path: &Path, source: io::Error) -> StoreError {
        StoreError::Io {
            path: path.to_path_buf(),
            source,
        }
    }
}

fn shortcuts(ledger: &Ledger) -> BTreeSet<Shortcut> {
    ledger
        .accounts()
        .iter()
        .map(|account| account.shortcut().clone())
        .collect()
}
