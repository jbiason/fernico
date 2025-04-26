use std::{ops::Deref, str::FromStr};

use chrono::{Datelike, Months, NaiveDate};
use sqlx::{sqlite::SqliteRow, Row};

use super::Index;

#[derive(Debug)]
pub(crate) struct Account {
    calendar: NaiveDate,
    account: String,
}

impl Account {
    pub fn new(date: &NaiveDate, short: String) -> Self {
        let normalized = date.with_day(1).unwrap();
        Self {
            calendar: normalized,
            account: short,
        }
    }
}

impl From<&SqliteRow> for Account {
    fn from(row: &SqliteRow) -> Self {
        let date = row.try_get::<&str, &str>("calendar").unwrap();
        let account = row.try_get::<&str, &str>("account").unwrap();

        let calendar = NaiveDate::from_str(date).unwrap();
        let account = account.to_string();

        Self { calendar, account }
    }
}

impl Index for Account {
    async fn get(&self, conn: &crate::Connection) -> Option<crate::Balance> {
        sqlx::query(
            "SELECT 
                account,
                calendar,
                previous_credit,
                previous_debit,
                credit,
                debit 
            FROM 
                acc_balance 
            WHERE 
                calendar = $1 
                AND account = $2",
        )
        .bind(&self.calendar)
        .bind(&self.account)
        .fetch_one(conn.deref())
        .await
        .ok()
        .map(|x| x.into())
    }

    async fn prev(&self, conn: &crate::Connection) -> Option<(Self, crate::Balance)> {
        sqlx::query(
            "SELECT 
                account,
                calendar,
                previous_credit,
                previous_debit,
                credit,
                debit 
            FROM 
                acc_balance 
            WHERE 
                calendar < date($1) 
                AND account = $2",
        )
        .bind(&self.calendar)
        .bind(&self.account)
        .fetch_one(conn.deref())
        .await
        .ok()
        .map(|x| (Account::from(&x), x.into()))
    }

    async fn next(&self, conn: &crate::Connection) -> Option<(Self, crate::Balance)> {
        sqlx::query(
            "SELECT 
                account,
                calendar,
                previous_credit,
                previous_debit,
                credit,
                debit 
            FROM 
                acc_balance 
            WHERE 
                calendar > date($1) 
                AND account = $2",
        )
        .bind(&self.calendar)
        .bind(&self.account)
        .fetch_one(conn.deref())
        .await
        .ok()
        .map(|x| (Account::from(&x), x.into()))
    }

    async fn advance(&self, conn: &crate::Connection) -> (Self, crate::Balance) {
        let forward = self.calendar + Months::new(1);
        let balance = sqlx::query(
            "SELECT 
                account,
                calendar,
                previous_credit,
                previous_debit,
                credit,
                debit 
            FROM 
                acc_balance 
            WHERE 
                calendar = $1 
                AND account = $2",
        )
        .bind(&forward)
        .bind(&self.account)
        .fetch_one(conn.deref())
        .await
        .ok()
        .map(|x| x.into())
        .unwrap_or(crate::Balance::empty());
        (Account::new(&forward, self.account.clone()), balance)
    }

    async fn save(&self, balance: &crate::Balance, conn: &crate::Connection) {
        let mut conn = conn.acquire().await.unwrap();
        sqlx::query(
            "INSERT INTO acc_balance 
            (account, calendar, previous_credit, previous_debit, credit, debit)
            VALUES
            ($1, $2, $3, $4, $5, $6)
            ON CONFLICT (calendar, account)
            DO UPDATE SET
                previous_credit = $3,
                previous_debit = $4,
                credit = $5,
                debit = $6",
        )
        .bind(&self.account)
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

impl PartialEq for Account {
    fn eq(&self, other: &Self) -> bool {
        self.calendar == other.calendar && self.account == other.account
    }
}

impl PartialOrd for Account {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        if self.account == other.account {
            self.calendar.partial_cmp(&other.calendar)
        } else {
            self.account.partial_cmp(&other.account)
        }
    }
}
