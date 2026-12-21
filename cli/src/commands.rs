//! What each command does (PRD §9).

use std::{
    fmt,
    io::{self, BufRead, IsTerminal, Write},
    process::ExitCode,
};

use chrono::{Local, NaiveDate};
use fernico_core::{
    verify, Account, DataDir, Description, Entry, Kind, Ledger, LedgerError, Scope, Shortcut,
    StoreError, ValidationError, YearMonth,
};

use crate::args::{AccountArgs, AccountCommand, Commands, EntryArgs, RemoveArgs, TransferArgs};

/// Why a command failed, and with which exit code.
#[derive(Debug)]
pub enum Failure {
    /// Bad input, a refused change or a declined confirmation (exit code 1).
    Usage(String),
    /// The data files have problems (exit code 2).
    Data(String),
    /// Reading or writing the files failed, or another process holds the lock (exit code 3).
    Io(String),
}

impl Failure {
    pub const USAGE: u8 = 1;
    pub const DATA: u8 = 2;
    pub const IO: u8 = 3;

    pub fn exit_code(&self) -> ExitCode {
        ExitCode::from(match self {
            Self::Usage(_) => Self::USAGE,
            Self::Data(_) => Self::DATA,
            Self::Io(_) => Self::IO,
        })
    }
}

impl fmt::Display for Failure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Usage(message) | Self::Data(message) | Self::Io(message) => f.write_str(message),
        }
    }
}

impl From<StoreError> for Failure {
    fn from(error: StoreError) -> Self {
        let message = error.to_string();
        match error {
            StoreError::Ledger(_) => Self::Usage(message),
            StoreError::Invalid(_) => Self::Data(message),
            StoreError::Io { .. } | StoreError::Locked(_) => Self::Io(message),
        }
    }
}

impl From<LedgerError> for Failure {
    fn from(error: LedgerError) -> Self {
        Self::Usage(error.to_string())
    }
}

impl From<ValidationError> for Failure {
    fn from(error: ValidationError) -> Self {
        Self::Usage(error.to_string())
    }
}

type Outcome = Result<(), Failure>;

pub fn run(data: &DataDir, command: Option<Commands>) -> Outcome {
    match command {
        None => Err(Failure::Usage(
            "the TUI is not implemented yet; see `fernico --help` for the commands".into(),
        )),
        Some(Commands::Account(command)) => account(data, command),
        Some(Commands::Credit(args)) => add_entry(data, args, Kind::Income),
        Some(Commands::Debit(args)) => add_entry(data, args, Kind::Expense),
        Some(Commands::Transfer(args)) => transfer(data, args),
        Some(Commands::Import(_)) => Err(Failure::Usage(
            "the `import` command is not implemented yet".into(),
        )),
        Some(Commands::Check) => check(data),
        Some(Commands::Rebuild) => rebuild(data),
    }
}

// ----- Accounts -----

fn account(data: &DataDir, command: AccountCommand) -> Outcome {
    match command {
        AccountCommand::Add(AccountArgs {
            shortcut,
            description,
        }) => {
            let account = Account::new(shortcut, &description.join(" "))?;
            let message = format!(
                "Added account {} ({}).",
                account.shortcut(),
                account.description()
            );
            data.update(|ledger| ledger.add_account(account))?;
            println!("{message}");
            Ok(())
        }
        AccountCommand::Ls => {
            let ledger = data.load()?;
            for account in ledger.accounts() {
                println!("{}\t{}", account.shortcut(), account.description());
            }
            if ledger.accounts().is_empty() {
                eprintln!(
                    "No accounts yet. Add one with `fernico account add <shortcut> <description>`."
                );
            }
            Ok(())
        }
        AccountCommand::Edit(AccountArgs {
            shortcut,
            description,
        }) => {
            let description = description.join(" ");
            let (description, _) = data.update(|ledger| {
                ledger.edit_account(&shortcut, &description)?;
                Ok(ledger
                    .account(&shortcut)
                    .expect("just edited")
                    .description()
                    .to_string())
            })?;
            println!("Account {shortcut} is now {description}.");
            Ok(())
        }
        AccountCommand::Rm(args) => remove_account(data, args),
    }
}

fn remove_account(data: &DataDir, RemoveArgs { shortcut, yes }: RemoveArgs) -> Outcome {
    let ledger = data.load()?;
    let usage = ledger.account_usage(&shortcut)?;
    let description = ledger
        .account(&shortcut)
        .expect("usage checked the account")
        .description()
        .to_string();

    if usage.entries > 0 && !yes {
        if !io::stdin().is_terminal() {
            return Err(Failure::Usage(format!(
                "account {shortcut} has {} entries; use --yes to remove it and all its entries",
                usage.entries
            )));
        }
        let files = account_file_count(&ledger, &shortcut);
        eprintln!(
            "Account {shortcut} ({description}) has {} in {}, and {}.",
            plural(usage.entries, "entry", "entries"),
            plural(usage.months, "month", "months"),
            plural(files, "account file", "account files"),
        );
        eprintln!("Removing it deletes all of them. This cannot be undone.");
        eprintln!("Transfers to or from other accounts keep their other half.");
        let question = format!(
            "Delete account '{shortcut}' and its {}?",
            plural(usage.entries, "entry", "entries")
        );
        if !confirm(&question).map_err(|e| Failure::Io(format!("reading the answer: {e}")))? {
            return Err(Failure::Usage("nothing was removed".into()));
        }
    }

    let (removed, _) = data.update(|ledger| ledger.remove_account(&shortcut))?;
    if removed.entries == 0 {
        println!("Removed account {shortcut} ({description}).");
    } else {
        println!(
            "Removed account {shortcut} ({description}) and its {}.",
            plural(removed.entries, "entry", "entries")
        );
    }
    Ok(())
}

