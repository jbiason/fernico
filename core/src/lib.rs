//! Core of Fernico: domain types, the TSV files, the ledger engine and its storage.
//!
//! Month files (`{year}-{month}.tsv`) hold the real data. Account files and the "Previous balance"
//! lines are derived from them: [`Ledger::render`] regenerates them on every write, and [`verify`]
//! checks that a set of files is consistent.

mod account;
mod category;
mod cents;
mod entry;
mod import;
mod ledger;
mod month;
mod problem;
mod report;
mod store;
mod tsv;
mod validation;
mod verify;

pub use account::{Account, Shortcut};
pub use category::Category;
pub use cents::{Cents, ParseCentsError};
pub use entry::{Amount, Description, Entry, Kind, Tags};
pub use import::parse_import;
pub use ledger::{EntryId, Ledger, LedgerError, Scope, Usage};
pub use month::{ParseYearMonthError, YearMonth};
pub use problem::Problem;
pub use report::{Report, ReportRow, RowKind};
pub use store::{Changes, DataDir, Lock, StoreError};
pub use tsv::{FileName, Files};
pub use validation::ValidationError;
pub use verify::verify;
