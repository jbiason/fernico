use clap::Args;

use crate::models::cents::Cents;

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
