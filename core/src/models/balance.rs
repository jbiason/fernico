use std::str::FromStr;

use chrono::{Datelike, Months, NaiveDate};
use sqlx::{prelude::FromRow, sqlite::SqliteRow, Row, SqliteConnection, SqlitePool};

use super::balancing::Balancing;

#[derive(Debug)]
pub struct Balance {
    pub calendar: NaiveDate,
    pub previous: Balancing,
    pub balance: Balancing,
}

impl FromRow<'_, SqliteRow> for Balance {
    fn from_row(row: &'_ SqliteRow) -> Result<Self, sqlx::Error> {
        let calendar = row.try_get("calendar").unwrap();
        let previous_credit = row.try_get::<i64, &str>("previous_credit").unwrap();
        let previous_debit = row.try_get::<i64, &str>("previous_debit").unwrap();
        let credit = row.try_get::<i64, &str>("credit").unwrap();
        let debit = row.try_get::<i64, &str>("debit").unwrap();

        Ok(Self {
            calendar: NaiveDate::from_str(calendar).unwrap(),
            previous: Balancing::new(previous_credit.into(), previous_debit.into()),
            balance: Balancing::new(credit.into(), debit.into()),
        })
    }
}

impl Balance {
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

        // XXX update future balances, in case someone added a movement in the past and this is not
        //     the last balance we have.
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
                println!("previous={previous:?}");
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
