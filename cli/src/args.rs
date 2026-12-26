//! Command line arguments (PRD §9).

use std::{path::PathBuf, str::FromStr};

use chrono::NaiveDate;
use clap::{ArgAction, Args, Parser, Subcommand};
use fernico_core::{Amount, Category, Shortcut, Tags, ValidationError, YearMonth};

const MAIN_HELP: &str = "\
Examples:
  fernico account add bank Main bank account
  fernico credit bank 3000 Salary
  fernico debit wallet 25,50 Lunch at the corner --category Food/Out
  fernico transfer bank wallet 100 --date 2026-05-03
  fernico report 2026-05       Balance of each category in a month
  fernico                      Browse and change the data in the TUI

Data files:
  accounts.tsv       The accounts: shortcut and description.
  2026-05.tsv        The entries of a month, for every account.
  bank-2026-05.tsv   The entries of one account in a month.

  The month files hold the data. The account files and each file's first line
  (Previous balance) are derived from them, and are rewritten on every change.
  The files can be edited by hand; `fernico check` finds mistakes and
  `fernico rebuild` regenerates the derived data. The README describes the
  format in full.

Exit codes:
  0  Success
  1  Usage or validation error, or a declined confirmation
  2  Problems in the data files
  3  I/O error, or another fernico holding the lock for too long";

const IMPORT_HELP: &str = "\
File format:
  One entry per line, no header, with fields separated by tabs:

    date<TAB>description<TAB>tags<TAB>income<TAB>expense<TAB>category

  For example, a loan:

    2027-01-10<TAB>Car loan 1/24<TAB>loan<TAB><TAB>350.00<TAB>Vehicle/Loan
    2027-02-10<TAB>Car loan 2/24<TAB>loan<TAB><TAB>350.00<TAB>Vehicle/Loan

  The date is YYYY-MM-DD. Tags are comma-separated and may be empty. Exactly one
  of income and expense has a value, greater than zero, with `.` or `,` as the
  decimal separator. The category is optional. Lines do not need to be sorted.

  Every line is checked first, and all problems are reported with their line
  numbers. If any line is invalid, nothing is written.";

/// A personal finance manager that keeps its data in plain TSV files.
///
/// Without a command, Fernico opens its terminal interface (TUI). The commands
/// change or check the same files from the shell or from scripts.
#[derive(Parser)]
#[command(name = "fernico", version, after_long_help = MAIN_HELP)]
pub struct Arg {
    /// Directory where Fernico keeps its data files
    ///
    /// It is created when the first file is written.
    #[arg(
        long,
        global = true,
        default_value = ".",
        env = "FERNICO_DATA_DIR",
        value_name = "PATH"
    )]
    pub data_dir: PathBuf,

    /// Log more to stderr (-v info, -vv debug, -vvv trace)
    ///
    /// In the TUI, logs go to $XDG_STATE_HOME/fernico/fernico.log
    /// (~/.local/state/fernico/fernico.log) instead. RUST_LOG also works.
    #[arg(short, long, global = true, action = ArgAction::Count)]
    pub verbose: u8,

    /// Without a command, the TUI starts
    #[command(subcommand)]
    pub command: Option<Commands>,
}

#[derive(Subcommand)]
pub enum Commands {
    /// Manage accounts
    #[command(subcommand)]
    Account(AccountCommand),

    /// Add an income to an account
    ///
    /// The entry goes after the other entries of the same day. Prints the
    /// entry and the account's balance at the end of its month.
    #[command(visible_alias = "income")]
    Credit(EntryArgs),

    /// Add an expense to an account
    ///
    /// The entry goes after the other entries of the same day. Prints the
    /// entry and the account's balance at the end of its month.
    #[command(visible_alias = "expense")]
    Debit(EntryArgs),

    /// Move money from one account to another
    ///
    /// Adds two entries on the same day: an expense "Transfer to <to>" in the
    /// first account and an income "Transfer from <from>" in the second, using
    /// the accounts' descriptions.
    Transfer(TransferArgs),

    /// Import a list of entries for one account from a TSV file
    ///
    /// Meant for lists that span many months, such as a loan's payments. The
    /// entries are spread over the month and account files of their dates, and
    /// everything is written in one go. Dates in the future are fine.
    #[command(after_long_help = IMPORT_HELP)]
    Import(ImportArgs),

    /// Show the balance of each category as a tree
    ///
    /// Each category includes everything below it. Spending is negative.
    /// The largest balances come first, whether income or expenses.
    /// Transfers have no category, so they are part of "(uncategorized)",
    /// where the two halves cancel out unless --account is given.
    Report(ReportArgs),

    /// Check that the data files are consistent
    ///
    /// Reports every problem found, such as unreadable lines, unknown accounts,
    /// missing months, wrong Previous balance lines or account files that do
    /// not match the month files. Exits with 2 if there are any.
    Check,

    /// Regenerate account files and Previous balance lines from the month files
    ///
    /// Sorts the month files by day, adds missing months, and rewrites every
    /// account file and Previous balance line. Account files of accounts that
    /// are no longer in accounts.tsv are deleted. Refuses to run, and writes
    /// nothing, if the month files themselves have errors. Running it twice
    /// changes nothing the second time.
    Rebuild,

