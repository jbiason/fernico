//! End-to-end tests of the `fernico` commands against a temporary data directory (PRD §9, §12).

use std::{fs, path::Path};

use assert_cmd::Command;
use predicates::prelude::*;

struct Data {
    dir: tempfile::TempDir,
}

impl Data {
    fn new() -> Self {
        Self {
            dir: tempfile::tempdir().unwrap(),
        }
    }

    /// Bank and wallet accounts already set up.
    fn with_accounts() -> Self {
        let data = Self::new();
        data.run(&["account", "add", "bank", "Main", "bank", "account"])
            .success();
        data.run(&["account", "add", "wallet", "Cash"]).success();
        data
    }

    fn path(&self) -> &Path {
        self.dir.path()
    }

    fn command(&self) -> Command {
        let mut command = Command::cargo_bin("fernico").unwrap();
        command
            .env_remove("FERNICO_DATA_DIR")
            .env_remove("RUST_LOG")
            .arg("--data-dir")
            .arg(self.path());
        command
    }

    fn run(&self, args: &[&str]) -> assert_cmd::assert::Assert {
        self.command().args(args).assert()
    }

    fn file(&self, name: &str) -> String {
        fs::read_to_string(self.path().join(name)).unwrap()
    }
}

#[test]
fn help_and_version_succeed() {
    let data = Data::new();
    data.run(&["--help"])
        .success()
        .stdout(predicate::str::contains("Manage accounts"))
        .stdout(predicate::str::contains("--data-dir <PATH>"));
    data.run(&["--version"])
        .success()
        .stdout(predicate::str::starts_with("fernico "));
}

#[test]
fn usage_errors_exit_with_1() {
    let data = Data::new();
    data.run(&["nope"]).code(1);
    data.run(&["account", "add", "Bank", "Nope"])
        .code(1)
        .stderr(predicate::str::contains("invalid shortcut \"Bank\""));
    data.run(&["account", "add", "general", "Nope"])
        .code(1)
        .stderr(predicate::str::contains("reserved"));
    data.run(&["debit", "wallet", "1.555", "x"])
        .code(1)
        .stderr(predicate::str::contains("more than two decimal places"));
    data.run(&["debit", "wallet", "0", "x"])
        .code(1)
        .stderr(predicate::str::contains("greater than zero"));
    data.run(&["debit", "wallet", "1"]).code(1);
    data.run(&["debit", "wallet", "1", "x", "--date", "2026-02-30"])
        .code(1);
    assert!(!data.path().join("accounts.tsv").exists());
}

#[test]
fn the_data_directory_comes_from_the_environment() {
    let data = Data::new();
    Command::cargo_bin("fernico")
        .unwrap()
        .env("FERNICO_DATA_DIR", data.path())
        .args(["account", "add", "bank", "Bank"])
        .assert()
        .success();
    assert_eq!(data.file("accounts.tsv"), "bank\tBank\n");

    // The current directory is the default.
    Command::cargo_bin("fernico")
        .unwrap()
        .env_remove("FERNICO_DATA_DIR")
        .current_dir(data.path())
        .args(["account", "ls"])
        .assert()
        .success()
        .stdout("bank\tBank\n");
}

#[test]
fn accounts_are_added_listed_and_edited() {
    let data = Data::new();
    data.run(&["account", "ls"])
        .success()
        .stdout("")
        .stderr(predicate::str::contains("No accounts yet"));

    data.run(&["account", "add", "bank", "Main", "bank", "account"])
        .success()
        .stdout("Added account bank (Main bank account).\n");
    data.run(&["account", "add", "wallet", "Cash"]).success();
    data.run(&["account", "add", "bank", "Again"])
        .code(1)
        .stderr("fernico: account bank already exists\n");

    data.run(&["account", "ls"])
        .success()
        .stdout("bank\tMain bank account\nwallet\tCash\n");
    data.run(&["account", "list"])
        .success()
        .stdout("bank\tMain bank account\nwallet\tCash\n");

    data.run(&["account", "edit", "wallet", "Pocket", "money"])
        .success()
        .stdout("Account wallet is now Pocket money.\n");
    data.run(&["account", "edit", "nope", "x"])
        .code(1)
        .stderr("fernico: account nope does not exist\n");
    assert_eq!(
        data.file("accounts.tsv"),
        "bank\tMain bank account\nwallet\tPocket money\n"
    );
}

