//! The terminal interface (PRD §8).

mod app;
mod forms;
mod theme;
mod view;

use std::io::{self, IsTerminal};
use std::time::Duration;

use chrono::Local;
use fernico_core::DataDir;
use ratatui::{
    crossterm::event::{self, Event, KeyEventKind},
    DefaultTerminal,
};

use crate::commands::Failure;
use app::{load, perform, Action, App};
use theme::Theme;

/// Runs the TUI until the user quits. The terminal is restored on exit, on errors and on panics.
pub fn run(data: &DataDir) -> Result<(), Failure> {
    if !io::stdin().is_terminal() || !io::stdout().is_terminal() {
        return Err(Failure::Usage(
            "the TUI needs a terminal; see `fernico --help` for the commands".into(),
        ));
    }
    // Waiting the CLI's 5 seconds for the lock would freeze the screen; the form stays open, so
    // trying again is one key away.
    let data = &data.clone().with_lock_timeout(Duration::from_secs(1));
    let mut app = App::new(load(data), Local::now().date_naive(), Theme::from_env());
    let mut terminal =
        ratatui::try_init().map_err(|e| Failure::Io(format!("cannot start the TUI: {e}")))?;
    let result = event_loop(&mut terminal, &mut app, data);
    ratatui::restore();
    result.map_err(|e| Failure::Io(format!("terminal error: {e}")))
}

fn event_loop(terminal: &mut DefaultTerminal, app: &mut App, data: &DataDir) -> io::Result<()> {
    loop {
        terminal.draw(|frame| view::draw(frame, app))?;
        let Event::Key(key) = event::read()? else {
            continue;
        };
        if key.kind != KeyEventKind::Press {
            continue;
        }
        match app.handle(key) {
            Action::Continue => {}
            Action::Reload => {
                tracing::info!("reloading");
                app.reload(load(data));
            }
            Action::Quit => return Ok(()),
            Action::Write(change) => {
                tracing::info!(?change, "writing");
                let result = perform(data, &change);
                if let Err(error) = &result {
                    tracing::warn!(%error, "nothing was written");
                }
                app.after_write(result, load(data));
            }
        }
    }
}