fn account_file_count(ledger: &Ledger, shortcut: &Shortcut) -> usize {
    match (ledger.account_start(shortcut), ledger.range()) {
        (Some(start), Some((_, last))) => start.through(last).count(),
        _ => 0,
    }
}

fn confirm(question: &str) -> io::Result<bool> {
    let mut stderr = io::stderr();
    write!(stderr, "{question} [y/N] ")?;
    stderr.flush()?;
    let mut answer = String::new();
    io::stdin().lock().read_line(&mut answer)?;
    Ok(matches!(answer.trim().to_lowercase().as_str(), "y" | "yes"))
}

// ----- Entries -----

fn today() -> NaiveDate {
    Local::now().date_naive()
}

fn add_entry(data: &DataDir, args: EntryArgs, kind: Kind) -> Outcome {
    let entry = Entry {
        date: args.date.unwrap_or_else(today),
        account: args.account,
        description: Description::new(&args.description.join(" "))?,
        tags: args.tags.unwrap_or_default(),
        kind,
        amount: args.value,
    };
    let (lines, _) = data.update(|ledger| {
        let id = ledger.add_entry(entry)?;
        let entry = ledger.entry(id).expect("just added");
        Ok([describe(entry), balance(ledger, &entry.account, id.month)])
    })?;
    println!("{}", lines.join("\n"));
    Ok(())
}

fn transfer(data: &DataDir, args: TransferArgs) -> Outcome {
    let date = args.date.unwrap_or_else(today);
    let (lines, _) = data.update(|ledger| {
        let (out, inc) = ledger.transfer(date, &args.from, &args.to, args.value)?;
        let month = YearMonth::of(date);
        Ok([
            describe(ledger.entry(out).expect("just added")),
            describe(ledger.entry(inc).expect("just added")),
            balance(ledger, &args.from, month),
            balance(ledger, &args.to, month),
        ])
    })?;
    println!("{}", lines.join("\n"));
    Ok(())
}

/// One line describing an entry: `2026-05-03  wallet  expense 25.50  Lunch [food]`.
fn describe(entry: &Entry) -> String {
    let kind = match entry.kind {
        Kind::Income => "income ",
        Kind::Expense => "expense",
    };
    let tags = if entry.tags.is_empty() {
        String::new()
    } else {
        format!(" [{}]", entry.tags)
    };
    format!(
        "{}  {}  {kind} {}  {}{tags}",
        entry.date, entry.account, entry.amount, entry.description
    )
}

fn balance(ledger: &Ledger, account: &Shortcut, month: YearMonth) -> String {
    let balance = ledger.closing_balance(&Scope::Account(account.clone()), month);
    format!("Balance of {account} at the end of {month}: {balance}")
}

// ----- Maintenance -----

fn check(data: &DataDir) -> Outcome {
    let files = match data.read_files() {
        Ok(files) => files,
        Err(StoreError::Invalid(problems)) => problems_found(&problems)?,
        Err(error) => return Err(error.into()),
    };
    let problems = verify(&files);
    if problems.is_empty() {
        println!("No problems found.");
        Ok(())
    } else {
        problems_found(&problems)
    }
}

fn problems_found<T>(problems: &[fernico_core::Problem]) -> Result<T, Failure> {
    for problem in problems {
        println!("{problem}");
    }
    eprintln!(
        "`fernico rebuild` regenerates account files, Previous balance lines and missing months; \
         problems in accounts.tsv or in month file entries must be fixed by hand."
    );
    Err(Failure::Data(format!(
        "{} found",
        plural(problems.len(), "problem", "problems")
    )))
}

fn rebuild(data: &DataDir) -> Outcome {
    let changes = data.rebuild()?;
    if changes.is_empty() {
        println!("Nothing to rebuild: the files are consistent.");
        return Ok(());
    }
    for name in &changes.written {
        println!("wrote    {name}");
    }
    for name in &changes.removed {
        println!("removed  {name}");
    }
    println!(
        "Rebuilt: wrote {}, removed {}.",
        plural(changes.written.len(), "file", "files"),
        plural(changes.removed.len(), "file", "files")
    );
    Ok(())
}

fn plural(count: usize, one: &str, many: &str) -> String {
    format!("{count} {}", if count == 1 { one } else { many })
}