#[test]
fn credit_and_debit_add_entries() {
    let data = Data::with_accounts();
    data.run(&[
        "credit",
        "bank",
        "3000",
        "Salary",
        "--date",
        "2026-05-01",
        "--tags",
        "work",
    ])
    .success()
    .stdout(
        "2026-05-01  bank  income  3000.00  Salary [work]\n\
             Balance of bank at the end of 2026-05: 3000.00\n",
    );
    data.run(&[
        "expense",
        "bank",
        "25,5",
        "Lunch",
        "at",
        "the",
        "corner",
        "--date",
        "2026-05-03",
    ])
    .success()
    .stdout(
        "2026-05-03  bank  expense 25.50  Lunch at the corner\n\
             Balance of bank at the end of 2026-05: 2974.50\n",
    );
    data.run(&["income", "bank", "1", "Refund", "--date", "2026-04-10"])
        .success();
    data.run(&["debit", "nope", "1", "x"])
        .code(1)
        .stderr("fernico: account nope does not exist\n");

    assert_eq!(
        data.file("2026-05.tsv"),
        "\t\tPrevious balance\t\t1.00\t\n\
         01\tbank\tSalary\twork\t3000.00\t\n\
         03\tbank\tLunch at the corner\t\t\t25.50\n"
    );
    assert_eq!(
        data.file("bank-2026-04.tsv"),
        "\t\tPrevious balance\t\t0.00\t0.00\n10\tbank\tRefund\t\t1.00\t\n"
    );
    data.run(&["check"])
        .success()
        .stdout("No problems found.\n");
}

#[test]
fn the_date_defaults_to_today() {
    let data = Data::with_accounts();
    let today = chrono::Local::now().date_naive();
    data.run(&["debit", "wallet", "1", "Coffee"])
        .success()
        .stdout(predicate::str::starts_with(format!(
            "{today}  wallet  expense 1.00  Coffee\n"
        )));
}

#[test]
fn transfers_move_money_between_accounts() {
    let data = Data::with_accounts();
    data.run(&["credit", "bank", "500", "Salary", "--date", "2026-05-01"])
        .success();
    data.run(&["transfer", "bank", "wallet", "100", "--date", "2026-05-03"])
        .success()
        .stdout(
            "2026-05-03  bank  expense 100.00  Transfer to Cash\n\
             2026-05-03  wallet  income  100.00  Transfer from Main bank account\n\
             Balance of bank at the end of 2026-05: 400.00\n\
             Balance of wallet at the end of 2026-05: 100.00\n",
        );
    data.run(&["transfer", "bank", "bank", "1"])
        .code(1)
        .stderr("fernico: a transfer needs two different accounts\n");
    assert_eq!(
        data.file("wallet-2026-05.tsv"),
        "\t\tPrevious balance\t\t0.00\t0.00\n03\twallet\tTransfer from Main bank account\t\t100.00\t\n"
    );
}

#[test]
fn removing_an_account_with_entries_needs_confirmation() {
    let data = Data::with_accounts();
    data.run(&["debit", "wallet", "1", "Coffee", "--date", "2026-05-01"])
        .success();
    data.run(&["debit", "wallet", "2", "Tea", "--date", "2026-06-01"])
        .success();

    // Tests run without a terminal: refuse instead of asking, even if "y" is piped in.
    data.command()
        .args(["account", "rm", "wallet"])
        .write_stdin("y\n")
        .assert()
        .code(1)
        .stderr(
            "fernico: account wallet has 2 entries; use --yes to remove it and all its entries\n",
        );
    assert!(data.path().join("wallet-2026-05.tsv").exists());

    data.run(&["account", "rm", "wallet", "--yes"])
        .success()
        .stdout("Removed account wallet (Cash) and its 2 entries.\n");
    assert_eq!(data.file("accounts.tsv"), "bank\tMain bank account\n");
    assert!(!data.path().join("wallet-2026-05.tsv").exists());
    assert!(!data.path().join("wallet-2026-06.tsv").exists());
    assert_eq!(
        data.file("2026-06.tsv"),
        "\t\tPrevious balance\t\t0.00\t0.00\n"
    );
    data.run(&["check"]).success();
}

