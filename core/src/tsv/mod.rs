//! Reading and writing Fernico's TSV files.
//!
//! Writing is strict (every line has all its fields, except that the category is left out when there
//! is none; values have two decimals); reading is lenient
//! (blank lines are ignored and missing trailing fields count as empty).
//!
//! Lines can have more fields than the ones known here, written by a newer version. They are ignored,
//! but kept: every change can rewrite any file, and dropping them would lose data.

use std::{collections::BTreeMap, fmt, fmt::Write};

use chrono::Datelike;

use crate::{
    Account, Amount, Category, Cents, Description, Entry, Kind, Problem, Shortcut, Tags, YearMonth,
};

/// The contents of a set of Fernico files, by file name.
pub type Files = BTreeMap<String, String>;

pub(crate) const ACCOUNTS_FILE: &str = "accounts.tsv";
const PREVIOUS_BALANCE: &str = "Previous balance";
const EXTENSION: &str = ".tsv";
const FIELDS: usize = 7;

/// The files Fernico knows about. Any other file in the data directory is ignored.
///
/// The ordering (accounts, then months, then account files, each by date) is the order files are
/// written in.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum FileName {
    /// `accounts.tsv`
    Accounts,
    /// `{year}-{month}.tsv`
    Month(YearMonth),
    /// `{shortcut}-{year}-{month}.tsv`
    Account(Shortcut, YearMonth),
}

impl FileName {
    pub fn parse(name: &str) -> Option<Self> {
        let stem = name.strip_suffix(EXTENSION)?;
        if stem == "accounts" {
            return Some(Self::Accounts);
        }
        if let Ok(month) = stem.parse() {
            return Some(Self::Month(month));
        }
        let (rest, month) = stem.rsplit_once('-')?;
        let (shortcut, year) = rest.rsplit_once('-')?;
        let month = format!("{year}-{month}").parse().ok()?;
        let shortcut = Shortcut::new(shortcut).ok()?;
        Some(Self::Account(shortcut, month))
    }
}

impl fmt::Display for FileName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Accounts => f.write_str(ACCOUNTS_FILE),
            Self::Month(month) => write!(f, "{month}{EXTENSION}"),
            Self::Account(shortcut, month) => write!(f, "{shortcut}-{month}{EXTENSION}"),
        }
    }
}

/// `accounts.tsv` contents.
pub(crate) fn render_accounts<'a>(accounts: impl IntoIterator<Item = &'a Account>) -> String {
    let mut out = String::new();
    for account in accounts {
        write!(out, "{}\t{}", account.shortcut(), account.description()).unwrap();
        if !account.extra().is_empty() {
            write!(out, "\t{}", account.extra()).unwrap();
        }
        out.push('\n');
    }
    out
}

/// Parses `accounts.tsv`, reporting invalid lines and duplicated shortcuts.
pub(crate) fn parse_accounts(text: &str, file: &str, problems: &mut Vec<Problem>) -> Vec<Account> {
    let mut accounts: Vec<Account> = Vec::new();
    for (number, line) in numbered_lines(text) {
        if !line.contains('\t') {
            problems.push(Problem::at(
                file,
                number,
                "expected 2 fields: shortcut and description",
            ));
            continue;
        }
        let ([shortcut, description], extra) = split_fields(line);
        let account = Shortcut::new(shortcut)
            .and_then(|s| Account::new(s, description))
            .map(|account| account.with_extra(extra));
        match account {
            Ok(account) if accounts.iter().any(|a| a.shortcut() == account.shortcut()) => problems
                .push(Problem::at(
                    file,
                    number,
                    format!("account {} is listed more than once", account.shortcut()),
                )),
            Ok(account) => accounts.push(account),
            Err(error) => problems.push(Problem::at(file, number, error.to_string())),
        }
    }
    accounts
}