    /// Start the TUI (the same as running fernico without a command)
    Tui,
}

#[derive(Subcommand)]
pub enum AccountCommand {
    /// Add an account
    Add(AccountArgs),

    /// List the accounts by shortcut, as `shortcut<TAB>description`
    #[command(visible_alias = "list")]
    Ls,

    /// Change an account's description
    Edit(AccountArgs),

    /// Remove an account and all its entries
    ///
    /// Deletes the account from accounts.tsv, its entries from the month files
    /// and its account files. The other half of each transfer stays in the
    /// other account. If the account has entries, Fernico asks first; without
    /// a terminal to ask on, it refuses unless --yes is given.
    Rm(RemoveArgs),
}

#[derive(Args)]
pub struct AccountArgs {
    /// The account's shortcut: lowercase letters, digits and '_', starting with a letter
    ///
    /// 1 to 16 characters; "general" is reserved. Entries refer to the account
    /// by its shortcut, which cannot be changed later.
    pub shortcut: Shortcut,

    /// The account's description (the remaining words)
    #[arg(required = true, num_args = 1..)]
    pub description: Vec<String>,
}

#[derive(Args)]
pub struct RemoveArgs {
    /// Shortcut of the account to remove
    pub shortcut: Shortcut,

    /// Remove the account and its entries without asking
    #[arg(short, long)]
    pub yes: bool,
}

#[derive(Args)]
pub struct EntryArgs {
    /// Shortcut of the account
    pub account: Shortcut,

    /// The value, greater than zero, with up to two decimals (`.` or `,`)
    pub value: Amount,

    /// Description of the entry (the remaining words)
    #[arg(required = true, num_args = 1..)]
    pub description: Vec<String>,

    /// Date of the entry, as YYYY-MM-DD [default: today]
    #[arg(long, value_name = "YYYY-MM-DD")]
    pub date: Option<NaiveDate>,

    /// Comma-separated tags
    #[arg(long, value_parser = parse_tags, value_name = "TAGS")]
    pub tags: Option<Tags>,

    /// Category, as a path such as House/Repairs
    ///
    /// The entry also counts in each parent category. Categories do not need
    /// to be created first.
    #[arg(long, value_name = "PATH")]
    pub category: Option<Category>,
}

#[derive(Args)]
pub struct TransferArgs {
    /// Shortcut of the account the money leaves
    pub from: Shortcut,

    /// Shortcut of the account the money goes to
    pub to: Shortcut,

    /// The value, greater than zero, with up to two decimals (`.` or `,`)
    pub value: Amount,

    /// Date of the transfer, as YYYY-MM-DD [default: today]
    #[arg(long, value_name = "YYYY-MM-DD")]
    pub date: Option<NaiveDate>,
}

#[derive(Args)]
pub struct ReportArgs {
    /// A month (2026-05) or a year (2026) [default: the current month]
    #[arg(conflicts_with_all = ["from", "to"])]
    pub period: Option<Period>,

    /// First month, as YYYY-MM [default: the first month with data]
    #[arg(long, value_name = "YYYY-MM")]
    pub from: Option<YearMonth>,

    /// Last month, as YYYY-MM [default: the last month with data]
    #[arg(long, value_name = "YYYY-MM")]
    pub to: Option<YearMonth>,

    /// Only the entries of this account
    #[arg(long, value_name = "SHORTCUT")]
    pub account: Option<Shortcut>,

    /// Print `category<TAB>balance` lines, for spreadsheets and scripts
    ///
    /// Each line has only the entries directly in that category, not the ones
    /// below it, so the balances can be summed. Entries without a category are
    /// on a line with an empty category.
    #[arg(long)]
    pub tsv: bool,
}

/// The months of a report given as one argument: a month or a whole year.
#[derive(Debug, Clone, Copy)]
pub struct Period {
    pub first: YearMonth,
    pub last: YearMonth,
}

impl FromStr for Period {
    type Err = String;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        if let Ok(month) = value.parse() {
            return Ok(Self {
                first: month,
                last: month,
            });
        }
        Some(value)
            .filter(|v| v.len() == 4 && v.bytes().all(|b| b.is_ascii_digit()))
            .and_then(|v| v.parse().ok())
            .and_then(|year| {
                Some(Self {
                    first: YearMonth::new(year, 1)?,
                    last: YearMonth::new(year, 12)?,
                })
            })
            .ok_or_else(|| "expected a month (YYYY-MM) or a year (YYYY)".to_string())
    }
}

#[derive(Args)]
pub struct ImportArgs {
    /// Shortcut of the account the entries belong to
    pub account: Shortcut,

    /// TSV file with `date<TAB>description<TAB>tags<TAB>income<TAB>expense<TAB>category` lines
    pub file: PathBuf,

    /// Only validate the file and show what would change
    #[arg(long)]
    pub dry_run: bool,
}

fn parse_tags(value: &str) -> Result<Tags, ValidationError> {
    Tags::parse(value)
}
