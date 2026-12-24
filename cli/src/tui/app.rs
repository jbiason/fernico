//! The TUI's state and what each key does (PRD §8.1, §8.4). Nothing here touches the terminal,
//! so it can be tested directly.

use std::collections::BTreeSet;

use chrono::NaiveDate;
use fernico_core::{
    verify, DataDir, Entry, EntryId, Kind, Ledger, LedgerError, Report, ReportRow, RowKind, Scope,
    Shortcut, StoreError, YearMonth,
};
use ratatui::{
    crossterm::event::{KeyCode, KeyEvent, KeyModifiers},
    widgets::TableState,
};

use super::forms::{Answer, Change, Confirm, Form, Outcome, Purpose};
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

/// Applies a change to the data directory, under its lock. Returns the entries it added or
/// moved, so the view can select them.
pub fn perform(data: &DataDir, change: &Change) -> Result<Vec<EntryId>, StoreError> {
    let (ids, _) = data.update(|ledger| {
        Ok(match change.clone() {
            Change::Add(entry) => vec![ledger.add_entry(entry)?],
            Change::Edit { id, expected, new } => vec![ledger.edit_entry(id, &expected, new)?],
            Change::Delete { id, expected } => {
                ledger.delete_entry(id, &expected)?;
                Vec::new()
            }
            Change::Transfer {
                date,
                from,
                to,
                amount,
            } => {
                let (out, inc) = ledger.transfer(date, &from, &to, amount)?;
                vec![out, inc]
            }
            Change::AddAccount(account) => {
                ledger.add_account(account)?;
                Vec::new()
            }
            Change::EditAccount {
                shortcut,
                description,
            } => {
                ledger.edit_account(&shortcut, &description)?;
                Vec::new()
            }
            Change::RemoveAccount(shortcut) => {
                ledger.remove_account(&shortcut)?;
                Vec::new()
            }
        })
    })?;
    Ok(ids)
}

/// What the event loop should do after a key.
// One is made per key press, so the size of the largest variant does not matter.
#[allow(clippy::large_enum_variant)]
#[derive(Debug, PartialEq, Eq)]
pub enum Action {
    Continue,
    Reload,
    Quit,
    /// Apply this change, then call [`App::after_write`].
    Write(Change),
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
        self.rows_of(self.month)
    }

    fn rows_of(&self, month: YearMonth) -> Vec<(EntryId, &Entry)> {
        self.ledger
            .entries(month)
            .iter()
            .enumerate()
            .filter(|(_, entry)| self.scope.includes(entry))
            .map(|(index, entry)| (EntryId { month, index }, entry))
            .collect()
    }

    /// The account a new entry or transfer starts with: the one being shown, if any.
    fn shown_account(&self) -> Option<&Shortcut> {
        match &self.scope {
            Scope::Account(shortcut) => Some(shortcut),
            Scope::General => None,
        }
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

// There is at most one pop-up at a time, so the size of the largest variant does not matter.
#[allow(clippy::large_enum_variant)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Popup {
    /// The scope picker, with the highlighted item.
    Scope(usize),
    Help,
    Form(Form),
    Confirm(Confirm),
}

/// The category report, for the month and scope of the main screen.
#[derive(Default)]
pub struct ReportScreen {
    pub table: TableState,
    /// Keys of the categories whose subcategories are hidden.
    collapsed: BTreeSet<String>,
}

impl ReportScreen {
    pub fn is_collapsed(&self, key: &str) -> bool {
        self.collapsed.contains(key)
    }

    /// The report and the lines of it that are shown.
    pub fn contents(&self, view: &View) -> (Report, Vec<ReportRow>) {
        let report = view.ledger.report(&view.scope, view.month, view.month);
        let rows = report.rows(|key| self.is_collapsed(key));
        (report, rows)
    }
}

