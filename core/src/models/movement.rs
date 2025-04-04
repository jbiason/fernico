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
        description: Option<String>
    ) -> Self {
        Self {
            id: None,
            calendar: date,
            account,
            category,
            credit,
            debit,
            description,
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
        global.save(pool).await;
        account.save(pool).await;

        let mut conn = pool.acquire().await.unwrap();
        sqlx::query(
            "INSERT INTO movement
            (calendar, account, category, credit, debit, description)
            values
            ($1, $2, $3, $4, $5, $6)",
        )
        .bind(&self.calendar)
        .bind(&self.account.id)
        .bind(&self.category.id)
        .bind(&self.credit)
        .bind(&self.debit)
        .bind(&self.description)
        .execute(&mut *conn)
        .await
        .unwrap();
    }
}
