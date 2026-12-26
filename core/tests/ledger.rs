//! Ledger engine scenarios (PRD §7, §12).

mod common;

use common::*;
use fernico_core::{
    verify, Account, Category, Cents, EntryId, Files, Kind, Ledger, LedgerError, Scope, Usage,
    ValidationError,
};

fn file(ledger: &Ledger, name: &str) -> String {
    ledger
        .render()
        .remove(name)
        .unwrap_or_else(|| panic!("{name} is not rendered"))
}

fn cents(value: i64) -> Cents {
    Cents::from(value)
}

#[test]
fn worked_example_is_reproduced_byte_for_byte() {
    // PRD §6.8: 2026-04 closed with General = bank = 1500.00, and wallet was never used.
    let mut ledger = ledger();
    ledger
        .add_entry(income("2026-04-01", "bank", "Opening balance", "1500.00"))
        .unwrap();
    ledger
        .add_entry(entry(
            "2026-05-01",
            "bank",
            "Salary",
            "work",
            Kind::Income,
            "3000.00",
        ))
        .unwrap();
    ledger
        .transfer(
            date("2026-05-03"),
            &sc("bank"),
            &sc("wallet"),
            amount("100.00"),
        )
        .unwrap();
    ledger
        .add_entry(entry(
            "2026-05-03",
            "wallet",
            "Lunch",
            "food",
            Kind::Expense,
            "25.50",
        ))
        .unwrap();

    assert_eq!(
        file(&ledger, "2026-05.tsv"),
        "\t\tPrevious balance\t\t1500.00\t\n\
         01\tbank\tSalary\twork\t3000.00\t\n\
         03\tbank\tTransfer to Cash\t\t\t100.00\n\
         03\twallet\tTransfer from Main bank account\t\t100.00\t\n\
         03\twallet\tLunch\tfood\t\t25.50\n"
    );
    assert_eq!(
        file(&ledger, "bank-2026-05.tsv"),
        "\t\tPrevious balance\t\t1500.00\t\n\
         01\tbank\tSalary\twork\t3000.00\t\n\
         03\tbank\tTransfer to Cash\t\t\t100.00\n"
    );
    assert_eq!(
        file(&ledger, "wallet-2026-05.tsv"),
        "\t\tPrevious balance\t\t0.00\t0.00\n\
         03\twallet\tTransfer from Main bank account\t\t100.00\t\n\
         03\twallet\tLunch\tfood\t\t25.50\n"
    );
    assert_eq!(
        file(&ledger, "accounts.tsv"),
        "bank\tMain bank account\nwallet\tCash\n"
    );
    assert_eq!(account_files(&ledger, "wallet"), ["wallet-2026-05.tsv"]);

    // What 2026-06 would start with.
    assert_eq!(
        ledger.closing_balance(&Scope::General, ym("2026-05")),
        cents(447450)
    );
    assert_eq!(
        ledger.closing_balance(&Scope::Account(sc("wallet")), ym("2026-05")),
        cents(7450)
    );
    assert_consistent(&ledger);
}

#[test]
fn empty_ledger_renders_only_the_accounts_file() {
    let ledger = Ledger::new();
    let files = ledger.render();
    assert_eq!(
        files,
        Files::from([("accounts.tsv".to_string(), String::new())])
    );
    assert_eq!(ledger.range(), None);
    assert_eq!(ledger.total_balance(&Scope::General), Cents::empty());
    assert_consistent(&ledger);
}

#[test]
fn accounts_without_entries_have_no_files() {
    let ledger = ledger();
    assert_eq!(ledger.render().len(), 1);
    assert_eq!(ledger.account_start(&sc("bank")), None);
}

#[test]
fn first_entry_creates_the_ledger_range() {
    let mut ledger = ledger();
    let id = ledger
        .add_entry(income("2026-05-10", "bank", "Salary", "10.00"))
        .unwrap();
    assert_eq!(
        id,
        EntryId {
            month: ym("2026-05"),
            index: 0
        }
    );
    assert_eq!(ledger.range(), Some((ym("2026-05"), ym("2026-05"))));
    assert_eq!(month_files(&ledger), ["2026-05.tsv"]);
    assert_eq!(account_files(&ledger, "bank"), ["bank-2026-05.tsv"]);
    assert_eq!(
        file(&ledger, "2026-05.tsv").lines().next(),
        Some("\t\tPrevious balance\t\t0.00\t0.00")
    );
    assert_consistent(&ledger);
}

