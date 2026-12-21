//! The TUI's state and what each key does (PRD §8.1, §8.4). Nothing here touches the terminal,
//! so it can be tested directly.

use chrono::NaiveDate;
use fernico_core::{verify, DataDir, Entry, EntryId, Ledger, Scope, StoreError, YearMonth};
use ratatui::{
    crossterm::event::{KeyCode, KeyEvent, KeyModifiers},
    widgets::TableState,
};

use super::theme::Theme;

/// The data as loaded from disk.
pub struct Loaded {
    pub ledger: Ledger,
    /// How many problems `verify` found in the files. The ledger is still shown (its balances are
    /// computed from the month files), with a banner suggesting `fernico rebuild`.
    pub stale: usize,
}

/// Loads the data for the TUI. Errors are shown on screen, not returned to the shell.
pub fn load(data: &DataDir) -> Result<Loaded, String> {
    let files = data.read_files().map_err(|e| e.to_string())?;
    let ledger =
        Ledger::from_files(&files).map_err(|problems| StoreError::Invalid(problems).to_string())?;
    let stale = verify(&files).len();
    Ok(Loaded { ledger, stale })
}

/// What the event loop should do after a key.
#[derive(Debug, PartialEq, Eq)]
pub enum Action {
    Continue,
    Reload,
    Quit,
}

pub enum Screen {
    /// The data could not be read.
    Failed(String),
    Ledger(View),
}

/// What the main screen shows.
pub struct View {
    pub ledger: Ledger,
    pub stale: usize,
    pub scope: Scope,
    pub month: YearMonth,
}

impl View {
    /// The entries of the month in the current scope, with where they are in the month file.
    pub fn rows(&self) -> Vec<(EntryId, &Entry)> {
        self.ledger
            .entries(self.month)
            .iter()
            .enumerate()
            .filter(|(_, entry)| self.scope.includes(entry))
            .map(|(index, entry)| {
                let id = EntryId {
                    month: self.month,
                    index,
                };
                (id, entry)
            })
            .collect()
    }

    /// Scopes in picker order: General, then the accounts.
    pub fn scopes(&self) -> Vec<Scope> {
        std::iter::once(Scope::General)
            .chain(
                self.ledger
                    .accounts()
                    .iter()
                    .map(|account| Scope::Account(account.shortcut().clone())),
            )
            .collect()
    }

    fn can_go_back(&self) -> bool {
        self.ledger
            .range()
            .is_some_and(|(first, _)| self.month > first)
    }

    fn can_go_forward(&self) -> bool {
        self.ledger
            .range()
            .is_some_and(|(_, last)| self.month < last)
    }

    pub fn previous_month(&self) -> Option<YearMonth> {
        self.can_go_back().then(|| self.month.prev())
    }

