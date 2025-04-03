//! Command line arguments for "credit".

use clap::Args;

use crate::models::cents::Cents;

#[derive(Args)]
pub struct CreditArgs {
    /// Short name of the account receiving the credit
    pub account: String,

    /// Value being received
    pub value: Cents,

    /// Optional note.
    pub note: Option<String>,
}