#[test]
fn later_entries_fill_the_gap_and_extend_every_account_range() {
    let mut ledger = ledger();
    ledger
        .add_entry(income("2026-01-05", "bank", "Salary", "100.00"))
        .unwrap();
    ledger
        .add_entry(income("2026-03-05", "wallet", "Gift", "20.00"))
        .unwrap();
    assert_eq!(
        month_files(&ledger),
        ["2026-01.tsv", "2026-02.tsv", "2026-03.tsv"]
    );
    assert_eq!(account_files(&ledger, "wallet"), ["wallet-2026-03.tsv"]);

    ledger
        .add_entry(expense("2026-05-01", "bank", "Rent", "50.00"))
        .unwrap();
    assert_eq!(month_files(&ledger).len(), 5);
    assert_eq!(
        account_files(&ledger, "bank"),
        [
            "bank-2026-01.tsv",
            "bank-2026-02.tsv",
            "bank-2026-03.tsv",
            "bank-2026-04.tsv",
            "bank-2026-05.tsv"
        ]
    );
    assert_eq!(
        account_files(&ledger, "wallet"),
        [
            "wallet-2026-03.tsv",
            "wallet-2026-04.tsv",
            "wallet-2026-05.tsv"
        ]
    );
    // The empty months in between carry the balance.
    assert_eq!(
        file(&ledger, "2026-02.tsv"),
        "\t\tPrevious balance\t\t100.00\t\n"
    );
    assert_eq!(
        file(&ledger, "2026-05.tsv").lines().next(),
        Some("\t\tPrevious balance\t\t120.00\t")
    );
    assert_eq!(
        file(&ledger, "wallet-2026-05.tsv"),
        "\t\tPrevious balance\t\t20.00\t\n"
    );
    assert_consistent(&ledger);
}

#[test]
fn earlier_entries_extend_the_ledger_backwards_but_not_other_accounts() {
    let mut ledger = ledger();
    ledger
        .add_entry(income("2026-05-01", "bank", "Salary", "100.00"))
        .unwrap();
    ledger
        .add_entry(income("2026-02-01", "wallet", "Gift", "20.00"))
        .unwrap();
    assert_eq!(ledger.range(), Some((ym("2026-02"), ym("2026-05"))));
    assert_eq!(account_files(&ledger, "bank"), ["bank-2026-05.tsv"]);
    assert_eq!(account_files(&ledger, "wallet").len(), 4);
    assert_eq!(
        file(&ledger, "2026-02.tsv").lines().next(),
        Some("\t\tPrevious balance\t\t0.00\t0.00")
    );
    assert_eq!(
        file(&ledger, "2026-05.tsv").lines().next(),
        Some("\t\tPrevious balance\t\t20.00\t")
    );
    assert_eq!(
        file(&ledger, "bank-2026-05.tsv").lines().next(),
        Some("\t\tPrevious balance\t\t0.00\t0.00")
    );
    assert_consistent(&ledger);
}

#[test]
fn an_entry_before_the_account_start_back_fills_its_files() {
    let mut ledger = ledger();
    ledger
        .add_entry(income("2026-05-01", "bank", "Salary", "100.00"))
        .unwrap();
    ledger
        .add_entry(income("2026-05-01", "wallet", "Gift", "20.00"))
        .unwrap();
    ledger
        .add_entry(income("2026-03-01", "bank", "Bonus", "5.00"))
        .unwrap();
    assert_eq!(ledger.account_start(&sc("bank")), Some(ym("2026-03")));
    assert_eq!(account_files(&ledger, "bank").len(), 3);
    assert_eq!(
        file(&ledger, "bank-2026-03.tsv").lines().next(),
        Some("\t\tPrevious balance\t\t0.00\t0.00")
    );
    assert_eq!(
        file(&ledger, "bank-2026-05.tsv").lines().next(),
        Some("\t\tPrevious balance\t\t5.00\t")
    );
    assert_eq!(account_files(&ledger, "wallet"), ["wallet-2026-05.tsv"]);
    assert_consistent(&ledger);
}

#[test]
fn entries_are_sorted_by_day_and_stable_within_a_day() {
    let mut ledger = ledger();
    for (day, description) in [
        ("03", "a"),
        ("03", "b"),
        ("01", "c"),
        ("03", "d"),
        ("02", "e"),
    ] {
        ledger
            .add_entry(expense(
                &format!("2026-05-{day}"),
                "bank",
                description,
                "1.00",
            ))
            .unwrap();
    }
    let order: Vec<_> = ledger
        .entries(ym("2026-05"))
        .iter()
        .map(|e| e.description.as_str())
        .collect();
    assert_eq!(order, ["c", "e", "a", "b", "d"]);
    assert_consistent(&ledger);
}

