//! The ledger engine: the whole data set in memory, and every change to it.
//!
//! The ledger only holds the real data: the accounts, the entries of every month in the ledger
//! range, and where each account's files start. Everything else (Previous balance lines and
//! account files) is derived by [`Ledger::render`].

use std::collections::{BTreeMap, BTreeSet};

use chrono::{Datelike, NaiveDate};

use crate::{
    category::Spellings,
    month::{MAX_YEAR, MIN_YEAR},
    tsv::{self, FileName, Files, ACCOUNTS_FILE},
    Account, Amount, Category, Cents, Description, Entry, Kind, Problem, Report, Shortcut, Tags,
    ValidationError, YearMonth,
};

/// A change to the ledger was refused.
#[derive(thiserror::Error, Debug, Clone, PartialEq, Eq)]
pub enum LedgerError {
    #[error(transparent)]
    Invalid(#[from] ValidationError),

    #[error("account {0} does not exist")]
    UnknownAccount(Shortcut),

    #[error("account {0} already exists")]
    AccountExists(Shortcut),

    #[error("a transfer needs two different accounts")]
    SameAccount,

    #[error("the entry no longer exists; the data changed on disk")]
    EntryNotFound,

    #[error("the entry was changed on disk since it was read")]
    EntryChanged,
}

/// Where an entry is: its month and its position in the month file (from 0, not counting the
/// Previous balance line).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct EntryId {
    pub month: YearMonth,
    pub index: usize,
}

/// What a balance is about: all accounts, or a single one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Scope {
    General,
    Account(Shortcut),
}

impl Scope {
    pub fn includes(&self, entry: &Entry) -> bool {
        match self {
            Self::General => true,
            Self::Account(shortcut) => &entry.account == shortcut,
        }
    }
}

/// How much an account is used.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Usage {
    pub entries: usize,
    pub months: usize,
}

/// All of Fernico's data, in memory.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Ledger {
    /// Sorted by shortcut.
    accounts: Vec<Account>,
    /// Every month of the ledger range, with no gaps. Entries are in day order.
    months: BTreeMap<YearMonth, Vec<Entry>>,
    /// First month of each account's files. Accounts that never had an entry are not here.
    starts: BTreeMap<Shortcut, YearMonth>,
}

impl Ledger {
    /// An empty ledger.
    pub fn new() -> Self {
        Self::default()
    }

    /// Builds the ledger from the contents of the data files.
    ///
    /// Only `accounts.tsv` and the month files are read; account files only tell where each
    /// account's range starts. Accounts are sorted by shortcut, missing months are filled in and
    /// entries are sorted by day (stable), so rendering the result fixes any derived data that is out of date.
    ///
    /// Fails if `accounts.tsv` or a month file has invalid lines, or if an entry belongs to an
    /// account that is not in `accounts.tsv`.
    pub fn from_files(files: &Files) -> Result<Self, Vec<Problem>> {
        let mut problems = Vec::new();
        let mut accounts = files
            .get(ACCOUNTS_FILE)
            .map(|text| tsv::parse_accounts(text, ACCOUNTS_FILE, &mut problems))
            .unwrap_or_default();
        accounts.sort_by(|a, b| a.shortcut().cmp(b.shortcut()));
        let known: BTreeSet<&Shortcut> = accounts.iter().map(Account::shortcut).collect();

        let mut months: BTreeMap<YearMonth, Vec<Entry>> = BTreeMap::new();
        for (name, text) in files {
            let Some(FileName::Month(month)) = FileName::parse(name) else {
                continue;
            };
            let parsed = tsv::parse_month(text, month, name, &mut problems);
            for (line, entry) in &parsed.entries {
                if !known.contains(&entry.account) {
                    problems.push(Problem::at(
                        name,
                        *line,
                        format!("account {} is not in {ACCOUNTS_FILE}", entry.account),
                    ));
                }
            }
            let mut entries: Vec<Entry> = parsed.entries.into_iter().map(|(_, e)| e).collect();
            entries.sort_by_key(|entry| entry.date.day());
            months.insert(month, entries);
        }

        if !problems.is_empty() {
            problems.sort();
            return Err(problems);
        }

        let mut starts: BTreeMap<Shortcut, YearMonth> = BTreeMap::new();
        let bounds = months
            .keys()
            .next()
            .copied()
            .zip(months.keys().next_back().copied());
        if let Some((first, last)) = bounds {
            for month in first.through(last) {
                months.entry(month).or_default();
            }
            let file_starts = files.keys().filter_map(|name| match FileName::parse(name) {
                Some(FileName::Account(shortcut, month))
                    if known.contains(&shortcut) && month >= first && month <= last =>
                {
                    Some((shortcut, month))
                }
                _ => None,
            });
            let entry_starts = months
                .iter()
                .flat_map(|(month, entries)| entries.iter().map(|e| (e.account.clone(), *month)));
            for (shortcut, month) in file_starts.chain(entry_starts) {
                starts
                    .entry(shortcut)
                    .and_modify(|start| *start = (*start).min(month))
                    .or_insert(month);
            }
        }

        Ok(Self {
            accounts,
            months,
            starts,
        })
    }

