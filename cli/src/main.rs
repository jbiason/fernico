mod args;

use core::Connection;
use std::path::Path;

use clap::Parser;
use tracing::level_filters::LevelFilter;
use tracing_subscriber::prelude::*;
use tracing_subscriber::EnvFilter;

#[tokio::main(flavor = "current_thread")]
async fn main() {
    let env_filter = EnvFilter::builder()
        .with_default_directive(LevelFilter::OFF.into())
        .with_env_var("RUST_LOG")
        .from_env()
        .unwrap();
    tracing_subscriber::registry()
        .with(tracing_subscriber::fmt::layer())
        .with(env_filter)
        .init();

    let args = args::Arg::parse();
    let connection = core::Connection::new(&args.base).await;

    match args.command {
        args::Commands::Account(account_args) => todo!(),
        args::Commands::Import(import_args) => import(&import_args.filename, &connection).await,
        args::Commands::Export(export_args) => todo!(),
        args::Commands::Credit(credit_args) => todo!(),
        args::Commands::Debit(debit_args) => todo!(),
        args::Commands::Transfer(transfer_args) => todo!(),
    }
}

async fn import(filename: &Path, connection: &Connection) {
    match core::import(filename, connection).await {
        Ok(_) => println!("Import complete."),
        Err(errors) => match errors {
            core::ImportError::UnknownFormat => {
                println!("File {filename:?} has an unknown format.");
                println!("The file must be a CSV, the first line must contain one of the following headers:");
                println!("To import accounts: short,name");
                println!("To import movements: short,date,category,credit,debit,note");
            }
            core::ImportError::ImportErrors(errors) => {
                for error in errors {
                    println!("{}", error);
                }
            }
            e => println!("{}", e),
        },
    }
}
