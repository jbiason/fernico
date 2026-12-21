//! Command line arguments (PRD §9).

use std::path::PathBuf;

use chrono::NaiveDate;
use clap::{ArgAction, Args, Parser, Subcommand};
use fernico_core::{Amount, Shortcut, Tags, ValidationError};

/// A personal finance manager that keeps its data in plain TSV files.
#[derive(Parser)]
#[command(name = "fernico", version)]
pub struct Arg {
    /// Directory where Fernico keeps its data files
    #[arg(
        long,
        global = true,
        default_value = ".",
        env = "FERNICO_DATA_DIR",
        value_name = "PATH"
    )]
    pub data_dir: PathBuf,

    /// Log more to stderr (-v info, -vv debug, -vvv trace)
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
    #[command(visible_alias = "income")]
    Credit(EntryArgs),

    /// Add an expense to an account
    #[command(visible_alias = "expense")]
    Debit(EntryArgs),

    /// Move money from one account to another
    Transfer(TransferArgs),

    /// Import a list of entries for one account from a TSV file
    Import(ImportArgs),

    /// Check that the data files are consistent
    Check,

    /// Regenerate account files and Previous balance lines from the month files
    Rebuild,

    /// Start the TUI (the same as running fernico without a command)
    Tui,
}

#[derive(Subcommand)]
pub enum AccountCommand {
    /// Add an account
    Add(AccountArgs),

    /// List the accounts, as `shortcut<TAB>description`
    #[command(visible_alias = "list")]
    Ls,

    /// Change an account's description
    Edit(AccountArgs),

    /// Remove an account and all its entries
    Rm(RemoveArgs),
}

#[derive(Args)]
pub struct AccountArgs {
    /// The account's shortcut: lowercase letters, digits and '_', starting with a letter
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
pub struct ImportArgs {
    /// Shortcut of the account the entries belong to
    pub account: Shortcut,

    /// TSV file with `date<TAB>description<TAB>tags<TAB>income<TAB>expense` lines
    pub file: PathBuf,

    /// Only validate the file and show what would change
    #[arg(long)]
    pub dry_run: bool,
}

fn parse_tags(value: &str) -> Result<Tags, ValidationError> {
    Tags::parse(value)
}
