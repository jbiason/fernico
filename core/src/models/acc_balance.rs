//! Balance for accounts

use chrono::{Datelike, Months, NaiveDate};
use sqlx::{SqliteConnection, SqlitePool};

use super::{account::Account, balancing::Balancing};

#[derive(sqlx::FromRow)]
pub struct AccBalance {
    pub calendar: NaiveDate,
    pub account: String,
    #[sqlx(flatten)]
    pub previous: Balancing,
    #[sqlx(flatten)]
    pub balance: Balancing,
}

impl AccBalance {
    pub async fn save(&self, pool: &SqlitePool) {
        sqlx::query(
            "INSERT INTO acc_balance 
            (calendar, account, previous_credit, previous_debit, credit, debit)
            VALUES
            ($1, $2, $3, $4, $5, $6)
            ON CONFLICT (calendar, account)
            DO UPDATE SET
                previous_credit = $3,
                previous_debit = $4,
                credit = $5,
                debit = $6",
        )
        .bind(&self.calendar)
        .bind(&self.account)
        .bind(&self.previous.credit)
        .bind(&self.previous.debit)
        .bind(&self.balance.credit)
        .bind(&self.balance.debit)
        .execute(pool)
        .await
        .unwrap();
    }

    pub async fn get(date: &NaiveDate, account: &Account, pool: &SqlitePool) -> Self {
        let mut conn = pool.acquire().await.unwrap();
        let actual_date = date.with_day(1).unwrap();
        if let Some(current) = AccBalance::get_by_date(&actual_date, account, &mut conn).await {
            current
        } else {
            if let Some(previous) = AccBalance::get_before(&actual_date, account, &mut conn).await {
                let mut walker = previous.calendar + Months::new(1);
                let cred = previous.balance.credit;
                let deb = previous.balance.debit;

                while walker < actual_date {
                    let intermedium = AccBalance {
                        calendar: walker,
                        account: account.id.to_string(),
                        previous: Balancing::new(cred, deb),
                        balance: Balancing::empty(),
                    };
                    intermedium.save(pool).await;

                    walker = walker + Months::new(1);
                }

                Self {
                    calendar: actual_date,
                    account: account.id.to_string(),
                    previous: previous.balance,
                    balance: Balancing::empty(),
                }
            } else {
                // Easy! We are the first balance *ever*!
                Self {
                    calendar: actual_date,
                    account: account.id.to_string(),
                    previous: Balancing::empty(),
                    balance: Balancing::empty(),
                }
            }
        }
    }

    async fn get_by_date(
        date: &NaiveDate,
        account: &Account,
        conn: &mut SqliteConnection,
    ) -> Option<AccBalance> {
        sqlx::query_as("SELECT calendar, account, previous_credit, previous_debit, credit, debit FROM acc_balance WHERE calendar = $1 AND account = $2")
            .bind(&date)
            .bind(&account.id)
            .fetch_one(conn)
            .await.ok()
    }

    async fn get_before(
        date: &NaiveDate,
        account: &Account,
        conn: &mut SqliteConnection,
    ) -> Option<AccBalance> {
        sqlx::query_as("SELECT calendar, account, previous_credit, previous_debit, credit, debit FROM acc_balance WHERE account = $2 AND date(calendar) < date($1) ORDER BY calendar")
            .bind(&date)
            .bind(&account.id)
            .fetch_one(conn)
            .await.ok()
    }
}
