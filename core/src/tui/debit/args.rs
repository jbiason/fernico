use clap::Args;

use crate::models::cents::Cents;

#[derive(Args)]
pub struct DebitArgs {
    /// Short name of the account where the debit is being extracted
    pub account: String,

    /// Value being extracted
    pub value: Cents,

    /// Optional note.
    pub note: Option<String>,
}
