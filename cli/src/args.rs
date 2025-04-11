use core::Cents;
use std::path::PathBuf;

use clap::{Args, Parser, Subcommand, ValueEnum};

#[derive(Parser)]
pub(crate) struct Arg {
    /// Path where Fernico will store its database
    #[arg(default_value = "./", env = "FERNICO_DB_PATH")]
    pub(crate) base: PathBuf,

    #[command(subcommand)]
    pub command: Commands,
}

#[derive(Subcommand)]
pub enum Commands {
    /// Account management
    #[command(subcommand)]
    Account(AccountArgs),

    /// Import data from CSV files
    #[command()]
    Import(ImportArgs),

    /// Export data to CSV files.
    #[command()]
    Export(ExportArgs),

    /// Add a credit movement
    #[command()]
    Credit(CreditArgs),

    /// Add a debit movement
    #[command()]
    Debit(DebitArgs),

    /// Transfer values from one account to another
    #[command()]
    Transfer(TransferArgs),
}

#[derive(Subcommand)]
pub enum AccountArgs {
    /// Add a new account
    Add(AddArgs),

    /// List the accounts
    List,
}

#[derive(Args)]
pub struct AddArgs {
    /// The short name/identifier for the account
    pub short: String,

    /// The full name for the account
    pub name: String,
}

#[derive(Args)]
pub struct DelArgs {
    /// Identifier of the account to be deleted
    pub short: String,
}

#[derive(Args)]
pub struct ImportArgs {
    /// Name of the file to be imported
    pub filename: PathBuf,
}

#[derive(ValueEnum, Clone)]
pub enum Export {
    /// Export accounts
    Accounts,

    /// Exports movement
    Movements,
}

#[derive(Args)]
pub struct ExportArgs {
    /// Content to be exported
    #[arg(value_enum)]
    pub export: Export,

    /// File to save the results
    pub filename: PathBuf,
}

#[derive(Args)]
pub struct CreditArgs {
    /// Short name of the account receiving the credit
    pub account: String,

    /// Value being received
    pub value: Cents,

    /// Optional note.
    pub note: Option<String>,
}

#[derive(Args)]
pub struct DebitArgs {
    /// Short name of the account where the debit is being extracted
    pub account: String,

    /// Value being extracted
    pub value: Cents,

    /// Optional note.
    pub note: Option<String>,
}

#[derive(Args)]
pub struct TransferArgs {
    /// Short name of the account being debited
    pub debit: String,

    /// Short name of the account being credited
    pub credit: String,

    /// Value being transferred
    pub value: Cents,

    /// Optional note
    pub note: Option<String>,
}