#[test]
fn negative_and_zero_balances() {
    let mut ledger = ledger();
    ledger
        .add_entry(expense("2026-05-01", "bank", "Rent", "80.00"))
        .unwrap();
    ledger
        .add_entry(income("2026-06-01", "bank", "Salary", "80.00"))
        .unwrap();
    ledger
        .add_entry(income("2026-07-01", "bank", "Salary", "1.00"))
        .unwrap();
    assert_eq!(
        file(&ledger, "2026-06.tsv").lines().next(),
        Some("\t\tPrevious balance\t\t\t80.00")
    );
    assert_eq!(
        file(&ledger, "2026-07.tsv").lines().next(),
        Some("\t\tPrevious balance\t\t0.00\t0.00")
    );
    assert_eq!(
        ledger.previous_balance(&Scope::General, ym("2026-06")),
        cents(-8000)
    );
    assert_eq!(ledger.total_balance(&Scope::General), cents(100));
    assert_consistent(&ledger);
}

#[test]
fn total_balance_includes_future_entries() {
    let mut ledger = ledger();
    ledger
        .add_entry(income("2026-01-01", "bank", "Loan", "1000.00"))
        .unwrap();
    for month in 2..=12 {
        ledger
            .add_entry(expense(
                &format!("2030-{month:02}-10"),
                "bank",
                "Payment",
                "50.00",
            ))
            .unwrap();
    }
    assert_eq!(ledger.range(), Some((ym("2026-01"), ym("2030-12"))));
    assert_eq!(
        ledger.total_balance(&Scope::General),
        cents(100000 - 11 * 5000)
    );
    assert_eq!(
        ledger.closing_balance(&Scope::General, ym("2026-12")),
        cents(100000)
    );
    assert_consistent(&ledger);
}

#[test]
fn editing_in_place_keeps_the_position() {
    let mut ledger = ledger();
    ledger
        .add_entry(expense("2026-05-03", "bank", "a", "1.00"))
        .unwrap();
    let id = ledger
        .add_entry(expense("2026-05-03", "bank", "b", "1.00"))
        .unwrap();
    ledger
        .add_entry(expense("2026-05-03", "bank", "c", "1.00"))
        .unwrap();

    let old = ledger.entry(id).unwrap().clone();
    let new = entry("2026-05-03", "bank", "B", "x", Kind::Income, "9.00");
    assert_eq!(ledger.edit_entry(id, &old, new.clone()), Ok(id));
    assert_eq!(ledger.entry(id), Some(&new));
    assert_consistent(&ledger);
}

#[test]
fn editing_the_day_moves_the_entry() {
    let mut ledger = ledger();
    let id = ledger
        .add_entry(expense("2026-05-01", "bank", "a", "1.00"))
        .unwrap();
    ledger
        .add_entry(expense("2026-05-05", "bank", "b", "1.00"))
        .unwrap();
    ledger
        .add_entry(expense("2026-05-09", "bank", "c", "1.00"))
        .unwrap();

    let old = ledger.entry(id).unwrap().clone();
    let moved = ledger
        .edit_entry(id, &old, expense("2026-05-05", "bank", "a", "1.00"))
        .unwrap();
    assert_eq!(
        moved,
        EntryId {
            month: ym("2026-05"),
            index: 1
        }
    );
    let order: Vec<_> = ledger
        .entries(ym("2026-05"))
        .iter()
        .map(|e| e.description.as_str())
        .collect();
    assert_eq!(order, ["b", "a", "c"]);
    assert_consistent(&ledger);
}

