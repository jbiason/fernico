mod args;
mod commands;
mod tui;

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

    let tui = matches!(args.command, None | Some(args::Commands::Tui));
    init_logging(args.verbose, tui);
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

/// Logs go to stderr, or to `$XDG_STATE_HOME/fernico/fernico.log` while the TUI runs, so they
/// never draw over the screen.
fn init_logging(verbose: u8, tui: bool) {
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
    let layer = tracing_subscriber::fmt::layer();
    if !tui {
        tracing_subscriber::registry()
            .with(layer.with_writer(std::io::stderr))
            .with(env_filter)
            .init();
        return;
    }
    if verbose == 0 && std::env::var_os("RUST_LOG").is_none() {
        return;
    }
    let Some(file) = log_file() else { return };
    tracing_subscriber::registry()
        .with(
            layer
                .with_ansi(false)
                .with_writer(std::sync::Mutex::new(file)),
        )
        .with(env_filter)
        .init();
}

fn log_file() -> Option<std::fs::File> {
    let state = std::env::var_os("XDG_STATE_HOME")
        .filter(|dir| !dir.is_empty())
        .map(std::path::PathBuf::from)
        .or_else(|| {
            std::env::var_os("HOME").map(|home| std::path::Path::new(&home).join(".local/state"))
        })?;
    let dir = state.join("fernico");
    std::fs::create_dir_all(&dir).ok()?;
    std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(dir.join("fernico.log"))
        .ok()
}
