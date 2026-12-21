mod args;
mod commands;

use std::process::ExitCode;

use clap::Parser;
use fernico_core::DataDir;
use tracing::level_filters::LevelFilter;
use tracing_subscriber::prelude::*;
use tracing_subscriber::EnvFilter;

fn main() -> ExitCode {
    let args = match args::Arg::try_parse() {
        Ok(args) => args,
        Err(error) => {
            let _ = error.print();
            // Help and version go to stdout and are not errors; usage errors exit with 1.
            return if error.use_stderr() {
                ExitCode::from(commands::Failure::USAGE)
            } else {
                ExitCode::SUCCESS
            };
        }
    };

    init_logging(args.verbose);
    let data = DataDir::new(&args.data_dir);
    tracing::debug!(data_dir = ?data.path());

    match commands::run(&data, args.command) {
        Ok(()) => ExitCode::SUCCESS,
        Err(failure) => {
            eprintln!("fernico: {failure}");
            failure.exit_code()
        }
    }
}

fn init_logging(verbose: u8) {
    let level = match verbose {
        0 => LevelFilter::OFF,
        1 => LevelFilter::INFO,
        2 => LevelFilter::DEBUG,
        _ => LevelFilter::TRACE,
    };
    let env_filter = EnvFilter::builder()
        .with_default_directive(level.into())
        .with_env_var("RUST_LOG")
        .from_env_lossy();
    tracing_subscriber::registry()
        .with(tracing_subscriber::fmt::layer().with_writer(std::io::stderr))
        .with(env_filter)
        .init();
}