#[test]
fn editing_across_months_and_accounts() {
    let mut ledger = ledger();
    ledger
        .add_entry(income("2026-03-01", "bank", "Salary", "100.00"))
        .unwrap();
    let id = ledger
        .add_entry(expense("2026-05-01", "bank", "Lunch", "10.00"))
        .unwrap();

    let old = ledger.entry(id).unwrap().clone();
    let new = expense("2026-04-02", "wallet", "Lunch", "10.00");
    let moved = ledger.edit_entry(id, &old, new.clone()).unwrap();
    assert_eq!(
        moved,
        EntryId {
            month: ym("2026-04"),
            index: 0
        }
    );
    assert!(ledger.entries(ym("2026-05")).is_empty());
    assert_eq!(ledger.account_start(&sc("wallet")), Some(ym("2026-04")));
    assert_eq!(
        ledger.closing_balance(&Scope::Account(sc("bank")), ym("2026-05")),
        cents(10000)
    );
    assert_eq!(
        ledger.closing_balance(&Scope::Account(sc("wallet")), ym("2026-05")),
        cents(-1000)
    );

    // Same month, different account.
    let new_id = ledger
        .edit_entry(moved, &new, expense("2026-04-02", "bank", "Lunch", "10.00"))
        .unwrap();
    assert_eq!(ledger.entry(new_id).unwrap().account, sc("bank"));
    assert_consistent(&ledger);
}

#[test]
fn edits_and_deletes_check_the_entry_has_not_changed() {
    let mut ledger = ledger();
    let id = ledger
        .add_entry(expense("2026-05-01", "bank", "Lunch", "10.00"))
        .unwrap();
    let stale = expense("2026-05-01", "bank", "Lunch", "99.00");
    let new = expense("2026-05-01", "bank", "Dinner", "10.00");

    assert_eq!(
        ledger.edit_entry(id, &stale, new.clone()),
        Err(LedgerError::EntryChanged)
    );
    assert_eq!(
        ledger.delete_entry(id, &stale),
        Err(LedgerError::EntryChanged)
    );

    let gone = EntryId {
        month: ym("2026-05"),
        index: 1,
    };
    assert_eq!(
        ledger.edit_entry(gone, &stale, new.clone()),
        Err(LedgerError::EntryNotFound)
    );
    let elsewhere = EntryId {
        month: ym("2020-01"),
        index: 0,
    };
    assert_eq!(
        ledger.delete_entry(elsewhere, &stale),
        Err(LedgerError::EntryNotFound)
    );

    // An invalid replacement changes nothing.
    let current = ledger.entry(id).unwrap().clone();
    let unknown = expense("2026-05-01", "nope", "Dinner", "10.00");
    assert_eq!(
        ledger.edit_entry(id, &current, unknown),
        Err(LedgerError::UnknownAccount(sc("nope")))
    );
    assert_eq!(ledger.entry(id), Some(&current));
}

#[test]
fn deleting_keeps_the_files() {
    let mut ledger = ledger();
    ledger
        .add_entry(income("2026-03-01", "wallet", "Gift", "1.00"))
        .unwrap();
    let id = ledger
        .add_entry(income("2026-05-01", "bank", "Salary", "100.00"))
        .unwrap();
    let old = ledger.entry(id).unwrap().clone();
    assert_eq!(ledger.delete_entry(id, &old), Ok(old));

    assert_eq!(month_files(&ledger).len(), 3);
    assert_eq!(account_files(&ledger, "bank"), ["bank-2026-05.tsv"]);
    assert_eq!(
        file(&ledger, "bank-2026-05.tsv"),
        "\t\tPrevious balance\t\t0.00\t0.00\n"
    );
    assert_consistent(&ledger);
}

#[test]
fn transfers_create_two_independent_entries() {
    let mut ledger = ledger();
    let (out, inc) = ledger
        .transfer(
            date("2026-05-03"),
            &sc("bank"),
            &sc("wallet"),
            amount("100.00"),
        )
        .unwrap();
    assert_eq!(
        out,
        EntryId {
            month: ym("2026-05"),
            index: 0
        }
    );
    assert_eq!(
        inc,
        EntryId {
            month: ym("2026-05"),
            index: 1
        }
    );

    let expense = ledger.entry(out).unwrap();
    assert_eq!(expense.description.as_str(), "Transfer to Cash");
    assert_eq!(expense.kind, Kind::Expense);
    assert!(expense.tags.is_empty());
    let income = ledger.entry(inc).unwrap();
    assert_eq!(
        income.description.as_str(),
        "Transfer from Main bank account"
    );
    assert_eq!(income.kind, Kind::Income);
    assert_eq!(ledger.total_balance(&Scope::General), Cents::empty());

    // Deleting one side leaves the other.
    let expense = expense.clone();
    ledger.delete_entry(out, &expense).unwrap();
    assert_eq!(ledger.entries(ym("2026-05")).len(), 1);
    assert_consistent(&ledger);
}