/// The contents of a month or account file.
pub(crate) fn render_month<'a>(
    previous: Cents,
    entries: impl IntoIterator<Item = &'a Entry>,
) -> String {
    let mut out = String::new();
    let (income, expense) = if previous > Cents::empty() {
        (previous.to_string(), String::new())
    } else if previous < Cents::empty() {
        (String::new(), previous.abs().to_string())
    } else {
        (previous.to_string(), previous.to_string())
    };
    writeln!(out, "\t\t{PREVIOUS_BALANCE}\t\t{income}\t{expense}").unwrap();

    for entry in entries {
        let (income, expense) = match entry.kind {
            Kind::Income => (entry.amount.to_string(), String::new()),
            Kind::Expense => (String::new(), entry.amount.to_string()),
        };
        write!(
            out,
            "{:02}\t{}\t{}\t{}\t{income}\t{expense}",
            entry.date.day(),
            entry.account,
            entry.description,
            entry.tags,
        )
        .unwrap();
        match &entry.category {
            Some(category) => write!(out, "\t{category}").unwrap(),
            // The extra fields come after the category, so its place is needed.
            None if !entry.extra.is_empty() => out.push('\t'),
            None => {}
        }
        if !entry.extra.is_empty() {
            write!(out, "\t{}", entry.extra).unwrap();
        }
        out.push('\n');
    }
    out
}

/// A parsed month or account file.
#[derive(Debug, Default)]
pub(crate) struct ParsedMonth {
    /// The Previous balance line, if the file has one.
    pub previous: Option<Cents>,
    /// The entries, with their line numbers.
    pub entries: Vec<(usize, Entry)>,
}

/// Parses a month or account file. Invalid lines are reported and skipped.
pub(crate) fn parse_month(
    text: &str,
    month: YearMonth,
    file: &str,
    problems: &mut Vec<Problem>,
) -> ParsedMonth {
    let mut parsed = ParsedMonth::default();
    for (position, (number, line)) in numbered_lines(text).enumerate() {
        let (fields, extra) = split_fields::<FIELDS>(line);
        let result = if !fields[0].is_empty() {
            parse_entry(&fields, extra, month).map(|entry| parsed.entries.push((number, entry)))
        } else if position > 0 {
            Err("only the first line can be the Previous balance line".to_string())
        } else {
            parse_previous(&fields).map(|balance| parsed.previous = Some(balance))
        };
        if let Err(message) = result {
            problems.push(Problem::at(file, number, message));
        }
    }
    parsed
}

/// Non-blank lines, with their line numbers (from 1).
pub(crate) fn numbered_lines(text: &str) -> impl Iterator<Item = (usize, &str)> {
    text.lines()
        .enumerate()
        .map(|(index, line)| (index + 1, line))
        .filter(|(_, line)| !line.trim().is_empty())
}

/// Splits a line into its first `N` fields and the text after them, without trailing tabs.
/// Missing trailing fields are empty.
pub(crate) fn split_fields<const N: usize>(line: &str) -> ([&str; N], &str) {
    let mut parts = line.splitn(N + 1, '\t');
    let fields = std::array::from_fn(|_| parts.next().unwrap_or_default());
    let extra = parts.next().unwrap_or_default().trim_end_matches('\t');
    (fields, extra)
}

/// The kind and value of an entry, from its income and expense fields: exactly one must be
/// filled, with a value greater than zero.
pub(crate) fn kind_and_amount(income: &str, expense: &str) -> Result<(Kind, Amount), String> {
    let (kind, value) = match (income.is_empty(), expense.is_empty()) {
        (false, true) => (Kind::Income, income),
        (true, false) => (Kind::Expense, expense),
        _ => return Err("an entry must have exactly one of income or expense".to_string()),
    };
    let amount = value
        .parse::<Amount>()
        .map_err(|e| format!("invalid value {value:?}: {e}"))?;
    Ok((kind, amount))
}

fn parse_previous(fields: &[&str; FIELDS]) -> Result<Cents, String> {
    if !fields[1].is_empty()
        || fields[2] != PREVIOUS_BALANCE
        || !fields[3].is_empty()
        || !fields[6].is_empty()
    {
        return Err("a line without a day must be the Previous balance line".to_string());
    }
    let value = |field: &str| {
        if field.is_empty() {
            Ok(Cents::empty())
        } else {
            field
                .parse::<Cents>()
                .map_err(|e| format!("invalid value {field:?}: {e}"))
        }
    };
    Ok(value(fields[4])? - value(fields[5])?)
}