/// The row of an account in the Accounts screen.
fn account_row(ledger: &Ledger, shortcut: &Shortcut) -> Option<usize> {
    ledger
        .accounts()
        .iter()
        .position(|account| account.shortcut() == shortcut)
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
    /// The Accounts screen, with its selected row, when it is open.
    pub accounts: Option<usize>,
    /// The category report, when it is open.
    pub report: Option<ReportScreen>,
    /// The account of the last entry added, the default for the next one.
    last_account: Option<Shortcut>,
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
            accounts: None,
            report: None,
            last_account: None,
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
        // Accounts are sorted, so one added before the selected one moves it down.
        let account_row = self.accounts.map(|row| {
            self.view()
                .and_then(|view| view.ledger.accounts().get(row))
                .and_then(|account| account_row(&ledger, account.shortcut()))
                .unwrap_or_else(|| row.min(ledger.accounts().len().saturating_sub(1)))
        });
        self.screen = Screen::Ledger(View {
            ledger,
            stale,
            scope,
            month,
        });
        self.select(selected.or(Some(0)));
        self.accounts = account_row;
    }

    /// After a change was applied (or refused): reload, close the pop-up and select what changed,
    /// or explain why nothing was saved.
    pub fn after_write(
        &mut self,
        result: Result<Vec<EntryId>, StoreError>,
        loaded: Result<Loaded, String>,
    ) {
        let error = match result {
            Ok(ids) => {
                let mut added = None;
                if let Some(Popup::Form(mut form)) = self.popup.take() {
                    if matches!(form.purpose, Purpose::NewEntry | Purpose::Transfer) {
                        self.last_account = form.chosen_account().cloned();
                    }
                    if let Some(Change::AddAccount(account)) = form.change() {
                        added = Some(account.shortcut().clone());
                    }
                }
                self.reload(loaded);
                self.focus_entry(&ids);
                if let Some(shortcut) = added {
                    self.accounts = self
                        .view()
                        .and_then(|view| account_row(&view.ledger, &shortcut))
                        .or(self.accounts);
                }
                return;
            }
            Err(error) => error,
        };

        match error {
            StoreError::Locked(_) => {
                self.notice =
                    Some("Another fernico is writing to the data files; try again.".into());
            }
            // The forms check everything else before writing; what is left is about the first
            // field (a shortcut that exists, a date out of range).
            StoreError::Ledger(LedgerError::AccountExists(_) | LedgerError::Invalid(_))
            | StoreError::Ledger(LedgerError::SameAccount) => self.form_error(0, &error),
            StoreError::Ledger(
                LedgerError::EntryChanged
                | LedgerError::EntryNotFound
                | LedgerError::UnknownAccount(_),
            ) => {
                self.popup = None;
                self.reload(loaded);
                self.notice =
                    Some("The data changed on disk and was reloaded; nothing was saved.".into());
            }
            StoreError::Invalid(_) | StoreError::Io { .. } => {
                let message = error.to_string();
                self.popup = None;
                self.reload(loaded);
                self.notice = Some(message.lines().next().unwrap_or_default().to_string());
            }
        }
    }

    fn form_error(&mut self, field: usize, error: &StoreError) {
        match &mut self.popup {
            Some(Popup::Form(form)) => form.fail(field, error.to_string()),
            _ => self.notice = Some(error.to_string()),
        }
    }

    /// Moves to the month of a saved entry and selects it (PRD §8.5). Of a transfer's two
    /// entries, the one in the current scope wins.
    fn focus_entry(&mut self, ids: &[EntryId]) {
        let Screen::Ledger(view) = &mut self.screen else {
            return;
        };
        let visible = |id: &EntryId| view.rows_of(id.month).iter().any(|(row, _)| row == id);
        let Some(target) = ids.iter().find(|id| visible(id)).or(ids.first()).copied() else {
            return;
        };
        view.month = target.month;
        let row = view.rows().iter().position(|(row, _)| *row == target);
        self.select(row.or(Some(0)));
    }

    /// The date a new entry starts with: today in the current month, otherwise the first day of
    /// the month being shown.
    fn default_date(&self, month: YearMonth) -> NaiveDate {
        if month == YearMonth::of(self.today) {
            self.today
        } else {
            month.first_day()
        }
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

        match self.popup.take() {
            Some(Popup::Help) => return Action::Continue,
            Some(Popup::Scope(highlighted)) => {
                self.popup = Some(Popup::Scope(highlighted));
                self.scope_picker(key, highlighted);
                return Action::Continue;
            }
            Some(Popup::Form(form)) => return self.form_key(form, key),
            Some(Popup::Confirm(confirm)) => return self.confirm_key(confirm, key),
            None => {}
        }

        if !matches!(self.screen, Screen::Ledger(_)) {
            return match key.code {
                KeyCode::Char('r') => Action::Reload,
                KeyCode::Char('q') | KeyCode::Esc => Action::Quit,
                _ => Action::Continue,
            };
        }
        if let Some(row) = self.accounts {
            return self.accounts_key(key, row);
        }
        if let Some(report) = self.report.take() {
            return self.report_key(key, report);
        }

        let Screen::Ledger(view) = &self.screen else {
            unreachable!("checked above")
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
            KeyCode::Char('c') => self.open_scope_picker(),
            KeyCode::Char('?') => self.popup = Some(Popup::Help),
            KeyCode::Char('n') => {
                let accounts = view.ledger.accounts();
                if accounts.is_empty() {
                    self.notice = Some("There are no accounts yet: press a to add one.".into());
                } else {
                    let account = view.shown_account().or(self.last_account.as_ref());
                    let form = Form::new_entry(
                        self.default_date(view.month),
                        accounts,
                        &view.ledger.categories(),
                        account,
                    );
                    self.popup = Some(Popup::Form(form));
                }
            }
            KeyCode::Char('t') => {
                let accounts = view.ledger.accounts();
                if accounts.len() < 2 {
                    self.notice = Some("A transfer needs two accounts: press a to add one.".into());
                } else {
                    let from = view.shown_account().or(self.last_account.as_ref());
                    let form = Form::transfer(self.default_date(view.month), accounts, from);
                    self.popup = Some(Popup::Form(form));
                }
            }
            KeyCode::Char('e') | KeyCode::Enter => {
                if let Some((id, entry)) = self.selected_entry() {
                    let form = Form::edit_entry(
                        id,
                        entry,
                        view.ledger.accounts(),
                        &view.ledger.categories(),
                    );
                    self.popup = Some(Popup::Form(form));
                }
            }
            KeyCode::Char('d') => {
                if let Some((id, entry)) = self.selected_entry() {
                    let confirm = delete_confirm(id, entry.clone());
                    self.popup = Some(Popup::Confirm(confirm));
                }
            }
            KeyCode::Char('a') => self.accounts = Some(0),
            KeyCode::Char('g') => {
                let mut report = ReportScreen::default();
                report.table.select(Some(0));
                self.report = Some(report);
            }
            _ => {}
        }
        Action::Continue
    }

    fn selected_entry(&self) -> Option<(EntryId, &Entry)> {
        let rows = self.view()?.rows();
        rows.get(self.table.selected()?).copied()
    }

    fn form_key(&mut self, mut form: Form, key: KeyEvent) -> Action {
        match form.handle(key) {
            Outcome::Stay => {}
            Outcome::Cancel => return Action::Continue,
            Outcome::Submit => {
                let change = form.change();
                self.popup = Some(Popup::Form(form));
                return change.map_or(Action::Continue, Action::Write);
            }
            Outcome::Delete => {
                if let Purpose::EditEntry { id, original } = &form.purpose {
                    let mut confirm = delete_confirm(*id, original.clone());
                    confirm.back = Some(form);
                    self.popup = Some(Popup::Confirm(confirm));
                    return Action::Continue;
                }
            }
        }
        self.popup = Some(Popup::Form(form));
        Action::Continue
    }

    fn confirm_key(&mut self, mut confirm: Confirm, key: KeyEvent) -> Action {
        match confirm.handle(key) {
            Answer::Waiting => {
                self.popup = Some(Popup::Confirm(confirm));
                Action::Continue
            }
            Answer::No => {
                self.popup = confirm.back.map(Popup::Form);
                Action::Continue
            }
            Answer::Yes => {
                let change = confirm.change.clone();
                self.popup = Some(Popup::Confirm(confirm));
                Action::Write(change)
            }
        }
    }

    /// The Accounts screen (PRD §8.7).
    fn accounts_key(&mut self, key: KeyEvent, row: usize) -> Action {
        let Some(view) = self.view() else {
            return Action::Continue;
        };
        let accounts = view.ledger.accounts();
        let last = accounts.len().saturating_sub(1);
        let selected = accounts.get(row);
        match key.code {
            KeyCode::Esc => self.accounts = None,
            KeyCode::Char('q') => return Action::Quit,
            KeyCode::Char('r') => return Action::Reload,
            KeyCode::Char('?') => self.popup = Some(Popup::Help),
            KeyCode::Up => self.accounts = Some(row.saturating_sub(1)),
            KeyCode::Down => self.accounts = Some((row + 1).min(last)),
            KeyCode::Home => self.accounts = Some(0),
            KeyCode::End => self.accounts = Some(last),
            KeyCode::Char('n') => self.popup = Some(Popup::Form(Form::new_account())),
            KeyCode::Char('e') | KeyCode::Enter => {
                if let Some(account) = selected {
                    self.popup = Some(Popup::Form(Form::edit_account(account)));
                }
            }
            KeyCode::Char('d') => {
                if let Some(account) = selected {
                    let usage = view
                        .ledger
                        .account_usage(account.shortcut())
                        .expect("the account exists");
                    let name = format!("\"{}\" ({})", account.description(), account.shortcut());
                    let change = Change::RemoveAccount(account.shortcut().clone());
                    let confirm = if usage.entries == 0 {
                        Confirm::new("Remove account", format!("Remove {name}?"), change)
                    } else {
                        let mut confirm = Confirm::new(
                            "Remove account",
                            format!(
                                "Remove {name} and its {} in {}?",
                                plural(usage.entries, "entry", "entries"),
                                plural(usage.months, "month", "months"),
                            ),
                            change,
                        );
                        confirm.warning =
                            Some("All of them will be deleted. This cannot be undone.".into());
                        confirm.note = Some(
                            "Transfers to or from other accounts keep their other half.".into(),
                        );
                        confirm
                    };
                    self.popup = Some(Popup::Confirm(confirm));
                }
            }
            _ => {}
        }
        Action::Continue
    }

    fn open_scope_picker(&mut self) {
        let Some(view) = self.view() else { return };
        let current = view
            .scopes()
            .iter()
            .position(|scope| *scope == view.scope)
            .unwrap_or(0);
        self.popup = Some(Popup::Scope(current));
    }

    /// The category report. It was taken out of the app, and goes back unless it is closed.
    fn report_key(&mut self, key: KeyEvent, mut report: ReportScreen) -> Action {
        let Some(view) = self.view() else {
            return Action::Continue;
        };
        let (_, rows) = report.contents(view);
        let last = rows.len().saturating_sub(1);
        let row = report.table.selected().unwrap_or(0).min(last);
        let page = self.page.max(1);
        let mut action = Action::Continue;
        match key.code {
            KeyCode::Esc | KeyCode::Char('g') => return Action::Continue,
            KeyCode::Char('q') => return Action::Quit,
            KeyCode::Char('r') => action = Action::Reload,
            KeyCode::Char('?') => self.popup = Some(Popup::Help),
            KeyCode::Char('c') => self.open_scope_picker(),
            KeyCode::Left => {
                let month = view.previous_month();
                self.show_month(month);
            }
            KeyCode::Right => {
                let month = view.next_month();
                self.show_month(month);
            }
            KeyCode::Up => report.table.select(Some(row.saturating_sub(1))),
            KeyCode::Down => report.table.select(Some((row + 1).min(last))),
            KeyCode::PageUp => report.table.select(Some(row.saturating_sub(page))),
            KeyCode::PageDown => report.table.select(Some((row + page).min(last))),
            KeyCode::Home => report.table.select(Some(0)),
            KeyCode::End => report.table.select(Some(last)),
            KeyCode::Enter | KeyCode::Char(' ') => {
                if let Some(RowKind::Category {
                    key,
                    has_children: true,
                    ..
                }) = rows.get(row).map(|row| &row.kind)
                {
                    if !report.collapsed.remove(key) {
                        report.collapsed.insert(key.clone());
                    }
                }
            }
            _ => {}
        }
        self.report = Some(report);
        action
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
            KeyCode::Home => self.popup = Some(Popup::Scope(0)),
            KeyCode::End => self.popup = Some(Popup::Scope(scopes.len() - 1)),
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

fn delete_confirm(id: EntryId, entry: Entry) -> Confirm {
    let kind = match entry.kind {
        Kind::Income => "income",
        Kind::Expense => "expense",
    };
    let question = format!(
        "Delete \"{}\", {} {kind} on {}?",
        entry.description,
        entry.amount.cents().grouped(),
        entry.date
    );
    let mut confirm = Confirm::new(
        "Delete entry",
        question,
        Change::Delete {
            id,
            expected: entry,
        },
    );
    confirm.warning = Some("This cannot be undone.".into());
    confirm
}

fn plural(count: usize, one: &str, many: &str) -> String {
    format!("{count} {}", if count == 1 { one } else { many })
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::tui::forms::Input;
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
            category: None,
            extra: String::new(),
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

        // Home and End jump to the ends of the list.
        app.handle(key(KeyCode::Char('c')));
        app.handle(key(KeyCode::Home));
        assert_eq!(app.popup, Some(Popup::Scope(0)));
        app.handle(key(KeyCode::End));
        assert_eq!(app.popup, Some(Popup::Scope(2)));
        app.handle(key(KeyCode::Esc));

        // Esc closes the picker without changing anything.
        app.handle(key(KeyCode::Char('c')));
        assert_eq!(app.popup, Some(Popup::Scope(2)));
        app.handle(key(KeyCode::Up));
        app.handle(key(KeyCode::Esc));
        assert_eq!(app.view().unwrap().scope, Scope::Account(sc("wallet")));
    }

    #[test]
    fn notices_last_one_key() {
        let mut app = app_with(Ledger::new(), "2026-05-10");
        assert_eq!(app.handle(key(KeyCode::Char('n'))), Action::Continue);
        assert_eq!(
            app.notice.as_deref(),
            Some("There are no accounts yet: press a to add one.")
        );
        assert_eq!(app.popup, None);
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

    /// The app over a real data directory: writes go through [`perform`] and
    /// [`App::after_write`], as in the event loop.
    struct Session {
        _dir: tempfile::TempDir,
        data: DataDir,
        app: App,
    }

    impl Session {
        fn new(ledger: Ledger, today: &str) -> Self {
            let dir = tempfile::tempdir().unwrap();
            let data =
                DataDir::new(dir.path()).with_lock_timeout(std::time::Duration::from_millis(50));
            data.update(|current| {
                *current = ledger;
                Ok(())
            })
            .unwrap();
            let app = App::new(load(&data), date(today), Theme::new(true));
            Self {
                _dir: dir,
                data,
                app,
            }
        }

        fn press(&mut self, code: KeyCode) -> Action {
            let action = self.app.handle(key(code));
            if let Action::Write(change) = &action {
                let result = perform(&self.data, change);
                self.app.after_write(result, load(&self.data));
            }
            action
        }

        fn type_text(&mut self, text: &str) {
            for c in text.chars() {
                self.press(KeyCode::Char(c));
            }
        }

        fn tab(&mut self, times: usize) {
            for _ in 0..times {
                self.press(KeyCode::Tab);
            }
        }

        fn disk(&self) -> Ledger {
            self.data.load().unwrap()
        }

        fn file(&self, name: &str) -> String {
            std::fs::read_to_string(self.data.path().join(name)).unwrap()
        }

        fn selected(&self) -> Option<Entry> {
            self.app.selected_entry().map(|(_, entry)| entry.clone())
        }

        fn form(&self) -> &Form {
            match &self.app.popup {
                Some(Popup::Form(form)) => form,
                other => panic!("no form open: {other:?}"),
            }
        }

        fn confirm(&self) -> &Confirm {
            match &self.app.popup {
                Some(Popup::Confirm(confirm)) => confirm,
                other => panic!("no confirmation open: {other:?}"),
            }
        }
    }

    #[test]
    fn adding_an_entry_writes_it_and_selects_it() {
        let mut session = Session::new(example(), "2026-05-10");
        session.press(KeyCode::Char('n'));
        session.tab(1);
        session.press(KeyCode::Down);
        session.tab(1);
        session.type_text("Coffee");
        session.tab(1);
        session.type_text("Food/Out");
        session.tab(1);
        session.type_text("Food, out");
        session.tab(1);
        session.type_text("3,5");
        session.tab(2);
        assert!(matches!(
            session.press(KeyCode::Enter),
            Action::Write(Change::Add(_))
        ));

        assert_eq!(session.app.popup, None);
        assert!(session.file("2026-05.tsv").ends_with(
            "03\twallet\tLunch\t\t\t25.50\n10\twallet\tCoffee\tFood,out\t\t3.50\tFood/Out\n"
        ));
        assert!(session.file("wallet-2026-05.tsv").contains("Coffee"));
        assert_eq!(session.selected().unwrap().description.as_str(), "Coffee");
        assert_eq!(session.app.table.selected(), Some(4));

        // The next entry starts with the same account.
        session.press(KeyCode::Char('n'));
        assert_eq!(session.form().chosen_account(), Some(&sc("wallet")));
    }

    #[test]
    fn a_new_entry_can_start_a_new_month() {
        let mut session = Session::new(example(), "2026-05-10");
        session.press(KeyCode::Char('n'));
        session.press(KeyCode::Left);
        session.press(KeyCode::Left);
        session.type_text("20260715");
        session.tab(2);
        session.type_text("Rent");
        session.tab(3);
        session.type_text("800");
        session.tab(2);
        session.press(KeyCode::Enter);

        assert_eq!(session.app.view().unwrap().month, ym("2026-07"));
        assert_eq!(session.selected().unwrap().description.as_str(), "Rent");
        // The month in between is created too (I1).
        assert_eq!(
            session.file("2026-06.tsv"),
            "\t\tPrevious balance\t\t4474.50\t\n"
        );
        assert_eq!(
            session
                .disk()
                .closing_balance(&Scope::General, ym("2026-07")),
            "3674.50".parse().unwrap()
        );
    }

    #[test]
    fn new_entries_start_from_what_is_shown() {
        let mut session = Session::new(example(), "2026-05-10");
        session.press(KeyCode::Char('c'));
        session.press(KeyCode::Down);
        session.press(KeyCode::Down);
        session.press(KeyCode::Enter);
        session.press(KeyCode::Left);
        session.press(KeyCode::Char('n'));
        let form = session.form();
        assert_eq!(form.chosen_account(), Some(&sc("wallet")));
        let Input::Date(field) = &form.fields[0].input else {
            panic!()
        };
        assert_eq!(field.date(), Some(date("2026-04-01")));
    }

    #[test]
    fn editing_an_entry() {
        let mut session = Session::new(example(), "2026-05-10");
        session.press(KeyCode::End);
        session.press(KeyCode::Enter);
        assert_eq!(session.form().title, "Edit entry");
        session.tab(5);
        session.press(KeyCode::End);
        for _ in 0..5 {
            session.press(KeyCode::Backspace);
        }
        session.type_text("30");
        session.tab(2);
        assert!(matches!(
            session.press(KeyCode::Enter),
            Action::Write(Change::Edit { .. })
        ));
        assert_eq!(session.app.popup, None);
        let lunch = session.selected().unwrap();
        assert_eq!(lunch.description.as_str(), "Lunch");
        assert_eq!(lunch.amount, "30".parse().unwrap());
        assert!(session
            .file("wallet-2026-05.tsv")
            .contains("Lunch\t\t\t30.00"));

        // Moving it to another month follows it there.
        session.press(KeyCode::Char('e'));
        session.press(KeyCode::Left);
        session.press(KeyCode::Down);
        session.tab(7);
        session.press(KeyCode::Enter);
        assert_eq!(session.app.view().unwrap().month, ym("2026-04"));
        assert_eq!(session.selected().unwrap().description.as_str(), "Lunch");
        assert!(session.file("2026-04.tsv").contains("03\twallet\tLunch"));
        assert!(!session.file("2026-05.tsv").contains("Lunch"));
    }

    #[test]
    fn deleting_an_entry_asks_first() {
        let mut session = Session::new(example(), "2026-05-10");
        session.press(KeyCode::End);
        session.press(KeyCode::Char('d'));
        assert_eq!(
            session.confirm().question,
            "Delete \"Lunch\", 25.50 expense on 2026-05-03?"
        );
        // No is the default.
        assert_eq!(session.press(KeyCode::Enter), Action::Continue);
        assert_eq!(session.app.popup, None);
        assert_eq!(session.disk().entries(ym("2026-05")).len(), 4);

        session.press(KeyCode::Char('d'));
        assert!(matches!(
            session.press(KeyCode::Char('y')),
            Action::Write(Change::Delete { .. })
        ));
        assert_eq!(session.app.popup, None);
        assert_eq!(session.disk().entries(ym("2026-05")).len(), 3);
        assert!(!session.file("wallet-2026-05.tsv").contains("Lunch"));
        // The selection moves up to the last row left.
        assert_eq!(session.app.table.selected(), Some(2));
    }

    #[test]
    fn deleting_from_the_edit_panel() {
        let mut session = Session::new(example(), "2026-05-10");
        session.press(KeyCode::Enter);
        session.tab(8);
        session.press(KeyCode::Enter);
        assert_eq!(session.confirm().title, "Delete entry");
        // No goes back to the form.
        session.press(KeyCode::Char('n'));
        assert_eq!(session.form().title, "Edit entry");
        session.press(KeyCode::Enter);
        session.press(KeyCode::Left);
        session.press(KeyCode::Enter);
        assert_eq!(session.app.popup, None);
        let left: Vec<String> = session
            .disk()
            .entries(ym("2026-05"))
            .iter()
            .map(|e| e.description.to_string())
            .collect();
        assert_eq!(
            left,
            [
                "Transfer to Cash",
                "Transfer from Main bank account",
                "Lunch"
            ]
        );
    }

    #[test]
    fn transferring_between_accounts() {
        let mut session = Session::new(example(), "2026-05-10");
        session.press(KeyCode::Char('c'));
        session.press(KeyCode::Down);
        session.press(KeyCode::Down);
        session.press(KeyCode::Enter);
        session.press(KeyCode::Char('t'));
        session.tab(3);
        session.type_text("20");
        session.tab(1);
        assert!(matches!(
            session.press(KeyCode::Enter),
            Action::Write(Change::Transfer { .. })
        ));

        let disk = session.disk();
        let added: Vec<(String, String)> = disk.entries(ym("2026-05"))[4..]
            .iter()
            .map(|e| (e.account.to_string(), e.description.to_string()))
            .collect();
        assert_eq!(
            added,
            [
                ("wallet".into(), "Transfer to Main bank account".into()),
                ("bank".into(), "Transfer from Cash".into()),
            ]
        );
        // In the wallet view, the wallet's half is selected.
        assert_eq!(
            session.selected().unwrap().description.as_str(),
            "Transfer to Main bank account"
        );
        assert_eq!(
            disk.total_balance(&Scope::Account(sc("wallet"))),
            "54.50".parse().unwrap()
        );
    }

    #[test]
    fn forms_need_accounts() {
        let mut ledger = Ledger::new();
        ledger
            .add_account(Account::new(sc("bank"), "Main bank account").unwrap())
            .unwrap();
        let mut session = Session::new(ledger, "2026-05-10");
        session.press(KeyCode::Char('t'));
        assert_eq!(session.app.popup, None);
        assert_eq!(
            session.app.notice.as_deref(),
            Some("A transfer needs two accounts: press a to add one.")
        );
        // With nothing selected, e and d do nothing.
        session.press(KeyCode::Char('e'));
        session.press(KeyCode::Char('d'));
        assert_eq!(session.app.popup, None);
    }

    #[test]
    fn managing_accounts() {
        let mut session = Session::new(example(), "2026-05-10");
        session.press(KeyCode::Char('a'));
        assert_eq!(session.app.accounts, Some(0));

        // Add.
        session.press(KeyCode::Char('n'));
        session.type_text("card");
        session.press(KeyCode::Enter);
        session.type_text("Credit card");
        session.press(KeyCode::Enter);
        session.press(KeyCode::Enter);
        assert_eq!(session.app.popup, None);
        assert_eq!(
            session.file("accounts.tsv"),
            "bank\tMain bank account\ncard\tCredit card\nwallet\tCash\n"
        );
        assert_eq!(session.app.accounts, Some(1));

        // A shortcut that exists is refused in the form.
        session.press(KeyCode::Char('n'));
        session.type_text("bank");
        session.tab(1);
        session.type_text("Another bank");
        session.tab(1);
        session.press(KeyCode::Enter);
        assert_eq!(
            session.form().error,
            Some((0, "account bank already exists".into()))
        );
        assert_eq!(session.form().focused_field(), Some(0));
        session.press(KeyCode::Esc);
        assert_eq!(session.app.popup, None);

        // Edit.
        session.press(KeyCode::Char('e'));
        session.type_text(" (Visa)");
        session.tab(1);
        session.press(KeyCode::Enter);
        assert!(session
            .file("accounts.tsv")
            .contains("card\tCredit card (Visa)\n"));

        // Remove an account without entries: a plain question.
        session.press(KeyCode::Char('d'));
        let confirm = session.confirm();
        assert_eq!(confirm.question, "Remove \"Credit card (Visa)\" (card)?");
        assert_eq!(confirm.warning, None);
        session.press(KeyCode::Char('y'));
        assert!(!session.file("accounts.tsv").contains("card"));
        assert_eq!(session.app.accounts, Some(1));

        // Remove one with entries: its entries go, the other half of transfers stays.
        session.press(KeyCode::Char('d'));
        assert!(session.confirm().warning.is_some());
        session.press(KeyCode::Left);
        session.press(KeyCode::Enter);
        let disk = session.disk();
        assert_eq!(disk.accounts().len(), 1);
        assert!(!session.data.path().join("wallet-2026-05.tsv").exists());
        let left: Vec<String> = disk
            .entries(ym("2026-05"))
            .iter()
            .map(|e| e.description.to_string())
            .collect();
        assert_eq!(left, ["Salary", "Transfer to Cash"]);
        assert_eq!(session.app.accounts, Some(0));

        // Back to the main screen; the removed account's view is gone.
        session.press(KeyCode::Esc);
        assert_eq!(session.app.accounts, None);
        assert_eq!(session.app.view().unwrap().rows().len(), 2);
    }

    #[test]
    fn changes_on_disk_are_not_overwritten() {
        let mut session = Session::new(example(), "2026-05-10");
        session.press(KeyCode::End);
        session.press(KeyCode::Enter);
        session.tab(2);
        session.type_text(" with friends");

        // Meanwhile, the CLI changes the same entry.
        let other = DataDir::new(session.data.path());
        other
            .update(|ledger| {
                let id = EntryId {
                    month: ym("2026-05"),
                    index: 3,
                };
                let lunch = ledger.entry(id).unwrap().clone();
                let mut changed = lunch.clone();
                changed.amount = "27.00".parse().unwrap();
                ledger.edit_entry(id, &lunch, changed)
            })
            .unwrap();

        session.tab(5);
        session.press(KeyCode::Enter);
        assert_eq!(session.app.popup, None);
        assert_eq!(
            session.app.notice.as_deref(),
            Some("The data changed on disk and was reloaded; nothing was saved.")
        );
        let lunch = session.disk().entries(ym("2026-05"))[3].clone();
        assert_eq!(lunch.description.as_str(), "Lunch");
        assert_eq!(lunch.amount, "27.00".parse().unwrap());
        // The screen shows what is on disk now.
        assert_eq!(session.selected().unwrap().amount, "27.00".parse().unwrap());
    }

    #[test]
    fn a_held_lock_keeps_the_form_open() {
        let mut session = Session::new(example(), "2026-05-10");
        session.press(KeyCode::Char('n'));
        session.tab(2);
        session.type_text("Coffee");
        session.tab(3);
        session.type_text("3");
        session.tab(2);

        let lock = DataDir::new(session.data.path()).lock().unwrap();
        session.press(KeyCode::Enter);
        assert_eq!(
            session.app.notice.as_deref(),
            Some("Another fernico is writing to the data files; try again.")
        );
        assert_eq!(session.form().title, "New entry");
        assert_eq!(session.disk().entries(ym("2026-05")).len(), 4);

        drop(lock);
        session.press(KeyCode::Enter);
        assert_eq!(session.app.popup, None);
        assert_eq!(session.disk().entries(ym("2026-05")).len(), 5);
    }

    #[test]
    fn the_report_collapses_and_follows_the_month_and_account() {
        let mut ledger = example();
        for (on, category) in [("2026-05-04", "House/Repairs"), ("2026-04-04", "House")] {
            let mut entry = entry(on, "bank", "Tap", Kind::Expense, "40");
            entry.category = Some(category.parse().unwrap());
            ledger.add_entry(entry).unwrap();
        }
        let mut app = app_with(ledger, "2026-05-10");
        let labels = |app: &App| -> Vec<String> {
            let report = app.report.as_ref().expect("the report is open");
            let (_, rows) = report.contents(app.view().unwrap());
            rows.iter().map(|row| row.label().to_string()).collect()
        };
        app.handle(key(KeyCode::Char('g')));
        assert_eq!(labels(&app), ["House", "Repairs", "(uncategorized)"]);
        app.handle(key(KeyCode::Enter));
        assert_eq!(labels(&app), ["House", "(uncategorized)"]);
        app.handle(key(KeyCode::Char(' ')));
        assert_eq!(labels(&app).len(), 3);

        app.handle(key(KeyCode::Left));
        assert_eq!(month(&app), ym("2026-04"));
        assert_eq!(labels(&app), ["House", "(uncategorized)"]);
        app.handle(key(KeyCode::Char('c')));
        app.handle(key(KeyCode::End));
        app.handle(key(KeyCode::Enter));
        // The wallet has nothing in April.
        assert!(labels(&app).is_empty());
        app.handle(key(KeyCode::Down));
        app.handle(key(KeyCode::Enter));
        assert_eq!(app.handle(key(KeyCode::Char('r'))), Action::Reload);
        assert_eq!(app.handle(key(KeyCode::Esc)), Action::Continue);
        assert!(app.report.is_none());
    }
}
