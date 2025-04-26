use std::{ops::Deref, str::FromStr};

use chrono::{Datelike, Months, NaiveDate};
use sqlx::{sqlite::SqliteRow, Row};

use crate::{Balance, Connection};

use super::Index;

#[derive(Debug)]
pub(crate) struct General {
    calendar: NaiveDate,
}

impl From<&SqliteRow> for General {
    fn from(row: &SqliteRow) -> Self {
        let date = row.try_get::<&str, &str>("calendar").unwrap();
        let calendar = NaiveDate::from_str(date).unwrap();
        Self { calendar }
    }
}

impl General {
    pub fn new(date: &NaiveDate) -> Self {
        let normalized = date.with_day(1).unwrap();
        Self {
            calendar: normalized,
        }
    }
}

impl Index for General {
    async fn get(&self, conn: &Connection) -> Option<crate::Balance> {
        sqlx::query("SELECT 
                calendar,
                previous_credit,
                previous_debit,
                credit,
                debit
            FROM 
                balance 
            WHERE 
                calendar = $1")
            .bind(&self.calendar)
            .fetch_one(conn.deref())
            .await
            .ok().map(|x| x.into())
    }

    async fn prev(&self, conn: &Connection) -> Option<(Self, crate::Balance)> {
        sqlx::query("SELECT calendar, previous_credit, previous_debit, credit, debit, FROM balance WHERE calendar < date($1)")
            .bind(&self.calendar)
            .fetch_one(conn.deref())
            .await
            .ok().map(|x| (General::from(&x), x.into()))
    }

    async fn next(&self, conn: &Connection) -> Option<(Self, crate::Balance)> {
        sqlx::query("SELECT calendar, previous_credit, previous_debit, credit, debit, FROM balance WHERE calendar > date($1)")
            .bind(&self.calendar)
            .fetch_one(conn.deref())
            .await
            .ok().map(|x| (General::from(&x), x.into()))
    }

    async fn advance(&self, conn: &Connection) -> (Self, crate::Balance) {
        let forward = self.calendar + Months::new(1);
        let balance = sqlx::query("SELECT calendar, previous_credit, previous_debit, credit, debit, FROM balance WHERE calendar = $1")
            .bind(&forward)
            .fetch_one(conn.deref())
            .await
            .ok()
            .map(|x| x.into())
            .unwrap_or(crate::Balance::empty());
        (General::new(&forward), balance)
    }

    async fn save(&self, balance: &Balance, conn: &Connection) {
        let mut conn = conn.acquire().await.unwrap();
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
        .bind(&balance.prev_credit)
        .bind(&balance.prev_debit)
        .bind(&balance.credit)
        .bind(&balance.debit)
        .execute(&mut *conn)
        .await
        .unwrap();
    }
}

impl PartialEq for General {
    fn eq(&self, other: &Self) -> bool {
        self.calendar == other.calendar
    }
}

impl PartialOrd for General {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        self.calendar.partial_cmp(&other.calendar)
    }
}