fn parse_entry(fields: &[&str; FIELDS], extra: &str, month: YearMonth) -> Result<Entry, String> {
    let day = fields[0];
    let date = Some(day)
        .filter(|d| d.len() <= 2 && d.bytes().all(|b| b.is_ascii_digit()))
        .and_then(|d| d.parse().ok())
        .and_then(|d| month.date(d))
        .ok_or_else(|| format!("invalid day {day:?} for {month}"))?;
    let account = Shortcut::new(fields[1]).map_err(|e| e.to_string())?;
    let description = Description::new(fields[2]).map_err(|e| e.to_string())?;
    let tags = Tags::parse(fields[3]).map_err(|e| e.to_string())?;
    let (kind, amount) = kind_and_amount(fields[4], fields[5])?;
    let category = Category::parse_optional(fields[6]).map_err(|e| e.to_string())?;
    Ok(Entry {
        date,
        account,
        description,
        tags,
        kind,
        amount,
        category,
        extra: extra.to_string(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ym(s: &str) -> YearMonth {
        s.parse().unwrap()
    }

    #[test]
    fn parses_file_names() {
        assert_eq!(FileName::parse("accounts.tsv"), Some(FileName::Accounts));
        assert_eq!(
            FileName::parse("2026-05.tsv"),
            Some(FileName::Month(ym("2026-05")))
        );
        assert_eq!(
            FileName::parse("card_2-2026-05.tsv"),
            Some(FileName::Account(
                Shortcut::new("card_2").unwrap(),
                ym("2026-05")
            ))
        );
        assert_eq!(
            FileName::parse("accounts-2026-05.tsv"),
            Some(FileName::Account(
                Shortcut::new("accounts").unwrap(),
                ym("2026-05")
            ))
        );
        for name in [
            "2026-05.csv",
            "2026-5.tsv",
            "notes.tsv",
            "2026-2026-05.tsv",
            "my-bank-2026-05.tsv",
            "-2026-05.tsv",
            ".2026-05.tsv.tmp",
        ] {
            assert_eq!(FileName::parse(name), None, "{name:?}");
        }
    }

    #[test]
    fn file_names_round_trip() {
        for name in ["accounts.tsv", "2026-05.tsv", "bank-2026-05.tsv"] {
            assert_eq!(FileName::parse(name).unwrap().to_string(), name);
        }
    }

    fn parse(text: &str) -> (ParsedMonth, Vec<Problem>) {
        let mut problems = Vec::new();
        let parsed = parse_month(text, ym("2026-05"), "2026-05.tsv", &mut problems);
        (parsed, problems)
    }

    #[test]
    fn previous_balance_round_trips() {
        for cents in [150000, -2550, 0] {
            let text = render_month(Cents::from(cents), []);
            let (parsed, problems) = parse(&text);
            assert!(problems.is_empty(), "{problems:?}");
            assert_eq!(parsed.previous, Some(Cents::from(cents)));
        }
        assert_eq!(
            render_month(Cents::from(0), []),
            "\t\tPrevious balance\t\t0.00\t0.00\n"
        );
        assert_eq!(
            render_month(Cents::from(-2550), []),
            "\t\tPrevious balance\t\t\t25.50\n"
        );
    }

    #[test]
    fn entries_round_trip() {
        let text = "\t\tPrevious balance\t\t10.00\t\n\
                    01\tbank\tSalary\twork\t3000.00\t\n\
                    03\twallet\tLunch\tfood,out\t\t25.50\tFood/Eating out\n";
        let (parsed, problems) = parse(text);
        assert!(problems.is_empty(), "{problems:?}");
        assert_eq!(parsed.entries.len(), 2);
        assert_eq!(parsed.entries[0].1.category, None);
        assert_eq!(parsed.entries[1].0, 3);
        let lunch = &parsed.entries[1].1;
        assert_eq!(lunch.kind, Kind::Expense);
        assert_eq!(lunch.signed(), Cents::from(-2550));
        assert_eq!(lunch.tags.to_string(), "food,out");

        let rendered = render_month(Cents::from(1000), parsed.entries.iter().map(|(_, e)| e));
        assert_eq!(rendered, text);
    }

    #[test]
    fn reading_is_lenient() {
        let text = "\r\n\t\tPrevious balance\r\n\n3\tbank\tLunch\t\t\t25,5\r\n";
        let (parsed, problems) = parse(text);
        assert!(problems.is_empty(), "{problems:?}");
        assert_eq!(parsed.previous, Some(Cents::empty()));
        assert_eq!(parsed.entries[0].1.amount.cents(), Cents::from(2550));
        assert_eq!(parsed.entries[0].0, 4);
    }

    #[test]
    fn files_without_previous_balance_are_accepted() {
        let (parsed, problems) = parse("01\tbank\tSalary\t\t1.00\t\n");
        assert!(problems.is_empty(), "{problems:?}");
        assert_eq!(parsed.previous, None);
    }

    #[test]
    fn reports_invalid_lines() {
        let text = "\t\tPrevious balance\t\t\t\n\
                    32\tbank\tBad day\t\t1.00\t\n\
                    01\tBank\tBad account\t\t1.00\t\n\
                    01\tbank\t\t\t1.00\t\n\
                    01\tbank\tBoth\t\t1.00\t1.00\n\
                    01\tbank\tNeither\t\t\t\n\
                    01\tbank\tZero\t\t0.00\t\n\
                    \t\tPrevious balance\t\t\t\n\
                    01\tbank\tBad category\t\t1.00\t\tHouse//Repairs\n\
                    01\tbank\tGood\t\t1.00\t\n";
        let (parsed, problems) = parse(text);
        let lines: Vec<_> = problems.iter().map(|p| p.line.unwrap()).collect();
        assert_eq!(lines, [2, 3, 4, 5, 6, 7, 8, 9]);
        assert_eq!(parsed.entries.len(), 1);
        assert_eq!(
            problems[0].to_string(),
            "2026-05.tsv:2: invalid day \"32\" for 2026-05"
        );
    }

    #[test]
    fn unknown_fields_are_ignored_and_kept() {
        let text = "\t\tPrevious balance\t\t0.00\t0.00\n\
                    01\tbank\tSalary\t\t1.00\t\tWork\tnew\t\tfields\n\
                    02\tbank\tLunch\t\t\t1.00\t\tnew\n";
        let (parsed, problems) = parse(text);
        assert!(problems.is_empty(), "{problems:?}");
        assert_eq!(parsed.entries[0].1.extra, "new\t\tfields");
        assert_eq!(parsed.entries[1].1.category, None);
        let rendered = render_month(Cents::empty(), parsed.entries.iter().map(|(_, e)| e));
        assert_eq!(rendered, text);

        let mut problems = Vec::new();
        let text = "bank\tMain\tblue\nwallet\tCash\n";
        let accounts = parse_accounts(text, ACCOUNTS_FILE, &mut problems);
        assert!(problems.is_empty(), "{problems:?}");
        assert_eq!(accounts[0].description(), "Main");
        assert_eq!(render_accounts(&accounts), text);
    }

    #[test]
    fn parses_accounts() {
        let mut problems = Vec::new();
        let accounts = parse_accounts(
            "bank\tMain bank account\n\nwallet\tCash\nbank\tAgain\nbad\n2x\tInvalid\n",
            ACCOUNTS_FILE,
            &mut problems,
        );
        let shortcuts: Vec<_> = accounts.iter().map(|a| a.shortcut().as_str()).collect();
        assert_eq!(shortcuts, ["bank", "wallet"]);
        let lines: Vec<_> = problems.iter().map(|p| p.line.unwrap()).collect();
        assert_eq!(lines, [4, 5, 6]);
        assert_eq!(
            render_accounts(&accounts),
            "bank\tMain bank account\nwallet\tCash\n"
        );
    }
}