#[test]
fn transfers_are_validated() {
    let mut ledger = ledger();
    let day = date("2026-05-03");
    assert_eq!(
        ledger.transfer(day, &sc("bank"), &sc("bank"), amount("1.00")),
        Err(LedgerError::SameAccount)
    );
    assert_eq!(
        ledger.transfer(day, &sc("bank"), &sc("nope"), amount("1.00")),
        Err(LedgerError::UnknownAccount(sc("nope")))
    );
    assert_eq!(ledger.range(), None);
}

#[test]
fn removing_an_account_deletes_its_entries_and_files() {
    let mut ledger = ledger();
    ledger
        .add_entry(income("2026-03-01", "bank", "Salary", "100.00"))
        .unwrap();
    ledger
        .add_entry(expense("2026-03-02", "wallet", "Lunch", "5.00"))
        .unwrap();
    ledger
        .add_entry(expense("2026-04-02", "wallet", "Lunch", "5.00"))
        .unwrap();
    ledger
        .transfer(
            date("2026-04-03"),
            &sc("bank"),
            &sc("wallet"),
            amount("20.00"),
        )
        .unwrap();

    assert_eq!(
        ledger.account_usage(&sc("wallet")),
        Ok(Usage {
            entries: 3,
            months: 2
        })
    );
    assert_eq!(
        ledger.remove_account(&sc("wallet")),
        Ok(Usage {
            entries: 3,
            months: 2
        })
    );

    assert!(ledger.account(&sc("wallet")).is_none());
    assert!(account_files(&ledger, "wallet").is_empty());
    assert_eq!(file(&ledger, "accounts.tsv"), "bank\tMain bank account\n");
    // The bank side of the transfer stays.
    let remaining: Vec<_> = ledger
        .entries(ym("2026-04"))
        .iter()
        .map(|e| e.description.as_str())
        .collect();
    assert_eq!(remaining, ["Transfer to Cash"]);
    assert_eq!(ledger.total_balance(&Scope::General), cents(8000));
    // Months are kept.
    assert_eq!(month_files(&ledger).len(), 2);
    assert_consistent(&ledger);

    assert_eq!(
        ledger.remove_account(&sc("wallet")),
        Err(LedgerError::UnknownAccount(sc("wallet")))
    );
}

#[test]
fn account_rules() {
    let mut ledger = ledger();
    assert_eq!(
        ledger.add_account(Account::new(sc("bank"), "Again").unwrap()),
        Err(LedgerError::AccountExists(sc("bank")))
    );
    assert_eq!(
        ledger.add_entry(income("2026-05-01", "nope", "Salary", "1.00")),
        Err(LedgerError::UnknownAccount(sc("nope")))
    );
    assert_eq!(
        ledger.add_entry(income("0999-05-01", "bank", "Salary", "1.00")),
        Err(LedgerError::Invalid(ValidationError::DateOutOfRange(date(
            "0999-05-01"
        ))))
    );

    ledger
        .transfer(
            date("2026-05-01"),
            &sc("bank"),
            &sc("wallet"),
            amount("1.00"),
        )
        .unwrap();
    ledger.edit_account(&sc("wallet"), "Pocket money").unwrap();
    assert_eq!(
        ledger.account(&sc("wallet")).unwrap().description(),
        "Pocket money"
    );
    // Existing transfer descriptions are not rewritten.
    assert_eq!(
        ledger.entries(ym("2026-05"))[0].description.as_str(),
        "Transfer to Cash"
    );
    assert!(matches!(
        ledger.edit_account(&sc("wallet"), ""),
        Err(LedgerError::Invalid(_))
    ));
    assert_eq!(
        ledger.edit_account(&sc("nope"), "x"),
        Err(LedgerError::UnknownAccount(sc("nope")))
    );
}

fn files(pairs: &[(&str, &str)]) -> Files {
    pairs
        .iter()
        .map(|(name, text)| (name.to_string(), text.to_string()))
        .collect()
}

