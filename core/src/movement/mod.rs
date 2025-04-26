//! Movement management.

use chrono::NaiveDate;

use crate::{balancing::Balancing, index, Account, Category, Cents, Connection};

#[derive(sqlx::FromRow, Debug)]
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
        description: Option<String>,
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

    pub async fn save(&self, pool: &Connection) {
        // grab the previous balances
        let global_idx = index::General::new(&self.calendar);
        let mut global = Balancing::new(global_idx, pool).await;
        global.credit(&self.credit);
        global.debit(&self.debit);
        tracing::debug!(?self, ?global);
        global.save(pool).await;

        let acc_idx = index::Account::new(&self.calendar, self.account.id.to_string());
        let mut account = Balancing::new(acc_idx, pool).await;
        account.credit(&self.credit);
        account.debit(&self.debit);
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
