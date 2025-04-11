//! Import accounts

use tokio::{
    fs::File,
    io::{BufReader, Lines},
};

use crate::{Account, Connection};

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
        let Some(short) = frags.next() else {
            errors.push(ImportError::NoAccount(count));
            continue;
        };

        let Some(name) = frags.next() else {
            errors.push(ImportError::NoName(count));
            continue;
        };

        let account = Account::new(short, name);
        account.save(pool).await;
    }

    if errors.is_empty() {
        Ok(())
    } else {
        Err(ImportError::ImportErrors(errors))
    }
}
