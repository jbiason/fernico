//! Helpers shared by the integration tests.
#![allow(dead_code)]

use chrono::NaiveDate;
use fernico_core::{
    verify, Account, Amount, Description, Entry, Kind, Ledger, Shortcut, Tags, YearMonth,
};

pub fn sc(value: &str) -> Shortcut {
    Shortcut::new(value).unwrap()
}

pub fn ym(value: &str) -> YearMonth {
    value.parse().unwrap()
}

pub fn date(value: &str) -> NaiveDate {
    value.parse().unwrap()
}

pub fn amount(value: &str) -> Amount {
    value.parse().unwrap()
}

pub fn entry(
    on: &str,
    account: &str,
    description: &str,
    tags: &str,
    kind: Kind,
    value: &str,
) -> Entry {
    Entry {
        date: date(on),
        account: sc(account),
        description: Description::new(description).unwrap(),
        tags: Tags::parse(tags).unwrap(),
        kind,
        amount: amount(value),
        category: None,
        extra: String::new(),
    }
}

pub fn income(on: &str, account: &str, description: &str, value: &str) -> Entry {
    entry(on, account, description, "", Kind::Income, value)
}

pub fn expense(on: &str, account: &str, description: &str, value: &str) -> Entry {
    entry(on, account, description, "", Kind::Expense, value)
}

/// A ledger with the accounts `bank` ("Main bank account") and `wallet` ("Cash").
pub fn ledger() -> Ledger {
    let mut ledger = Ledger::new();
    ledger
        .add_account(Account::new(sc("bank"), "Main bank account").unwrap())
        .unwrap();
    ledger
        .add_account(Account::new(sc("wallet"), "Cash").unwrap())
        .unwrap();
    ledger
}

/// The rendered files pass `verify`, and reading them back gives the same ledger.
pub fn assert_consistent(ledger: &Ledger) {
    let files = ledger.render();
    let problems = verify(&files);
    assert!(
        problems.is_empty(),
        "verify found problems: {problems:#?}\nfiles: {files:#?}"
    );
    let reloaded = Ledger::from_files(&files).expect("rendered files load");
    assert_eq!(
        &reloaded, ledger,
        "reloading the rendered files changes the ledger"
    );
}

/// Names of the rendered account files of an account.
pub fn account_files(ledger: &Ledger, account: &str) -> Vec<String> {
    let prefix = format!("{account}-");
    ledger
        .render()
        .into_keys()
        .filter(|name| name.starts_with(&prefix))
        .collect()
}

/// Names of the rendered month files.
pub fn month_files(ledger: &Ledger) -> Vec<String> {
    ledger
        .render()
        .into_keys()
        .filter(|name| name.as_bytes()[0].is_ascii_digit())
        .collect()
}
