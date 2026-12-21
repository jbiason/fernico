//! Core of Fernico: domain types and, later, the TSV storage and the ledger engine.

mod cents;

pub use cents::{Cents, ParseCentsError};
