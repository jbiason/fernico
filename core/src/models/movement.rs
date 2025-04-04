//! Movement management.

use sqlx::{types::chrono::NaiveDate, SqlitePool};

use super::{
    acc_balance::AccBalance, account::Account, balance::Balance, category::Category, cents::Cents,
};

#[derive(sqlx::FromRow)]
pub struct Movement {
    pub id: Option<i32>,
    pub calendar: NaiveDate,
    pub account: Account,
    pub category: Category,
    pub credit: Cents,
    pub debit: Cents,
    pub description: Option<String>,
    pub related: Option<i32>,
}

impl Movement {
    pub fn new(
        date: NaiveDate,
        account: Account,
        category: Category,
        credit: Cents,
        debit: Cents,
    ) -> Self {
        Self {
            id: None,
            calendar: date,
            account,
            category,
            credit,
            debit,
            description: None,
            related: None,
        }
    }

    pub fn description(self, description: String) -> Self {
        Self {
            description: Some(description.to_string()),
            ..self
        }
    }

    pub fn related(self, related: &Movement) -> Self {
        Self {
            related: Some(related.id.unwrap()),
            ..self
        }
    }

    pub async fn save(&self, pool: &SqlitePool) {
        // grab the previous balances
        let mut global = Balance::get(&self.calendar, pool).await;
        let mut account = AccBalance::get(&self.calendar, &self.account, pool).await;

        // Update balances
        global.balance.credit(&self.credit);
        global.balance.debit(&self.debit);

        account.balance.credit(&self.credit);
        account.balance.debit(&self.debit);

        // Save everything
    }
}
