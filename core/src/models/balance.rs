use std::str::FromStr;

use chrono::{Datelike, Months, NaiveDate};
use sqlx::{
    prelude::FromRow, sqlite::SqliteRow, types::Decimal, Row, SqliteConnection, SqlitePool,
};

pub struct Balance {
    pub calendar: NaiveDate,
    pub previous_credit: Decimal,
    pub previous_debit: Decimal,
    pub credit: Decimal,
    pub debit: Decimal,
}

// For some reason, "Decimal" is not implemented for SqliteRow...
impl FromRow<'_, SqliteRow> for Balance {
    fn from_row(row: &'_ SqliteRow) -> Result<Self, sqlx::Error> {
        let calendar = row.try_get("calendar")?;
        let previous_cred = row.try_get("previous_credit")?;
        let previous_deb = row.try_get("previous_credit")?;
        let cred = row.try_get("credit")?;
        let deb = row.try_get("debit")?;

        Ok(Self {
            calendar: NaiveDate::from_str(calendar).unwrap(),
            previous_credit: Decimal::from_str(previous_cred).unwrap(),
            previous_debit: Decimal::from_str(previous_deb).unwrap(),
            credit: Decimal::from_str(cred).unwrap(),
            debit: Decimal::from_str(deb).unwrap(),
        })
    }
}

impl Balance {
    /// Save/update the current balance in the database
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
        .bind(&self.previous_credit)
        .bind(&self.previous_debit)
        .bind(&self.credit)
        .bind(&self.debit)
        .execute(pool)
        .await
        .unwrap();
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
                let cred = previous.credit;
                let deb = previous.debit;

                while walker < actual_date {
                    let intermedium = Balance {
                        calendar: walker,
                        previous_credit: cred,
                        previous_debit: deb,
                        credit: Decimal::new(0, 0),
                        debit: Decimal::new(0, 0),
                    };
                    intermedium.save(pool).await;

                    walker = walker + Months::new(1);
                }

                Self {
                    calendar: actual_date,
                    previous_credit: previous.credit,
                    previous_debit: previous.debit,
                    credit: Decimal::new(0, 0),
                    debit: Decimal::new(0, 0),
                }
            } else {
                // Easy! We are the first balance *ever*!
                Self {
                    calendar: actual_date,
                    previous_credit: Decimal::new(0, 0),
                    previous_debit: Decimal::new(0, 0),
                    credit: Decimal::new(0, 0),
                    debit: Decimal::new(0, 0),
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

    async fn get_before(date: &NaiveDate, pool: &mut SqliteConnection) -> Option<Balance> {
        sqlx::query_as("SELECT calendar, previous_credit, previous_debit, credit, debit FROM balance WHERE date(calendar) < date($1) ORDER BY calendar")
            .bind(&date)
            .fetch_one(pool)
            .await
            .ok()
    }
}
