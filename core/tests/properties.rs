//! Property tests: any sequence of operations leaves consistent files (PRD §12).

mod common;

use chrono::Datelike;
use common::*;
use fernico_core::{
    verify, Account, Amount, Category, Cents, Description, Entry, EntryId, Kind, Ledger, Scope,
    Shortcut, Tags, YearMonth,
};
use proptest::prelude::*;

const ACCOUNTS: [&str; 3] = ["aa", "bb", "cc"];
const MONTHS: u32 = 30;

#[derive(Debug, Clone)]
struct Fields {
    account: usize,
    month: u32,
    day: u32,
    income: bool,
    cents: i64,
    tag: bool,
}

#[derive(Debug, Clone)]
enum Op {
    AddAccount(usize),
    RemoveAccount(usize),
    EditAccount(usize),
    Add(Fields),
    Edit(usize, Fields),
    Delete(usize),
    Transfer(usize, Fields),
}

fn fields() -> impl Strategy<Value = Fields> {
    (
        0..ACCOUNTS.len(),
        0..MONTHS,
        1u32..=31,
        any::<bool>(),
        1i64..=50_000,
        any::<bool>(),
    )
        .prop_map(|(account, month, day, income, cents, tag)| Fields {
            account,
            month,
            day,
            income,
            cents,
            tag,
        })
}

fn op() -> impl Strategy<Value = Op> {
    let account = 0..ACCOUNTS.len();
    prop_oneof![
        2 => account.clone().prop_map(Op::AddAccount),
        1 => account.clone().prop_map(Op::RemoveAccount),
        1 => account.clone().prop_map(Op::EditAccount),
        8 => fields().prop_map(Op::Add),
        3 => (any::<usize>(), fields()).prop_map(|(pick, f)| Op::Edit(pick, f)),
        2 => any::<usize>().prop_map(Op::Delete),
        2 => (account, fields()).prop_map(|(to, f)| Op::Transfer(to, f)),
    ]
}

fn shortcut(index: usize) -> Shortcut {
    sc(ACCOUNTS[index])
}

fn make_entry(fields: &Fields) -> Entry {
    let month = (0..fields.month).fold(ym("2025-11"), |m, _| m.next());
    // Clamp the day so every generated date exists (e.g. 31 in a 30-day month).
    let day = (1..=fields.day).rev().find_map(|d| month.date(d)).unwrap();
    Entry {
        date: day,
        account: shortcut(fields.account),
        description: Description::new(&format!("entry {}", fields.cents)).unwrap(),
        tags: if fields.tag {
            Tags::parse("x,y").unwrap()
        } else {
            Tags::empty()
        },
        kind: if fields.income {
            Kind::Income
        } else {
            Kind::Expense
        },
        amount: Amount::new(Cents::from(fields.cents)).unwrap(),
        category: (fields.tag && fields.income)
            .then(|| Category::parse(["a", "A/b", "a/B/c"][fields.account]).unwrap()),
        extra: String::new(),
    }
}

/// The ledger may change the case of a category, to match the ones in use.
fn lowercase_category(entry: &Entry) -> Entry {
    let mut entry = entry.clone();
    entry.category = entry
        .category
        .map(|c| Category::parse(&c.to_string().to_lowercase()).unwrap());
    entry
}

fn all_ids(ledger: &Ledger) -> Vec<EntryId> {
    let Some((first, last)) = ledger.range() else {
        return Vec::new();
    };
    first
        .through(last)
        .flat_map(|month| {
            (0..ledger.entries(month).len()).map(move |index| EntryId { month, index })
        })
        .collect()
}

/// A simple model of the ledger: just the entries' accounts, dates and signed values.
type Model = Vec<(Shortcut, chrono::NaiveDate, Cents)>;

fn model_remove(model: &mut Model, entry: &Entry) {
    let position = model
        .iter()
        .position(|(a, d, v)| *a == entry.account && *d == entry.date && *v == entry.signed())
        .expect("the model has the entry");
    model.remove(position);
}

