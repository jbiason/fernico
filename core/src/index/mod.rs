use crate::{Balance, Connection};

pub(crate) mod account;
pub(crate) mod general;

pub(crate) use account::Account;
pub(crate) use general::General;

/// Trait defining how indexes for balances should work.
pub(crate) trait Index: Sized + PartialOrd + PartialEq + std::fmt::Debug {
    /// Retrieve the balance for the current position of the index; should return None if there is
    /// none for it.
    async fn get(&self, conn: &Connection) -> Option<Balance>;

    /// Retrieve the previous index and balance from the database, from the current one. Return
    /// None if there is no balance before this one.
    async fn prev(&self, conn: &Connection) -> Option<(Self, Balance)>;

    /// Retrieve the next index and balance from the database, from the current one. Return None if
    /// there is no balance after this one.
    async fn next(&self, conn: &Connection) -> Option<(Self, Balance)>;

    /// Retrieve the next logical balance, which may not exist in the database. For example, if the
    /// database contains balances for 2025-01-01 and 2025-04-01, `advance`ing from the former
    /// should produce a balance from 2025-02-01. The `balance` will either be the values from the
    /// database or an empty value if there is no balance in the advanced date in the database.
    async fn advance(&self, conn: &Connection) -> (Self, Balance);

    /// Save the balance in the database.
    async fn save(&self, balance: &Balance, conn: &Connection);
}