    /// Every file this ledger is made of, with its contents: `accounts.tsv`, a month file for
    /// every month of the ledger range, and the account files of every account that has them.
    pub fn render(&self) -> Files {
        let mut files = Files::new();
        files.insert(
            ACCOUNTS_FILE.to_string(),
            tsv::render_accounts(&self.accounts),
        );

        let mut balance = Cents::empty();
        for (month, entries) in &self.months {
            files.insert(
                FileName::Month(*month).to_string(),
                tsv::render_month(balance, entries),
            );
            balance += entries.iter().map(Entry::signed).sum::<Cents>();
        }

        let Some((_, last)) = self.range() else {
            return files;
        };
        for (shortcut, start) in &self.starts {
            let mut balance = Cents::empty();
            for month in start.through(last) {
                let entries: Vec<&Entry> = self
                    .entries(month)
                    .iter()
                    .filter(|entry| &entry.account == shortcut)
                    .collect();
                files.insert(
                    FileName::Account(shortcut.clone(), month).to_string(),
                    tsv::render_month(balance, entries.iter().copied()),
                );
                balance += entries.iter().map(|entry| entry.signed()).sum::<Cents>();
            }
        }
        files
    }

    // ----- Queries -----

    /// The accounts, sorted by shortcut.
    pub fn accounts(&self) -> &[Account] {
        &self.accounts
    }

    pub fn account(&self, shortcut: &Shortcut) -> Option<&Account> {
        self.accounts.iter().find(|a| a.shortcut() == shortcut)
    }

    /// The first and last month of the ledger, or `None` if there are no month files.
    pub fn range(&self) -> Option<(YearMonth, YearMonth)> {
        Some((
            *self.months.keys().next()?,
            *self.months.keys().next_back()?,
        ))
    }

    /// The entries of a month, in file order. Empty if the month is outside the ledger range.
    pub fn entries(&self, month: YearMonth) -> &[Entry] {
        self.months.get(&month).map(Vec::as_slice).unwrap_or(&[])
    }

    pub fn entry(&self, id: EntryId) -> Option<&Entry> {
        self.months.get(&id.month)?.get(id.index)
    }

    /// First month of an account's files, if it has any.
    pub fn account_start(&self, shortcut: &Shortcut) -> Option<YearMonth> {
        self.starts.get(shortcut).copied()
    }

    /// How many entries an account has, and in how many months.
    pub fn account_usage(&self, shortcut: &Shortcut) -> Result<Usage, LedgerError> {
        self.require_account(shortcut)?;
        let mut usage = Usage::default();
        for entries in self.months.values() {
            let count = entries.iter().filter(|e| &e.account == shortcut).count();
            if count > 0 {
                usage.entries += count;
                usage.months += 1;
            }
        }
        Ok(usage)
    }

    /// The balance carried into a month: everything in the scope before it.
    pub fn previous_balance(&self, scope: &Scope, month: YearMonth) -> Cents {
        self.sum(scope, self.months.range(..month))
    }

    /// The balance at the end of a month: everything in the scope up to it.
    pub fn closing_balance(&self, scope: &Scope, month: YearMonth) -> Cents {
        self.sum(scope, self.months.range(..=month))
    }

    /// The balance through all months, future-dated entries included.
    pub fn total_balance(&self, scope: &Scope) -> Cents {
        self.sum(scope, self.months.iter())
    }

