//! The data directory: writing only what changed, atomically, under a lock (PRD §7.6).

mod common;

use std::{fs, path::Path, time::Duration};

use common::*;
use fernico_core::{verify, Account, DataDir, LedgerError, StoreError};

fn setup() -> (tempfile::TempDir, DataDir) {
    let dir = tempfile::tempdir().unwrap();
    let data = DataDir::new(dir.path().join("data")).with_lock_timeout(Duration::from_millis(200));
    (dir, data)
}

fn add_accounts(data: &DataDir) {
    data.update(|ledger| {
        ledger.add_account(Account::new(sc("bank"), "Main bank account").unwrap())?;
        ledger.add_account(Account::new(sc("wallet"), "Cash").unwrap())
    })
    .unwrap();
}

fn names(path: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(path)
        .unwrap()
        .map(|item| item.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    names
}

#[test]
fn a_missing_directory_reads_as_empty() {
    let (_dir, data) = setup();
    let ledger = data.load().unwrap();
    assert!(ledger.accounts().is_empty());
    assert_eq!(ledger.range(), None);
    assert!(!data.path().exists());
}

#[test]
fn writes_create_the_directory_and_files() {
    let (_dir, data) = setup();
    add_accounts(&data);
    let (id, changes) = data
        .update(|ledger| ledger.add_entry(income("2026-05-01", "bank", "Salary", "10.00")))
        .unwrap();
    assert_eq!(id.month, ym("2026-05"));
    assert_eq!(changes.written, ["2026-05.tsv", "bank-2026-05.tsv"]);
    assert_eq!(
        names(data.path()),
        [
            ".fernico.lock",
            "2026-05.tsv",
            "accounts.tsv",
            "bank-2026-05.tsv"
        ]
    );
    assert_eq!(
        fs::read_to_string(data.path().join("accounts.tsv")).unwrap(),
        "bank\tMain bank account\nwallet\tCash\n"
    );
    assert!(verify(&data.read_files().unwrap()).is_empty());
    assert_eq!(data.load().unwrap().entries(ym("2026-05")).len(), 1);
}

#[test]
fn only_changed_files_are_written() {
    let (_dir, data) = setup();
    add_accounts(&data);
    data.update(|ledger| {
        ledger.add_entry(income("2026-01-01", "bank", "Salary", "10.00"))?;
        ledger.add_entry(income("2026-01-01", "wallet", "Gift", "1.00"))?;
        ledger.add_entry(income("2026-04-01", "bank", "Salary", "10.00"))
    })
    .unwrap();

    let (_, changes) = data
        .update(|ledger| ledger.add_entry(expense("2026-02-10", "bank", "Lunch", "2.00")))
        .unwrap();
    // 2026-01 and the wallet's files are untouched; later months get a new Previous balance.
    assert_eq!(
        changes.written,
        [
            "2026-02.tsv",
            "2026-03.tsv",
            "2026-04.tsv",
            "bank-2026-02.tsv",
            "bank-2026-03.tsv",
            "bank-2026-04.tsv",
        ]
    );
    assert!(changes.removed.is_empty());

    let (_, changes) = data.update(|_| Ok(())).unwrap();
    assert!(changes.is_empty());
}

#[test]
fn a_failed_change_writes_nothing() {
    let (_dir, data) = setup();
    add_accounts(&data);
    let before = data.read_files().unwrap();
    let error = data
        .update(|ledger| {
            ledger.add_entry(income("2026-05-01", "bank", "Salary", "10.00"))?;
            ledger.add_entry(income("2026-05-01", "nope", "Salary", "10.00"))
        })
        .unwrap_err();
    assert!(matches!(
        error,
        StoreError::Ledger(LedgerError::UnknownAccount(_))
    ));
    assert_eq!(data.read_files().unwrap(), before);
}

#[test]
fn removing_an_account_removes_its_files_and_nothing_else() {
    let (_dir, data) = setup();
    add_accounts(&data);
    data.update(|ledger| {
        ledger.add_entry(income("2026-05-01", "bank", "Salary", "10.00"))?;
        ledger.add_entry(income("2026-06-01", "wallet", "Gift", "1.00"))
    })
    .unwrap();
    fs::write(data.path().join("notes.txt"), "mine").unwrap();
    fs::write(data.path().join("card-2026-05.tsv"), "not an account").unwrap();

    let (usage, changes) = data
        .update(|ledger| ledger.remove_account(&sc("wallet")))
        .unwrap();
    assert_eq!(usage.entries, 1);
    assert_eq!(changes.written, ["2026-06.tsv", "accounts.tsv"]);
    assert_eq!(changes.removed, ["wallet-2026-06.tsv"]);
    assert_eq!(
        names(data.path()),
        [
            ".fernico.lock",
            "2026-05.tsv",
            "2026-06.tsv",
            "accounts.tsv",
            "bank-2026-05.tsv",
            "bank-2026-06.tsv",
            "card-2026-05.tsv",
            "notes.txt",
        ]
    );
}

#[test]
fn rebuild_fixes_derived_data() {
    let (_dir, data) = setup();
    add_accounts(&data);
    data.update(|ledger| {
        ledger.add_entry(income("2026-05-01", "bank", "Salary", "10.00"))?;
        ledger.transfer(
            date("2026-06-02"),
            &sc("bank"),
            &sc("wallet"),
            amount("3.00"),
        )?;
        Ok(())
    })
    .unwrap();
    let good = data.read_files().unwrap();

    // An interrupted write: a stale account file, a wrong Previous balance, a missing account
    // file, and a leftover file of a removed account.
    fs::write(
        data.path().join("bank-2026-06.tsv"),
        "\t\tPrevious balance\t\t0.00\t0.00\n",
    )
    .unwrap();
    fs::write(
        data.path().join("2026-06.tsv"),
        good["2026-06.tsv"].replace("10.00", "99.00"),
    )
    .unwrap();
    fs::remove_file(data.path().join("wallet-2026-06.tsv")).unwrap();
    fs::write(data.path().join("card-2026-06.tsv"), "leftover").unwrap();
    let problems: Vec<String> = verify(&data.read_files().unwrap())
        .iter()
        .map(|p| p.to_string())
        .collect();
    assert_eq!(
        problems,
        [
            "account wallet has entries (from 2026-06) but no account files",
            "2026-06.tsv: Previous balance is 99.00, expected 10.00",
            "bank-2026-06.tsv: Previous balance is 0.00, expected 10.00",
            "bank-2026-06.tsv: entries do not match 2026-06.tsv",
            "card-2026-06.tsv: account card is not in accounts.tsv",
            "card-2026-06.tsv:1: invalid day \"leftover\" for 2026-06",
        ]
    );

    let changes = data.rebuild().unwrap();
    assert_eq!(
        changes.written,
        ["2026-06.tsv", "bank-2026-06.tsv", "wallet-2026-06.tsv"]
    );
    assert_eq!(changes.removed, ["card-2026-06.tsv"]);
    assert_eq!(data.read_files().unwrap(), good);
    assert!(data.rebuild().unwrap().is_empty());
}

#[test]
fn rebuild_refuses_invalid_month_files() {
    let (_dir, data) = setup();
    add_accounts(&data);
    fs::write(
        data.path().join("2026-05.tsv"),
        "01\tcard\tLunch\t\t\t1.00\n",
    )
    .unwrap();
    fs::write(data.path().join("bank-2026-05.tsv"), "garbage").unwrap();
    let before = data.read_files().unwrap();

    let error = data.rebuild().unwrap_err();
    let StoreError::Invalid(problems) = &error else {
        panic!("unexpected error: {error}");
    };
    assert_eq!(
        problems[0].to_string(),
        "2026-05.tsv:1: account card is not in accounts.tsv"
    );
    assert!(error.to_string().contains("  2026-05.tsv:1: account card"));
    assert_eq!(data.read_files().unwrap(), before);
    assert!(matches!(
        data.update(|_| Ok(())),
        Err(StoreError::Invalid(_))
    ));
}

#[test]
fn invalid_utf8_is_reported() {
    let (_dir, data) = setup();
    add_accounts(&data);
    fs::write(data.path().join("2026-05.tsv"), b"\xff\xfe").unwrap();
    let error = data.load().unwrap_err();
    assert_eq!(
        error.to_string(),
        "the data files have problems:\n  2026-05.tsv: the file is not valid UTF-8"
    );
}

#[test]
fn writers_wait_for_the_lock() {
    let (_dir, data) = setup();
    add_accounts(&data);
    let lock = data.lock().unwrap();
    let error = data.update(|_| Ok(())).unwrap_err();
    assert!(matches!(error, StoreError::Locked(_)), "{error}");
    // Readers do not need the lock.
    assert_eq!(data.load().unwrap().accounts().len(), 2);
    drop(lock);
    data.update(|_| Ok(())).unwrap();
}

#[test]
fn no_temporary_files_are_left_behind() {
    let (_dir, data) = setup();
    add_accounts(&data);
    data.update(|ledger| ledger.add_entry(income("2026-05-01", "bank", "Salary", "10.00")))
        .unwrap();
    assert!(names(data.path())
        .iter()
        .all(|name| !name.ends_with(".tmp")));
}
