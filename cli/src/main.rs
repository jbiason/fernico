mod args;

use std::process::ExitCode;

use clap::Parser;
use tracing::level_filters::LevelFilter;
use tracing_subscriber::prelude::*;
use tracing_subscriber::EnvFilter;

fn main() -> ExitCode {
    let env_filter = EnvFilter::builder()
        .with_default_directive(LevelFilter::OFF.into())
        .with_env_var("RUST_LOG")
        .from_env()
        .unwrap();
    tracing_subscriber::registry()
        .with(tracing_subscriber::fmt::layer().with_writer(std::io::stderr))
        .with(env_filter)
        .init();

    let args = args::Arg::parse();
    tracing::debug!(data_dir = ?args.data_dir);

    let command = match args.command {
        args::Commands::Account(_) => "account",
        args::Commands::Import(_) => "import",
        args::Commands::Credit(_) => "credit",
        args::Commands::Debit(_) => "debit",
        args::Commands::Transfer(_) => "transfer",
    };

    eprintln!("fernico: the `{command}` command is not implemented yet.");
    ExitCode::FAILURE
}