    fn sum<'a>(
        &self,
        scope: &Scope,
        months: impl Iterator<Item = (&'a YearMonth, &'a Vec<Entry>)>,
    ) -> Cents {
        months
            .flat_map(|(_, entries)| entries)
            .filter(|entry| scope.includes(entry))
            .map(Entry::signed)
            .sum()
    }

    // ----- Categories -----

    /// Every category in use and its parents, by name, with parents before their children.
    pub fn categories(&self) -> Vec<Category> {
        self.spellings(None).into_categories()
    }

    /// The balance of each category from one month to another, both included.
    pub fn report(&self, scope: &Scope, first: YearMonth, last: YearMonth) -> Report {
        let months = (first <= last).then(|| self.months.range(first..=last));
        Report::new(
            months
                .into_iter()
                .flatten()
                .flat_map(|(_, entries)| entries)
                .filter(|entry| scope.includes(entry)),
        )
    }

    /// How the categories in use are spelled, not counting the entry `except`.
    fn spellings(&self, except: Option<EntryId>) -> Spellings {
        let mut spellings = Spellings::default();
        for (month, entries) in &self.months {
            for (index, entry) in entries.iter().enumerate() {
                let id = EntryId {
                    month: *month,
                    index,
                };
                if let Some(category) = entry.category.as_ref().filter(|_| except != Some(id)) {
                    spellings.add(category);
                }
            }
        }
        spellings
    }

    // ----- Accounts -----

    pub fn add_account(&mut self, account: Account) -> Result<(), LedgerError> {
        if self.account(account.shortcut()).is_some() {
            return Err(LedgerError::AccountExists(account.shortcut().clone()));
        }
        let index = self
            .accounts
            .partition_point(|a| a.shortcut() < account.shortcut());
        self.accounts.insert(index, account);
        Ok(())
    }

    /// Changes an account's description. Existing entries are not changed.
    pub fn edit_account(
        &mut self,
        shortcut: &Shortcut,
        description: &str,
    ) -> Result<(), LedgerError> {
        let account = self
            .accounts
            .iter_mut()
            .find(|a| a.shortcut() == shortcut)
            .ok_or_else(|| LedgerError::UnknownAccount(shortcut.clone()))?;
        account.set_description(description)?;
        Ok(())
    }

    /// Removes an account and every entry it has, everywhere. Its account files are no longer
    /// rendered. The other side of a transfer, in another account, is kept.
    ///
    /// Asking for confirmation is up to the caller (see [`Ledger::account_usage`]).
    pub fn remove_account(&mut self, shortcut: &Shortcut) -> Result<Usage, LedgerError> {
        let usage = self.account_usage(shortcut)?;
        for entries in self.months.values_mut() {
            entries.retain(|entry| &entry.account != shortcut);
        }
        self.starts.remove(shortcut);
        self.accounts.retain(|a| a.shortcut() != shortcut);
        Ok(usage)
    }

    // ----- Entries -----

    /// Adds an entry, extending the ledger range and the account's range if needed. Its category
    /// takes the spelling already in use, if it only differs in case.
    pub fn add_entry(&mut self, mut entry: Entry) -> Result<EntryId, LedgerError> {
        self.validate(&entry)?;
        if let Some(category) = entry.category.take() {
            entry.category = Some(self.spellings(None).apply(category));
        }
        Ok(self.insert(entry))
    }

    /// Adds several entries as one change, in order. If any of them is invalid, none is added.
    /// Entries on the same day keep their order, after any existing entries for that day.
    ///
    /// Returns how many entries were added.
    pub fn add_entries(
        &mut self,
        entries: impl IntoIterator<Item = Entry>,
    ) -> Result<usize, LedgerError> {
        let entries: Vec<Entry> = entries.into_iter().collect();
        for entry in &entries {
            self.validate(entry)?;
        }
        let count = entries.len();
        let mut spellings = self.spellings(None);
        for mut entry in entries {
            if let Some(category) = entry.category.take() {
                let category = spellings.apply(category);
                spellings.add(&category);
                entry.category = Some(category);
            }
            self.insert(entry);
        }
        Ok(count)
    }

    /// Replaces an entry. `expected` is the entry as the caller last saw it: if the entry at `id`
    /// is no longer that, the edit is refused, because the data changed on disk in the meantime.
    ///
    /// Fields of the entry that this version does not know ([`Entry::extra`]) are kept.
    ///
    /// Returns where the entry is now.
    pub fn edit_entry(
        &mut self,
        id: EntryId,
        expected: &Entry,
        mut new: Entry,
    ) -> Result<EntryId, LedgerError> {
        self.check_expected(id, expected)?;
        self.validate(&new)?;
        if let Some(category) = new.category.take() {
            new.category = Some(self.spellings(Some(id)).apply(category));
        }
        new.extra = expected.extra.clone();

        if expected.month() == new.month() && expected.account == new.account {
            let entries = self.months.get_mut(&id.month).expect("checked");
            if expected.date.day() == new.date.day() {
                entries[id.index] = new;
                return Ok(id);
            }
            entries.remove(id.index);
            let index = insert_sorted(entries, new);
            return Ok(EntryId {
                month: id.month,
                index,
            });
        }

        self.months
            .get_mut(&id.month)
            .expect("checked")
            .remove(id.index);
        Ok(self.insert(new))
    }

    /// Deletes an entry. See [`Ledger::edit_entry`] for `expected`.
    pub fn delete_entry(&mut self, id: EntryId, expected: &Entry) -> Result<Entry, LedgerError> {
        self.check_expected(id, expected)?;
        Ok(self
            .months
            .get_mut(&id.month)
            .expect("checked")
            .remove(id.index))
    }

    /// Moves money between accounts: an expense in `from` and an income in `to`, on the same day.
    /// The two entries are independent from then on.
    pub fn transfer(
        &mut self,
        date: NaiveDate,
        from: &Shortcut,
        to: &Shortcut,
        amount: Amount,
    ) -> Result<(EntryId, EntryId), LedgerError> {
        if from == to {
            return Err(LedgerError::SameAccount);
        }
        let source = self.require_account(from)?.description().to_string();
        let target = self.require_account(to)?.description().to_string();
        let entry = |account: &Shortcut, description: String, kind| -> Result<Entry, LedgerError> {
            Ok(Entry {
                date,
                account: account.clone(),
                description: Description::new(&description)?,
                tags: Tags::empty(),
                kind,
                amount,
                category: None,
                extra: String::new(),
            })
        };
        let expense = entry(from, format!("Transfer to {target}"), Kind::Expense)?;
        let income = entry(to, format!("Transfer from {source}"), Kind::Income)?;
        self.validate(&expense)?;
        Ok((self.insert(expense), self.insert(income)))
    }

    // ----- Internals -----

    fn require_account(&self, shortcut: &Shortcut) -> Result<&Account, LedgerError> {
        self.account(shortcut)
            .ok_or_else(|| LedgerError::UnknownAccount(shortcut.clone()))
    }

    fn validate(&self, entry: &Entry) -> Result<(), LedgerError> {
        self.require_account(&entry.account)?;
        if !(MIN_YEAR..=MAX_YEAR).contains(&entry.date.year()) {
            return Err(ValidationError::DateOutOfRange(entry.date).into());
        }
        Ok(())
    }

    fn check_expected(&self, id: EntryId, expected: &Entry) -> Result<(), LedgerError> {
        match self.entry(id) {
            None => Err(LedgerError::EntryNotFound),
            Some(entry) if entry != expected => Err(LedgerError::EntryChanged),
            Some(_) => Ok(()),
        }
    }

    /// Inserts a validated entry.
    fn insert(&mut self, entry: Entry) -> EntryId {
        let month = entry.month();
        self.cover(month);
        self.starts
            .entry(entry.account.clone())
            .and_modify(|start| *start = (*start).min(month))
            .or_insert(month);
        let entries = self.months.get_mut(&month).expect("covered");
        let index = insert_sorted(entries, entry);
        EntryId { month, index }
    }

    /// Extends the ledger range so it includes `month`. Account ranges always run to the end of
    /// the ledger range, so they follow when it grows forwards; growing backwards leaves them.
    fn cover(&mut self, month: YearMonth) {
        let Some((first, last)) = self.range() else {
            self.months.insert(month, Vec::new());
            return;
        };
        for missing in month
            .through(first.prev())
            .chain(last.next().through(month))
        {
            self.months.insert(missing, Vec::new());
        }
    }
}

/// Inserts an entry after the last entry on the same day or before, and returns its position.
fn insert_sorted(entries: &mut Vec<Entry>, entry: Entry) -> usize {
    let day = entry.date.day();
    let index = entries
        .iter()
        .rposition(|e| e.date.day() <= day)
        .map_or(0, |i| i + 1);
    entries.insert(index, entry);
    index
}