#[test]
fn loading_regenerates_derived_data() {
    let on_disk = files(&[
        ("accounts.tsv", "bank\tMain bank account\nwallet\tCash\n"),
        // Out of order, wrong Previous balance, and 2026-04 is missing.
        (
            "2026-03.tsv",
            "\t\tPrevious balance\t\t999.00\t\n05\tbank\tb\t\t2.00\t\n01\tbank\ta\t\t1.00\t\n",
        ),
        ("2026-05.tsv", "01\twallet\tc\t\t\t1.00\n"),
        // The wallet's range starts before its first entry; a stale file is ignored.
        ("wallet-2026-04.tsv", "garbage\n"),
        ("wallet-2025-01.tsv", "garbage\n"),
        // Unknown accounts' files are ignored.
        ("card-2026-03.tsv", "garbage\n"),
        ("notes.txt", "not ours"),
    ]);
    assert!(!verify(&on_disk).is_empty());

    let ledger = Ledger::from_files(&on_disk).unwrap();
    assert_eq!(ledger.range(), Some((ym("2026-03"), ym("2026-05"))));
    let order: Vec<_> = ledger
        .entries(ym("2026-03"))
        .iter()
        .map(|e| e.description.as_str())
        .collect();
    assert_eq!(order, ["a", "b"]);
    assert_eq!(ledger.account_start(&sc("bank")), Some(ym("2026-03")));
    assert_eq!(ledger.account_start(&sc("wallet")), Some(ym("2026-04")));
    assert_eq!(
        month_files(&ledger),
        ["2026-03.tsv", "2026-04.tsv", "2026-05.tsv"]
    );
    assert_eq!(
        file(&ledger, "2026-03.tsv").lines().next(),
        Some("\t\tPrevious balance\t\t0.00\t0.00")
    );
    assert_consistent(&ledger);
}

#[test]
fn loading_refuses_invalid_month_files() {
    let on_disk = files(&[
        ("accounts.tsv", "bank\tMain bank account\n"),
        (
            "2026-05.tsv",
            "01\tbank\tok\t\t1.00\t\n02\twallet\tunknown\t\t1.00\t\n32\tbank\tbad\t\t1.00\t\n",
        ),
        ("2026-06.tsv", "01\tbank\tboth\t\t1.00\t1.00\n"),
    ]);
    let problems = Ledger::from_files(&on_disk).unwrap_err();
    let found: Vec<String> = problems.iter().map(|p| p.to_string()).collect();
    assert_eq!(
        found,
        [
            "2026-05.tsv:2: account wallet is not in accounts.tsv",
            "2026-05.tsv:3: invalid day \"32\" for 2026-05",
            "2026-06.tsv:1: an entry must have exactly one of income or expense",
        ]
    );
}

#[test]
fn verify_reports_inconsistent_files() {
    let mut ledger = ledger();
    ledger
        .add_entry(income("2026-03-01", "bank", "Salary", "100.00"))
        .unwrap();
    ledger
        .add_entry(income("2026-05-01", "wallet", "Gift", "1.00"))
        .unwrap();
    let good = ledger.render();
    assert!(verify(&good).is_empty());

    let broken = |change: &dyn Fn(&mut Files)| {
        let mut files = good.clone();
        change(&mut files);
        verify(&files)
            .into_iter()
            .map(|p| p.to_string())
            .collect::<Vec<_>>()
    };

    assert_eq!(
        broken(&|f| {
            f.remove("2026-04.tsv");
        }),
        ["missing month file 2026-04.tsv"]
    );
    assert_eq!(
        broken(&|f| {
            f.insert(
                "2026-05.tsv".into(),
                "\t\tPrevious balance\t\t1.00\t\n01\twallet\tGift\t\t1.00\t\n".into(),
            );
        }),
        ["2026-05.tsv: Previous balance is 1.00, expected 100.00"]
    );
    assert_eq!(
        broken(&|f| {
            f.insert(
                "bank-2026-04.tsv".into(),
                "\t\tPrevious balance\t\t100.00\t\n01\tbank\tExtra\t\t1.00\t\n".into(),
            );
        }),
        ["bank-2026-04.tsv: entries do not match 2026-04.tsv"]
    );
    assert_eq!(
        broken(&|f| {
            f.remove("bank-2026-04.tsv");
        }),
        ["missing account file bank-2026-04.tsv"]
    );
    assert_eq!(
        broken(&|f| {
            f.remove("wallet-2026-05.tsv");
        }),
        ["account wallet has entries (from 2026-05) but no account files"]
    );
    assert_eq!(
        broken(&|f| {
            f.insert(
                "card-2026-05.tsv".into(),
                "\t\tPrevious balance\t\t0.00\t0.00\n".into(),
            );
        }),
        ["card-2026-05.tsv: account card is not in accounts.tsv"]
    );
    assert_eq!(
        broken(&|f| {
            f.insert(
                "2026-03.tsv".into(),
                "01\tbank\tSalary\t\t100.00\t\n".into(),
            );
        }),
        ["2026-03.tsv: missing the Previous balance line"]
    );
}

