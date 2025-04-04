use std::str::FromStr;

use chrono::NaiveDate;
use sqlx::SqlitePool;
use tokio::{
    fs::File,
    io::{AsyncBufReadExt, BufReader},
};

use crate::models::{account::Account, category::Category, cents::Cents, movement::Movement};

pub mod args;

pub async fn run(args: &args::ImportArgs, pool: &SqlitePool) {
    let file = File::open(&args.filename).await.unwrap();
    let buffer = BufReader::new(file);
    let mut lines = buffer.lines();

    let Ok(Some(header)) = lines.next_line().await else {
        println!("Missing header");
        return;
    };

    // Formats:
    // account: short,name
    // entry: short,date,credit,debit,category,note
    let mut frags = header.split(',');
    let _ = frags.next(); // it's "short" on both formats
    let field2 = frags.next();

    if field2 == Some("name") {
        import_accounts(&mut lines, pool).await;
    } else if field2 == Some("date") {
        import_entries(&mut lines, pool).await;
    } else {
        println!("Unknown format.");
        println!("Value formats are:");
        println!("Import accounts: short,name");
        println!("Import entries: short,date,category,credit,debit,note");
        println!("The first line is the header, where the fields above should be");
        println!("listed.");
    }
}

async fn import_accounts(lines: &mut tokio::io::Lines<BufReader<File>>, pool: &SqlitePool) {
    let mut count = 1;
    while let Ok(Some(line)) = lines.next_line().await {
        count += 1;
        if line.trim().is_empty() {
            continue;
        }

        let mut frags = line.split(',');
        let Some(short) = frags.next() else {
            println!("Line {count} does not have a short name; ignoring the line");
            continue;
        };

        let Some(name) = frags.next() else {
            println!("Line {count} does not have a name; ignoring the line");
            continue;
        };

        let account = Account::new(short, name);
        account.save(pool).await;
    }
}

async fn import_entries(lines: &mut tokio::io::Lines<BufReader<File>>, pool: &SqlitePool) {
    let mut count = 1;
    while let Ok(Some(line)) = lines.next_line().await {
        count += 1;
        if line.trim().is_empty() {
            continue;
        }

        let mut frags = line.split(",");
        let Some(account) = frags.next() else {
            println!("Line {count} does not have an account information; ignoring the line");
            continue;
        };

        let Some(date) = frags.next() else {
            println!("Line {count} does not have a date; ignoring the line");
            continue;
        };

        let Ok(date) = NaiveDate::from_str(date) else {
            println!("Line {count} does not have a valid date; ignoring the line");
            continue;
        };

        let Some(category) = frags.next() else {
            println!("Line {count} does not have a category; ignoring the line");
            continue;
        };

        let credit = frags.next().unwrap_or("0");
        let debit = frags.next().unwrap_or("0");
        let description = frags.next().map(|x| x.to_string());

        let Ok(credit) = Cents::from_str(credit) else {
            println!("Line {count} has an invalid value for credit ({credit}); ignoring the line");
            continue;
        };

        let Ok(debit) = Cents::from_str(debit) else {
            println!("Line {count} has an invalid value for debit ({debit}); ignoring the line");
            continue;
        };

        if (debit + credit).is_empty() {
            println!("Line {count} does not any credit or debit value; ignoring the line");
            continue;
        }

        let Some(account) = Account::get(account, pool).await else {
            println!("Line {count} does not have a valid account id; ignoring the line");
            continue;
        };
        let category = Category::assert(category, pool).await;

        let movement = Movement::new(date, account, category, credit, debit, description);
        movement.save(pool).await;
    }
}