fn apply(ledger: &mut Ledger, model: &mut Model, op: &Op) {
    match op {
        Op::AddAccount(index) => {
            let account = Account::new(shortcut(*index), &format!("Account {index}")).unwrap();
            let _ = ledger.add_account(account);
        }
        Op::RemoveAccount(index) => {
            if ledger.remove_account(&shortcut(*index)).is_ok() {
                model.retain(|(account, _, _)| *account != shortcut(*index));
            }
        }
        Op::EditAccount(index) => {
            let _ = ledger.edit_account(&shortcut(*index), "Renamed");
        }
        Op::Add(fields) => {
            let entry = make_entry(fields);
            if ledger.add_entry(entry.clone()).is_ok() {
                model.push((entry.account.clone(), entry.date, entry.signed()));
            }
        }
        Op::Edit(pick, fields) => {
            let ids = all_ids(ledger);
            if ids.is_empty() {
                return;
            }
            let id = ids[pick % ids.len()];
            let old = ledger.entry(id).unwrap().clone();
            let new = make_entry(fields);
            if let Ok(new_id) = ledger.edit_entry(id, &old, new.clone()) {
                assert_eq!(
                    ledger.entry(new_id).map(lowercase_category),
                    Some(lowercase_category(&new)),
                    "the edit returns where the entry is"
                );
                model_remove(model, &old);
                model.push((new.account.clone(), new.date, new.signed()));
            }
        }
        Op::Delete(pick) => {
            let ids = all_ids(ledger);
            if ids.is_empty() {
                return;
            }
            let id = ids[pick % ids.len()];
            let old = ledger.entry(id).unwrap().clone();
            ledger.delete_entry(id, &old).unwrap();
            model_remove(model, &old);
        }
        Op::Transfer(to, fields) => {
            let entry = make_entry(fields);
            let to = shortcut(*to);
            if let Ok((out, inc)) = ledger.transfer(entry.date, &entry.account, &to, entry.amount) {
                assert_eq!(ledger.entry(out).unwrap().signed(), -entry.amount.cents());
                assert_eq!(ledger.entry(inc).unwrap().signed(), entry.amount.cents());
                model.push((entry.account.clone(), entry.date, -entry.amount.cents()));
                model.push((to, entry.date, entry.amount.cents()));
            }
        }
    }
}

fn model_sum(model: &Model, scope: &Scope, until: Option<YearMonth>) -> Cents {
    model
        .iter()
        .filter(|(account, _, _)| match scope {
            Scope::General => true,
            Scope::Account(shortcut) => account == shortcut,
        })
        .filter(|(_, date, _)| until.is_none_or(|month| YearMonth::of(*date) <= month))
        .map(|(_, _, value)| *value)
        .sum()
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 300, ..ProptestConfig::default() })]

    #[test]
    fn any_sequence_of_operations_leaves_consistent_files(ops in prop::collection::vec(op(), 1..60)) {
        let mut ledger = Ledger::new();
        let mut model = Model::new();
        for op in &ops {
            apply(&mut ledger, &mut model, op);
        }

        // check passes, and rebuild (load + render) changes nothing.
        let files = ledger.render();
        let problems = verify(&files);
        prop_assert!(problems.is_empty(), "problems: {:#?}", problems);
        let reloaded = Ledger::from_files(&files).unwrap();
        prop_assert_eq!(&reloaded, &ledger);
        prop_assert_eq!(reloaded.render(), files);

        // Balances match the model.
        let mut scopes = vec![Scope::General];
        scopes.extend(ledger.accounts().iter().map(|a| Scope::Account(a.shortcut().clone())));
        for scope in &scopes {
            prop_assert_eq!(ledger.total_balance(scope), model_sum(&model, scope, None));
            if let Some((first, last)) = ledger.range() {
                for month in first.through(last) {
                    prop_assert_eq!(
                        ledger.closing_balance(scope, month),
                        model_sum(&model, scope, Some(month))
                    );
                }
                // A report over everything adds up to the balance.
                let report = ledger.report(scope, first, last);
                prop_assert_eq!(report.total(), ledger.total_balance(scope));
                let direct: Cents = report.direct_balances().iter().map(|(_, b)| *b).sum();
                prop_assert_eq!(direct, report.total());
                let top: Cents = report.rows(|_| true).iter().map(|row| row.balance).sum();
                prop_assert_eq!(top, report.total());
            }
        }

        // Entries stay in day order, in the month of their date.
        if let Some((first, last)) = ledger.range() {
            for month in first.through(last) {
                let entries = ledger.entries(month);
                prop_assert!(entries.iter().all(|e| e.month() == month));
                prop_assert!(entries.windows(2).all(|w| w[0].date.day() <= w[1].date.day()));
            }
        }
        prop_assert_eq!(all_ids(&ledger).len(), model.len());
    }
}
