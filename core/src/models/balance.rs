use chrono::{Datelike, Months, NaiveDate};
use sqlx::{SqliteConnection, SqlitePool};

use super::{balancing::Balancing, cents::Cents};

#[derive(sqlx::FromRow)]
pub struct Balance {
    pub calendar: NaiveDate,
    #[sqlx(flatten)]
    pub previous: Balancing,
    #[sqlx(flatten)]
    pub balance: Balancing,
}

impl Balance {
    /// Add some credit to the current balance.
    pub fn credit(&mut self, credit: Cents) {
        self.balance.credit(&credit);
    }

    /// Add some debit to the current balance.
    pub fn debit(&mut self, debit: Cents) {
        self.balance.debit(&debit);
    }

    /// Save/update the current balance in the database.
    pub async fn save(&self, pool: &SqlitePool) {
        sqlx::query(
            "INSERT INTO balance 
            (calendar, previous_credit, previous_debit, credit, debit)
            VALUES 
            ($1, $2, $3, $4, $5)
            ON CONFLICT (calendar)
            DO UPDATE SET
        previous_credit = $2,
                previous_debit = $3,
                credit = $4,
                debit = $5",
        )
        .bind(&self.calendar)
        .bind(&self.previous.credit)
        .bind(&self.previous.debit)
        .bind(&self.balance.credit)
        .bind(&self.balance.debit)
        .execute(pool)
        .await
        .unwrap();

        // Now update the future balances (just in case there was a transaction updated in the
        // past).
        self.futures(pool).await;
    }

    /// Update all future balances from the current one.
    async fn futures(&self, pool: &SqlitePool) {
        let mut credit = self.balance.credit;
        let mut debit = self.balance.debit;

        let mut conn = pool.acquire().await.unwrap();

        let mut walker = self.calendar + Months::new(1);
        while let Some(in_the_future) = Balance::get_by_date(&walker, &mut conn).await {}
    }

    /// Gets the balance for the specified date. The date will be considered to be the first day of
    /// the month. A balance will *always* be returned, even if it there is no previous balance for
    /// the specified month.
    ///
    /// Note that, if a new entry is created, it is not automatically saved. The expected workflow
    /// it is either to display this zeroed balance, or to update it with new credit/debit values,
    /// and *then* saved.
    pub async fn get(date: &NaiveDate, pool: &SqlitePool) -> Self {
        let mut conn = pool.acquire().await.unwrap();
        let actual_date = date.with_day(1).unwrap();
        if let Some(current) = Balance::get_by_date(&actual_date, &mut conn).await {
            current
        } else {
            if let Some(previous) = Balance::get_before(&actual_date, &mut conn).await {
                let mut walker = previous.calendar + Months::new(1);
                let cred = previous.balance.credit;
                let deb = previous.balance.debit;

                while walker < actual_date {
                    let intermedium = Balance {
                        calendar: walker,
                        previous: Balancing::new(cred, deb),
                        balance: Balancing::empty(),
                    };
                    intermedium.save(pool).await;

                    walker = walker + Months::new(1);
                }

                Self {
                    calendar: actual_date,
                    previous: previous.balance,
                    balance: Balancing::empty(),
                }
            } else {
                // Easy! We are the first balance *ever*!
                Self {
                    calendar: actual_date,
                    previous: Balancing::empty(),
                    balance: Balancing::empty(),
                }
            }
        }
    }

    /// Get a balance for the specified date. If there isn't one, returns `None`.
    async fn get_by_date(date: &NaiveDate, pool: &mut SqliteConnection) -> Option<Balance> {
        sqlx::query_as("SELECT calendar, previous_credit, previous_debit, credit, debit FROM balance WHERE calendar = $1")
            .bind(&date)
            .fetch_one(pool)
            .await
            .ok()
    }

    /// Returns the balance from before the specified date. If there isn't a previous balance,
    /// returns `None`.
    async fn get_before(date: &NaiveDate, pool: &mut SqliteConnection) -> Option<Balance> {
        sqlx::query_as("SELECT calendar, previous_credit, previous_debit, credit, debit FROM balance WHERE date(calendar) < date($1) ORDER BY calendar")
            .bind(&date)
            .fetch_one(pool)
            .await
            .ok()
    }
}
