//! Movement management.

use sqlx::{
    types::{chrono::NaiveDate, Decimal},
    SqlitePool,
};

use super::{account::Account, balance::Balance, category::Category};

#[derive(sqlx::FromRow)]
pub struct Movement {
    pub id: Option<i32>,
    pub calendar: NaiveDate,
    pub account: Account,
    pub category: Category,
    pub credit: Decimal,
    pub debit: Decimal,
    pub description: Option<String>,
    pub related: Option<i32>,
}

impl Movement {
    pub fn new(
        date: NaiveDate,
        account: Account,
        category: Category,
        credit: Decimal,
        debit: Decimal,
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
        let global = Balance::get(&self.calendar, pool).await;
        let account = AccBalance::get(&self.calendar, &self.account, pool).await;
    }
}