#[test]
fn adding_several_entries_is_all_or_nothing() {
    let mut ledger = ledger();
    ledger
        .add_entry(expense("2026-05-03", "bank", "existing", "1.00"))
        .unwrap();
    let before = ledger.clone();

    let batch = vec![
        expense("2026-06-01", "bank", "fine", "1.00"),
        expense("2026-07-01", "nope", "unknown account", "1.00"),
    ];
    assert_eq!(
        ledger.add_entries(batch),
        Err(LedgerError::UnknownAccount(sc("nope")))
    );
    assert_eq!(ledger, before);

    // Same-day entries keep the batch order, after the existing ones; dates need not be sorted.
    let batch = vec![
        expense("2027-01-10", "wallet", "later", "1.00"),
        expense("2026-05-03", "bank", "first", "1.00"),
        expense("2026-05-03", "bank", "second", "1.00"),
        expense("2026-05-01", "bank", "earlier day", "1.00"),
    ];
    assert_eq!(ledger.add_entries(batch), Ok(4));
    let may: Vec<_> = ledger
        .entries(ym("2026-05"))
        .iter()
        .map(|e| e.description.as_str())
        .collect();
    assert_eq!(may, ["earlier day", "existing", "first", "second"]);
    assert_eq!(ledger.range(), Some((ym("2026-05"), ym("2027-01"))));
    assert_eq!(ledger.account_start(&sc("wallet")), Some(ym("2027-01")));
    assert_consistent(&ledger);
}

#[test]
fn accounts_are_sorted_by_shortcut() {
    let files = Files::from([(
        "accounts.tsv".to_string(),
        "wallet\tCash\nbank\tMain bank account\n".to_string(),
    )]);
    let mut ledger = Ledger::from_files(&files).unwrap();
    ledger
        .add_account(Account::new(sc("card"), "Credit card").unwrap())
        .unwrap();
    assert_eq!(
        file(&ledger, "accounts.tsv"),
        "bank\tMain bank account\ncard\tCredit card\nwallet\tCash\n"
    );
}

fn categorised(mut entry: fernico_core::Entry, category: &str) -> fernico_core::Entry {
    entry.category = Some(Category::parse(category).unwrap());
    entry
}

#[test]
fn reports_add_up_over_the_tree() {
    let mut ledger = ledger();
    for entry in [
        categorised(expense("2026-05-01", "bank", "Tap", "40"), "House/Repairs"),
        // Only the case differs: the existing spelling is used.
        categorised(
            expense("2026-05-02", "wallet", "Soap", "60"),
            "house/Cleaning",
        ),
        categorised(expense("2026-05-03", "bank", "Lamp", "15"), "HOUSE"),
        categorised(
            expense("2026-05-03", "bank", "Tyre", "20"),
            "Vehicle/Repairs",
        ),
        categorised(
            income("2026-06-01", "bank", "Tap refund", "10"),
            "House/Repairs",
        ),
        expense("2026-05-04", "wallet", "Lunch", "25.50"),
    ] {
        ledger.add_entry(entry).unwrap();
    }
    ledger
        .transfer(date("2026-05-05"), &sc("bank"), &sc("wallet"), amount("7"))
        .unwrap();
    assert_consistent(&ledger);
    let names: Vec<String> = ledger.categories().iter().map(|c| c.to_string()).collect();
    assert_eq!(
        names,
        [
            "House",
            "House/Cleaning",
            "House/Repairs",
            "Vehicle",
            "Vehicle/Repairs"
        ]
    );

    let lines = |scope: &Scope, first, last, closed: &str| -> Vec<String> {
        ledger
            .report(scope, ym(first), ym(last))
            .rows(|key| key == closed)
            .iter()
            .map(|r| format!("{}{} {}", " ".repeat(r.depth), r.label(), r.balance))
            .collect()
    };
    assert_eq!(
        lines(&Scope::General, "2026-05", "2026-05", ""),
        [
            "House -115.00",
            " Cleaning -60.00",
            " Repairs -40.00",
            " (no subcategory) -15.00",
            "Vehicle -20.00",
            " Repairs -20.00",
            // The transfer's halves cancel out.
            "(uncategorized) -25.50",
        ]
    );
    assert_eq!(
        lines(&Scope::General, "2026-05", "2026-06", "house"),
        [
            "House -105.00",
            "Vehicle -20.00",
            " Repairs -20.00",
            "(uncategorized) -25.50"
        ]
    );
    assert_eq!(
        lines(&Scope::Account(sc("wallet")), "2026-05", "2026-06", ""),
        ["House -60.00", " Cleaning -60.00", "(uncategorized) -18.50"]
    );
    assert!(ledger
        .report(&Scope::General, ym("2026-06"), ym("2026-05"))
        .is_empty());

    // The total is the change in balance, and the direct balances add up to it.
    let report = ledger.report(&Scope::General, ym("2026-05"), ym("2026-06"));
    assert_eq!(report.total(), ledger.total_balance(&Scope::General));
    let direct = report.direct_balances();
    assert_eq!(
        direct.iter().map(|(_, b)| *b).sum::<Cents>(),
        report.total()
    );
    assert_eq!(direct.last().unwrap().0, "");
}

