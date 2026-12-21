//! Checks that a set of data files is consistent (invariants I1 to I5 in the PRD).
//!
//! This works from the file contents alone, separately from [`Ledger::render`](crate::Ledger),
//! so it can catch mistakes in the ledger engine as well as hand edits and interrupted writes.

use std::collections::{BTreeMap, BTreeSet};

use chrono::Datelike;

use crate::{
    tsv::{self, FileName, Files, ParsedMonth, ACCOUNTS_FILE},
    Cents, Entry, Problem, Shortcut, YearMonth,
};

/// Every problem found in the files, sorted by file and line. Empty if they are consistent.
pub fn verify(files: &Files) -> Vec<Problem> {
    let mut problems = Vec::new();
    let accounts = files
        .get(ACCOUNTS_FILE)
        .map(|text| tsv::parse_accounts(text, ACCOUNTS_FILE, &mut problems))
        .unwrap_or_default();
    let known: BTreeSet<&Shortcut> = accounts.iter().map(|a| a.shortcut()).collect();

    let mut months: BTreeMap<YearMonth, (&str, ParsedMonth)> = BTreeMap::new();
    let mut account_files: BTreeMap<Shortcut, BTreeMap<YearMonth, (&str, ParsedMonth)>> =
        BTreeMap::new();
    for (name, text) in files {
        match FileName::parse(name) {
            Some(FileName::Month(month)) => {
                let parsed = tsv::parse_month(text, month, name, &mut problems);
                months.insert(month, (name, parsed));
            }
            Some(FileName::Account(shortcut, month)) => {
                let parsed = tsv::parse_month(text, month, name, &mut problems);
                account_files
                    .entry(shortcut)
                    .or_default()
                    .insert(month, (name, parsed));
            }
            _ => {}
        }
    }

    for (shortcut, files_of) in &account_files {
        if !known.contains(shortcut) {
            for (name, _) in files_of.values() {
                problems.push(Problem::in_file(
                    name,
                    format!("account {shortcut} is not in {ACCOUNTS_FILE}"),
                ));
            }
        }
    }

    let (Some(&first), Some(&last)) = (months.keys().next(), months.keys().next_back()) else {
        for (shortcut, files_of) in &account_files {
            if known.contains(shortcut) {
                for (name, _) in files_of.values() {
                    problems.push(Problem::in_file(
                        name,
                        "account file without any month files",
                    ));
                }
            }
        }
        return finish(problems);
    };

    // I1, I3 and I5 for the month files.
    let mut balance = Cents::empty();
    for month in first.through(last) {
        let Some((name, parsed)) = months.get(&month) else {
            problems.push(Problem::general(format!(
                "missing month file {}",
                FileName::Month(month)
            )));
            continue;
        };
        check_previous(name, parsed.previous, balance, &mut problems);
        let mut latest_day = 0;
        for (line, entry) in &parsed.entries {
            if !known.contains(&entry.account) {
                problems.push(Problem::at(
                    name,
                    *line,
                    format!("account {} is not in {ACCOUNTS_FILE}", entry.account),
                ));
            }
            if entry.date.day() < latest_day {
                problems.push(Problem::at(name, *line, "entry is not in day order"));
            }
            latest_day = latest_day.max(entry.date.day());
            balance += entry.signed();
        }
    }

    // I2, I3 and I4 for the account files.
    for account in &accounts {
        let shortcut = account.shortcut();
        let entries_in = |month: YearMonth| -> Vec<&Entry> {
            months
                .get(&month)
                .map(|(_, parsed)| {
                    parsed
                        .entries
                        .iter()
                        .map(|(_, entry)| entry)
                        .filter(|entry| &entry.account == shortcut)
                        .collect()
                })
                .unwrap_or_default()
        };
        let first_entry = first
            .through(last)
            .find(|month| !entries_in(*month).is_empty());

        let Some(files_of) = account_files.get(shortcut) else {
            if let Some(month) = first_entry {
                problems.push(Problem::general(format!(
                    "account {shortcut} has entries (from {month}) but no account files"
                )));
            }
            continue;
        };
        let start = *files_of
            .keys()
            .next()
            .expect("an account in the map has files");

        for (month, (name, _)) in files_of {
            if *month < first || *month > last {
                problems.push(Problem::in_file(
                    name,
                    format!("account file outside the months with month files ({first} to {last})"),
                ));
            }
        }
        if let Some(month) = first_entry.filter(|month| *month < start) {
            problems.push(Problem::general(format!(
                "account {shortcut} has entries in {month}, before its first account file ({start})"
            )));
        }

        let mut balance = Cents::empty();
        for month in start.max(first).through(last) {
            let expected = entries_in(month);
            match files_of.get(&month) {
                None => problems.push(Problem::general(format!(
                    "missing account file {}",
                    FileName::Account(shortcut.clone(), month)
                ))),
                Some((name, parsed)) => {
                    if start >= first {
                        check_previous(name, parsed.previous, balance, &mut problems);
                    }
                    let found: Vec<&Entry> = parsed.entries.iter().map(|(_, e)| e).collect();
                    if found != expected {
                        problems.push(Problem::in_file(
                            name,
                            format!("entries do not match {}", FileName::Month(month)),
                        ));
                    }
                }
            }
            balance += expected.iter().map(|entry| entry.signed()).sum::<Cents>();
        }
    }

    finish(problems)
}

fn check_previous(name: &str, found: Option<Cents>, expected: Cents, problems: &mut Vec<Problem>) {
    match found {
        None => problems.push(Problem::in_file(name, "missing the Previous balance line")),
        Some(balance) if balance != expected => problems.push(Problem::in_file(
            name,
            format!("Previous balance is {balance}, expected {expected}"),
        )),
        Some(_) => {}
    }
}

fn finish(mut problems: Vec<Problem>) -> Vec<Problem> {
    problems.sort();
    problems.dedup();
    problems
}