    pub fn next_month(&self) -> Option<YearMonth> {
        self.can_go_forward().then(|| self.month.next())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Popup {
    /// The scope picker, with the highlighted item.
    Scope(usize),
    Help,
}

pub struct App {
    pub theme: Theme,
    pub screen: Screen,
    pub popup: Option<Popup>,
    /// Selection and scroll offset of the entries table.
    pub table: TableState,
    /// How many entries fit on screen, as last drawn (for PgUp/PgDn).
    pub page: usize,
    /// A one-off message, cleared by the next key.
    pub notice: Option<String>,
    today: NaiveDate,
}

impl App {
    pub fn new(loaded: Result<Loaded, String>, today: NaiveDate, theme: Theme) -> Self {
        let mut app = Self {
            theme,
            screen: Screen::Failed(String::new()),
            popup: None,
            table: TableState::default(),
            page: 1,
            notice: None,
            today,
        };
        app.reload(loaded);
        app
    }

    /// Replaces the data, keeping the scope, month and selection when they still make sense.
    pub fn reload(&mut self, loaded: Result<Loaded, String>) {
        let Loaded { ledger, stale } = match loaded {
            Ok(loaded) => loaded,
            Err(error) => {
                self.screen = Screen::Failed(error);
                self.popup = None;
                return;
            }
        };

        let (scope, month) = match &self.screen {
            Screen::Ledger(view) => (view.scope.clone(), Some(view.month)),
            Screen::Failed(_) => (Scope::General, None),
        };
        let scope = match scope {
            Scope::Account(shortcut) if ledger.account(&shortcut).is_none() => Scope::General,
            scope => scope,
        };
        let in_range = |month: YearMonth| {
            ledger
                .range()
                .is_some_and(|(first, last)| month >= first && month <= last)
        };
        let month = month
            .filter(|month| in_range(*month))
            .unwrap_or_else(|| self.start_month(&ledger));

        let selected = self.table.selected();
        self.screen = Screen::Ledger(View {
            ledger,
            stale,
            scope,
            month,
        });
        self.select(selected.or(Some(0)));
    }

    /// The current month if it has a file, otherwise the latest month (PRD §8.1).
    fn start_month(&self, ledger: &Ledger) -> YearMonth {
        let today = YearMonth::of(self.today);
        match ledger.range() {
            Some((first, last)) if today >= first && today <= last => today,
            Some((_, last)) => last,
            None => today,
        }
    }

    pub fn view(&self) -> Option<&View> {
        match &self.screen {
            Screen::Ledger(view) => Some(view),
            Screen::Failed(_) => None,
        }
    }

    fn row_count(&self) -> usize {
        self.view().map_or(0, |view| view.rows().len())
    }

    /// Selects a row, clamped to the rows there are.
    fn select(&mut self, index: Option<usize>) {
        let count = self.row_count();
        let index = if count == 0 {
            None
        } else {
            index.map(|i| i.min(count - 1))
        };
        self.table.select(index);
        if index.is_none() {
            *self.table.offset_mut() = 0;
        }
    }

    fn move_selection(&mut self, delta: isize) {
        let current = self.table.selected().unwrap_or(0);
        self.select(Some(current.saturating_add_signed(delta)));
    }

    fn show_month(&mut self, month: Option<YearMonth>) {
        let Some(month) = month else { return };
        if let Screen::Ledger(view) = &mut self.screen {
            view.month = month;
        }
        *self.table.offset_mut() = 0;
        self.select(Some(0));
    }

    pub fn handle(&mut self, key: KeyEvent) -> Action {
        self.notice = None;
        if key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char('c') {
            return Action::Quit;
        }

        match self.popup.clone() {
            Some(Popup::Help) => {
                self.popup = None;
                return Action::Continue;
            }
            Some(Popup::Scope(highlighted)) => {
                self.scope_picker(key, highlighted);
                return Action::Continue;
            }
            None => {}
        }

        let Screen::Ledger(view) = &self.screen else {
            return match key.code {
                KeyCode::Char('r') => Action::Reload,
                KeyCode::Char('q') | KeyCode::Esc => Action::Quit,
                _ => Action::Continue,
            };
        };

        let page = self.page.max(1) as isize;
        match key.code {
            KeyCode::Char('q') | KeyCode::Esc => return Action::Quit,
            KeyCode::Char('r') => return Action::Reload,
            KeyCode::Left => {
                let month = view.previous_month();
                self.show_month(month);
            }
            KeyCode::Right => {
                let month = view.next_month();
                self.show_month(month);
            }
            KeyCode::Up => self.move_selection(-1),
            KeyCode::Down => self.move_selection(1),
            KeyCode::PageUp => self.move_selection(-page),
            KeyCode::PageDown => self.move_selection(page),
            KeyCode::Home => self.select(Some(0)),
            KeyCode::End => self.select(Some(usize::MAX)),
            KeyCode::Char('c') => {
                let current = view
                    .scopes()
                    .iter()
                    .position(|scope| *scope == view.scope)
                    .unwrap_or(0);
                self.popup = Some(Popup::Scope(current));
            }
            KeyCode::Char('?') => self.popup = Some(Popup::Help),
            KeyCode::Char('n' | 'e' | 'd' | 't' | 'a') | KeyCode::Enter => {
                self.notice = Some(
                    "Changing data from the TUI is not available yet; use the fernico commands."
                        .into(),
                );
            }
            _ => {}
        }
        Action::Continue
    }

    fn scope_picker(&mut self, key: KeyEvent, highlighted: usize) {
        let Screen::Ledger(view) = &mut self.screen else {
            self.popup = None;
            return;
        };
        let scopes = view.scopes();
        match key.code {
            KeyCode::Up => self.popup = Some(Popup::Scope(highlighted.saturating_sub(1))),
            KeyCode::Down => {
                self.popup = Some(Popup::Scope((highlighted + 1).min(scopes.len() - 1)))
            }
            KeyCode::Enter => {
                view.scope = scopes[highlighted].clone();
                self.popup = None;
                *self.table.offset_mut() = 0;
                self.select(Some(0));
            }
            KeyCode::Esc | KeyCode::Char('c' | 'q') => self.popup = None,
            _ => {}
        }
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use fernico_core::{Account, Amount, Description, Kind, Shortcut, Tags};
    use ratatui::crossterm::event::KeyEventKind;

    pub fn sc(value: &str) -> Shortcut {
        Shortcut::new(value).unwrap()
    }

    pub fn date(value: &str) -> NaiveDate {
        value.parse().unwrap()
    }

    pub fn ym(value: &str) -> YearMonth {
        value.parse().unwrap()
    }

    pub fn entry(on: &str, account: &str, description: &str, kind: Kind, value: &str) -> Entry {
        Entry {
            date: date(on),
            account: sc(account),
            description: Description::new(description).unwrap(),
            tags: Tags::empty(),
            kind,
            amount: value.parse::<Amount>().unwrap(),
        }
    }

    /// The PRD's worked example (§6.8): bank and wallet, April and May 2026.
    pub fn example() -> Ledger {
        let mut ledger = Ledger::new();
        ledger
            .add_account(Account::new(sc("bank"), "Main bank account").unwrap())
            .unwrap();
        ledger
            .add_account(Account::new(sc("wallet"), "Cash").unwrap())
            .unwrap();
        ledger
            .add_entry(entry(
                "2026-04-01",
                "bank",
                "Opening balance",
                Kind::Income,
                "1500.00",
            ))
            .unwrap();
        ledger
            .add_entry(entry(
                "2026-05-01",
                "bank",
                "Salary",
                Kind::Income,
                "3000.00",
            ))
            .unwrap();
        ledger
            .transfer(
                date("2026-05-03"),
                &sc("bank"),
                &sc("wallet"),
                "100.00".parse().unwrap(),
            )
            .unwrap();
        ledger
            .add_entry(entry(
                "2026-05-03",
                "wallet",
                "Lunch",
                Kind::Expense,
                "25.50",
            ))
            .unwrap();
        ledger
    }

    pub fn app_with(ledger: Ledger, today: &str) -> App {
        App::new(
            Ok(Loaded { ledger, stale: 0 }),
            date(today),
            Theme::new(true),
        )
    }

    pub fn key(code: KeyCode) -> KeyEvent {
        KeyEvent {
            code,
            modifiers: KeyModifiers::NONE,
            kind: KeyEventKind::Press,
            state: ratatui::crossterm::event::KeyEventState::NONE,
        }
    }

    fn month(app: &App) -> YearMonth {
        app.view().unwrap().month
    }

    #[test]
    fn starts_on_the_current_month_when_it_has_a_file() {
        let app = app_with(example(), "2026-04-20");
        assert_eq!(month(&app), ym("2026-04"));
        assert_eq!(app.view().unwrap().scope, Scope::General);
        assert_eq!(app.table.selected(), Some(0));
    }

    #[test]
    fn otherwise_starts_on_the_latest_month() {
        assert_eq!(month(&app_with(example(), "2027-01-01")), ym("2026-05"));
        assert_eq!(month(&app_with(example(), "2020-01-01")), ym("2026-05"));
    }

    #[test]
    fn an_empty_ledger_shows_the_current_month_with_nothing_selected() {
        let app = app_with(Ledger::new(), "2026-12-21");
        assert_eq!(month(&app), ym("2026-12"));
        assert_eq!(app.table.selected(), None);
    }

    #[test]
    fn month_navigation_stays_within_the_files() {
        let mut app = app_with(example(), "2026-05-10");
        app.handle(key(KeyCode::Right));
        assert_eq!(month(&app), ym("2026-05"));
        app.handle(key(KeyCode::Left));
        assert_eq!(month(&app), ym("2026-04"));
        app.handle(key(KeyCode::Left));
        assert_eq!(month(&app), ym("2026-04"));
        app.handle(key(KeyCode::Right));
        assert_eq!(month(&app), ym("2026-05"));
    }

    #[test]
    fn selection_is_clamped() {
        let mut app = app_with(example(), "2026-05-10");
        app.handle(key(KeyCode::Up));
        assert_eq!(app.table.selected(), Some(0));
        app.handle(key(KeyCode::End));
        assert_eq!(app.table.selected(), Some(3));
        app.handle(key(KeyCode::Down));
        assert_eq!(app.table.selected(), Some(3));
        app.page = 2;
        app.handle(key(KeyCode::PageUp));
        assert_eq!(app.table.selected(), Some(1));
        app.handle(key(KeyCode::Home));
        assert_eq!(app.table.selected(), Some(0));
        // Moving to a month with fewer rows starts at the top.
        app.handle(key(KeyCode::End));
        app.handle(key(KeyCode::Left));
        assert_eq!(app.table.selected(), Some(0));
    }

    #[test]
    fn the_scope_picker_changes_the_scope() {
        let mut app = app_with(example(), "2026-05-10");
        app.handle(key(KeyCode::Char('c')));
        assert_eq!(app.popup, Some(Popup::Scope(0)));
        app.handle(key(KeyCode::Down));
        app.handle(key(KeyCode::Down));
        app.handle(key(KeyCode::Down));
        assert_eq!(app.popup, Some(Popup::Scope(2)));
        app.handle(key(KeyCode::Enter));
        assert_eq!(app.popup, None);
        let view = app.view().unwrap();
        assert_eq!(view.scope, Scope::Account(sc("wallet")));
        assert_eq!(view.rows().len(), 2);
        // The month stays; the wallet has no file in April, which shows as empty.
        app.handle(key(KeyCode::Left));
        assert_eq!(month(&app), ym("2026-04"));
        assert!(app.view().unwrap().rows().is_empty());
        assert_eq!(app.table.selected(), None);

        // Esc closes the picker without changing anything.
        app.handle(key(KeyCode::Char('c')));
        assert_eq!(app.popup, Some(Popup::Scope(2)));
        app.handle(key(KeyCode::Up));
        app.handle(key(KeyCode::Esc));
        assert_eq!(app.view().unwrap().scope, Scope::Account(sc("wallet")));
    }

    #[test]
    fn keys_for_later_milestones_show_a_notice() {
        let mut app = app_with(example(), "2026-05-10");
        assert_eq!(app.handle(key(KeyCode::Char('n'))), Action::Continue);
        assert!(app.notice.is_some());
        app.handle(key(KeyCode::Down));
        assert!(app.notice.is_none());
    }

    #[test]
    fn quitting_and_reloading() {
        let mut app = app_with(example(), "2026-05-10");
        assert_eq!(app.handle(key(KeyCode::Char('r'))), Action::Reload);
        assert_eq!(app.handle(key(KeyCode::Char('q'))), Action::Quit);
        assert_eq!(app.handle(key(KeyCode::Esc)), Action::Quit);
        let ctrl_c = KeyEvent {
            modifiers: KeyModifiers::CONTROL,
            ..key(KeyCode::Char('c'))
        };
        app.handle(key(KeyCode::Char('?')));
        assert_eq!(app.handle(ctrl_c), Action::Quit);
    }

    #[test]
    fn reloading_keeps_the_view_when_possible() {
        let mut app = app_with(example(), "2026-05-10");
        app.handle(key(KeyCode::Char('c')));
        app.handle(key(KeyCode::Down));
        app.handle(key(KeyCode::Enter));
        app.handle(key(KeyCode::Down));

        let mut ledger = example();
        app.reload(Ok(Loaded {
            ledger: ledger.clone(),
            stale: 0,
        }));
        assert_eq!(app.view().unwrap().scope, Scope::Account(sc("bank")));
        assert_eq!(month(&app), ym("2026-05"));
        assert_eq!(app.table.selected(), Some(1));

        // The account is gone: back to General.
        ledger.remove_account(&sc("bank")).unwrap();
        app.reload(Ok(Loaded { ledger, stale: 0 }));
        assert_eq!(app.view().unwrap().scope, Scope::General);

        // A failed reload shows the error; r tries again.
        app.reload(Err("broken".into()));
        assert!(matches!(app.screen, Screen::Failed(_)));
        assert_eq!(app.handle(key(KeyCode::Char('r'))), Action::Reload);
        assert_eq!(app.handle(key(KeyCode::Left)), Action::Continue);
        assert_eq!(app.handle(key(KeyCode::Char('q'))), Action::Quit);
    }
}
