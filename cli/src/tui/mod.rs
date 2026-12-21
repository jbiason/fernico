//! The terminal interface (PRD §8). Read-only for now: changes come in milestone M5.

mod app;
mod theme;
mod view;

use std::io::{self, IsTerminal};

use chrono::Local;
use fernico_core::DataDir;
use ratatui::{
    crossterm::event::{self, Event, KeyEventKind},
    DefaultTerminal,
};

use crate::commands::Failure;
use app::{load, Action, App};
use theme::Theme;

/// Runs the TUI until the user quits. The terminal is restored on exit, on errors and on panics.
pub fn run(data: &DataDir) -> Result<(), Failure> {
    if !io::stdin().is_terminal() || !io::stdout().is_terminal() {
        return Err(Failure::Usage(
            "the TUI needs a terminal; see `fernico --help` for the commands".into(),
        ));
    }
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
        }
    }
}
