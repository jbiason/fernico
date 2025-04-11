//! Import movements.

use std::str::FromStr;

use chrono::NaiveDate;
use tokio::{
    fs::File,
    io::{BufReader, Lines},
};

use crate::{Account, Category, Cents, Connection, Movement};

use super::errors::ImportError;

pub async fn import(
    lines: &mut Lines<BufReader<File>>,
    pool: &Connection,
) -> Result<(), ImportError> {
    let mut count = 1;
    let mut errors = Vec::new();
    while let Ok(Some(line)) = lines.next_line().await {
        count += 1;
        if line.trim().is_empty() {
            continue;
        }

        let mut frags = line.split(',');
        let Some(account) = frags.next() else {
            errors.push(ImportError::NoAccount(count));
            continue;
        };

        let Some(date) = frags.next() else {
            errors.push(ImportError::NoDate(count));
            continue;
        };

        let Ok(date) = NaiveDate::from_str(date) else {
            errors.push(ImportError::InvalidDate(count));
            continue;
        };

        let Some(category) = frags.next() else {
            errors.push(ImportError::NoCategory(count));
            continue;
        };

        let credit = frags.next().unwrap_or("0");
        let Ok(credit) = Cents::from_str(credit) else {
            errors.push(ImportError::InvalidCredit(count));
            continue;
        };

        let debit = frags.next().unwrap_or("0");
        let Ok(debit) = Cents::from_str(debit) else {
            errors.push(ImportError::InvalidDebit(count));
            continue;
        };

        if (debit + credit).is_empty() {
            errors.push(ImportError::EmptyValues(count));
            continue;
        };

        let description = frags.next().map(|x| x.to_string());

        let Some(account) = Account::get(account, pool).await else {
            errors.push(ImportError::AccoutDoesntExist(count));
            continue;
        };

        let category = Category::assert(category, pool).await;
        let movement = Movement::new(date, account, category, credit, debit, description);
        movement.save(pool).await;
    }

    if errors.is_empty() {
        Ok(())
    } else {
        Err(ImportError::ImportErrors(errors))
    }
}