#[test]
fn removing_an_account_without_entries_does_not_ask() {
    let data = Data::with_accounts();
    data.run(&["account", "rm", "wallet"])
        .success()
        .stdout("Removed account wallet (Cash).\n");
    data.run(&["account", "rm", "wallet"])
        .code(1)
        .stderr("fernico: account wallet does not exist\n");
}

#[test]
fn check_reports_problems_and_rebuild_fixes_them() {
    let data = Data::with_accounts();
    data.run(&["credit", "bank", "10", "Salary", "--date", "2026-05-01"])
        .success();
    data.run(&["debit", "bank", "1", "Coffee", "--date", "2026-07-01"])
        .success();
    let good = data.file("bank-2026-07.tsv");

    fs::write(
        data.path().join("bank-2026-07.tsv"),
        "\t\tPrevious balance\t\t\t\n",
    )
    .unwrap();
    fs::remove_file(data.path().join("2026-06.tsv")).unwrap();
    data.run(&["check"])
        .code(2)
        .stdout(
            "missing month file 2026-06.tsv\n\
             bank-2026-07.tsv: Previous balance is 0.00, expected 10.00\n\
             bank-2026-07.tsv: entries do not match 2026-07.tsv\n",
        )
        .stderr(predicate::str::ends_with("fernico: 3 problems found\n"));

    data.run(&["rebuild"]).success().stdout(
        "wrote    2026-06.tsv\n\
             wrote    bank-2026-07.tsv\n\
             Rebuilt: wrote 2 files, removed 0 files.\n",
    );
    assert_eq!(data.file("bank-2026-07.tsv"), good);
    data.run(&["check"]).success();
    data.run(&["rebuild"])
        .success()
        .stdout("Nothing to rebuild: the files are consistent.\n");
}

#[test]
fn invalid_month_files_stop_writes_with_exit_code_2() {
    let data = Data::with_accounts();
    fs::write(
        data.path().join("2026-05.tsv"),
        "01\tcard\tCoffee\t\t\t1.00\n",
    )
    .unwrap();

    data.run(&["check"])
        .code(2)
        .stdout(predicate::str::contains(
            "2026-05.tsv:1: account card is not in accounts.tsv",
        ));
    data.run(&["rebuild"])
        .code(2)
        .stderr(predicate::str::contains(
            "2026-05.tsv:1: account card is not in accounts.tsv",
        ));
    data.run(&["debit", "bank", "1", "x", "--date", "2026-08-01"])
        .code(2);
    data.run(&["account", "ls"]).code(2);
    assert!(!data.path().join("2026-08.tsv").exists());
}

#[test]
fn unreadable_data_exits_with_3() {
    let data = Data::new();
    // The data directory is a file.
    let file = data.path().join("not-a-dir");
    fs::write(&file, "").unwrap();
    Command::cargo_bin("fernico")
        .unwrap()
        .env_remove("FERNICO_DATA_DIR")
        .arg("--data-dir")
        .arg(&file)
        .args(["account", "add", "bank", "Bank"])
        .assert()
        .code(3);
}

#[test]
fn unimplemented_commands_say_so() {
    let data = Data::new();
    data.run(&[])
        .code(1)
        .stderr(predicate::str::contains("TUI is not implemented yet"));
    data.run(&["import", "bank", "loan.tsv"])
        .code(1)
        .stderr(predicate::str::contains("not implemented yet"));
}