#[test]
fn reports_show_the_largest_balances_first() {
    let mut ledger = ledger();
    for entry in [
        categorised(expense("2026-05-01", "bank", "Bus", "5"), "Bus"),
        categorised(
            expense("2026-05-01", "bank", "Soap", "10"),
            "House/Cleaning",
        ),
        categorised(expense("2026-05-01", "bank", "Tap", "40"), "House/Repairs"),
        categorised(income("2026-05-01", "bank", "Interest", "20"), "Interest"),
        categorised(income("2026-05-01", "bank", "Salary", "3000"), "Salary"),
        categorised(expense("2026-05-01", "bank", "Rent", "900"), "Rent"),
        // The same size as another category: by name.
        categorised(expense("2026-05-01", "bank", "Tickets", "20"), "Zoo"),
        expense("2026-05-01", "bank", "Lunch", "5000"),
    ] {
        ledger.add_entry(entry).unwrap();
    }
    let report = ledger.report(&Scope::General, ym("2026-05"), ym("2026-05"));
    let rows: Vec<String> = report
        .rows(|_| false)
        .iter()
        .map(|r| format!("{}{} {}", " ".repeat(r.depth), r.label(), r.balance))
        .collect();
    assert_eq!(
        rows,
        [
            "Salary 3000.00",
            "Rent -900.00",
            "House -50.00",
            " Repairs -40.00",
            " Cleaning -10.00",
            "Interest 20.00",
            "Zoo -20.00",
            "Bus -5.00",
            "(uncategorized) -5000.00",
        ]
    );
    let paths: Vec<String> = report
        .direct_balances()
        .into_iter()
        .map(|(path, _)| path)
        .collect();
    assert_eq!(
        paths,
        [
            "Salary",
            "Rent",
            "House/Repairs",
            "House/Cleaning",
            "Interest",
            "Zoo",
            "Bus",
            ""
        ]
    );
}

#[test]
fn the_only_use_of_a_category_can_change_its_case() {
    let mut ledger = ledger();
    let old = categorised(expense("2026-05-01", "bank", "Tap", "40"), "house/repairs");
    let id = ledger.add_entry(old.clone()).unwrap();
    let new = categorised(old.clone(), "House/Repairs");
    ledger.edit_entry(id, &old, new.clone()).unwrap();
    assert_eq!(ledger.entry(id), Some(&new));
    assert_consistent(&ledger);
}

#[test]
fn edits_keep_fields_from_newer_versions() {
    let files = Files::from([
        ("accounts.tsv".to_string(), "bank\tMain\tblue\n".to_string()),
        (
            "2026-05.tsv".to_string(),
            "01\tbank\tTap\t\t\t40.00\tHouse\tnew\n02\tbank\tLunch\t\t\t5.00\n".to_string(),
        ),
    ]);
    let mut ledger = Ledger::from_files(&files).unwrap();
    let id = EntryId {
        month: ym("2026-05"),
        index: 0,
    };
    let old = ledger.entry(id).unwrap().clone();
    // To another month, as the TUI does it: from a new entry.
    ledger
        .edit_entry(id, &old, expense("2026-06-01", "bank", "Tap", "45"))
        .unwrap();
    ledger.edit_account(&sc("bank"), "Savings").unwrap();
    assert_consistent(&ledger);
    assert!(file(&ledger, "2026-06.tsv").ends_with("01\tbank\tTap\t\t\t45.00\t\tnew\n"));
    assert_eq!(file(&ledger, "accounts.tsv"), "bank\tSavings\tblue\n");
}
