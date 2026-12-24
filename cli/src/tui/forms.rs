//! Pop-up forms and confirmations (PRD §8.5–§8.8): their state and what keys do. Drawing is in
//! `view.rs`; applying the resulting [`Change`] is in `app.rs`.

use chrono::{Datelike, NaiveDate};
use fernico_core::{Account, Amount, Category, Description, Entry, EntryId, Kind, Shortcut, Tags};
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

/// A change the TUI asks the data directory to make.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Change {
    Add(Entry),
    Edit {
        id: EntryId,
        expected: Entry,
        new: Entry,
    },
    Delete {
        id: EntryId,
        expected: Entry,
    },
    Transfer {
        date: NaiveDate,
        from: Shortcut,
        to: Shortcut,
        amount: Amount,
    },
    AddAccount(Account),
    EditAccount {
        shortcut: Shortcut,
        description: String,
    },
    RemoveAccount(Shortcut),
}

/// A line of text being edited, with the cursor position in characters.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct TextField {
    pub text: String,
    pub cursor: usize,
}

impl TextField {
    pub fn new(text: &str) -> Self {
        Self {
            text: text.to_string(),
            cursor: text.chars().count(),
        }
    }

    fn byte_index(&self, chars: usize) -> usize {
        self.text
            .char_indices()
            .nth(chars)
            .map_or(self.text.len(), |(index, _)| index)
    }

    fn handle(&mut self, key: KeyEvent) {
        let length = self.text.chars().count();
        match key.code {
            KeyCode::Char(c)
                if !key
                    .modifiers
                    .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT) =>
            {
                let index = self.byte_index(self.cursor);
                self.text.insert(index, c);
                self.cursor += 1;
            }
            KeyCode::Backspace if self.cursor > 0 => {
                self.cursor -= 1;
                let index = self.byte_index(self.cursor);
                self.text.remove(index);
            }
            KeyCode::Delete if self.cursor < length => {
                let index = self.byte_index(self.cursor);
                self.text.remove(index);
            }
            KeyCode::Left => self.cursor = self.cursor.saturating_sub(1),
            KeyCode::Right => self.cursor = (self.cursor + 1).min(length),
            KeyCode::Home => self.cursor = 0,
            KeyCode::End => self.cursor = length,
            _ => {}
        }
    }
}

/// A date edited as three parts: `←`/`→` pick the part, `↑`/`↓` change it, digits type it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DateField {
    pub year: i32,
    pub month: u32,
    pub day: u32,
    /// 0 year, 1 month, 2 day.
    pub part: usize,
    typed: usize,
}

impl DateField {
    pub fn new(date: NaiveDate) -> Self {
        Self {
            year: date.year(),
            month: date.month(),
            day: date.day(),
            part: 2,
            typed: 0,
        }
    }

    pub fn date(&self) -> Option<NaiveDate> {
        NaiveDate::from_ymd_opt(self.year, self.month, self.day)
    }

    /// The date as `YYYY-MM-DD`, split into its three parts.
    pub fn parts(&self) -> [String; 3] {
        [
            format!("{:04}", self.year),
            format!("{:02}", self.month),
            format!("{:02}", self.day),
        ]
    }

    fn handle(&mut self, key: KeyEvent) {
        match key.code {
            KeyCode::Left => self.select(self.part.saturating_sub(1)),
            KeyCode::Right => self.select((self.part + 1).min(2)),
            KeyCode::Up => self.adjust(1),
            KeyCode::Down => self.adjust(-1),
            KeyCode::Char(c) if c.is_ascii_digit() => self.type_digit(c.to_digit(10).unwrap()),
            _ => {}
        }
    }

    fn select(&mut self, part: usize) {
        self.part = part;
        self.typed = 0;
    }

    fn adjust(&mut self, delta: i32) {
        let wrap = |value: u32, max: i32| ((value as i32 - 1 + delta).rem_euclid(max) + 1) as u32;
        match self.part {
            0 => self.year = (self.year + delta).clamp(1000, 9999),
            1 => self.month = wrap(self.month, 12),
            _ => self.day = wrap(self.day, 31),
        }
        self.typed = 0;
    }

    fn type_digit(&mut self, digit: u32) {
        let length = if self.part == 0 { 4 } else { 2 };
        let current = match self.part {
            0 => self.year as u32,
            1 => self.month,
            _ => self.day,
        };
        let value = if self.typed > 0 {
            current * 10 + digit
        } else {
            digit
        };
        match self.part {
            0 => self.year = value as i32,
            1 => self.month = value,
            _ => self.day = value,
        }
        self.typed += 1;
        if self.typed == length && self.part < 2 {
            self.select(self.part + 1);
        }
    }
}

/// One of a list of accounts, changed with `↑`/`↓` or by typing the first letter of a shortcut.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Choice {
    /// Shortcut and description of each account.
    pub options: Vec<(Shortcut, String)>,
    pub index: usize,
}

impl Choice {
    fn new(accounts: &[Account], selected: Option<&Shortcut>) -> Self {
        let options: Vec<(Shortcut, String)> = accounts
            .iter()
            .map(|a| (a.shortcut().clone(), a.description().to_string()))
            .collect();
        let index = selected
            .and_then(|s| options.iter().position(|(o, _)| o == s))
            .unwrap_or(0);
        Self { options, index }
    }

    pub fn selected(&self) -> &Shortcut {
        &self.options[self.index].0
    }

    fn handle(&mut self, key: KeyEvent) {
        let count = self.options.len();
        match key.code {
            KeyCode::Up => self.index = (self.index + count - 1) % count,
            KeyCode::Down => self.index = (self.index + 1) % count,
            KeyCode::Char(c)
                if !key
                    .modifiers
                    .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT) =>
            {
                self.jump_to(c)
            }
            _ => {}
        }
    }

    /// Selects the first account whose shortcut starts with a letter, if there is one.
    fn jump_to(&mut self, letter: char) {
        let letter = letter.to_ascii_lowercase();
        if let Some(index) = self
            .options
            .iter()
            .position(|(shortcut, _)| shortcut.as_str().starts_with(letter))
        {
            self.index = index;
        }
    }
}

/// A category typed as text, with the existing ones as suggestions: `→` at the end of the text
/// completes it, `↑`/`↓` go through all of them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CategoryField {
    pub text: TextField,
    /// Existing categories, by name.
    options: Vec<String>,
}

impl CategoryField {
    fn new(categories: &[Category], current: Option<&Category>) -> Self {
        Self {
            text: TextField::new(&current.map(Category::to_string).unwrap_or_default()),
            options: categories.iter().map(Category::to_string).collect(),
        }
    }

    fn key(path: &str) -> Vec<String> {
        path.split('/')
            .map(|level| level.trim().to_lowercase())
            .collect()
    }

    /// The first category that starts with the text, when the cursor is at its end.
    fn suggestion(&self) -> Option<&str> {
        let typed = self.text.text.to_lowercase();
        if typed.trim().is_empty() || self.text.cursor < self.text.text.chars().count() {
            return None;
        }
        self.options
            .iter()
            .find(|option| {
                let option = option.to_lowercase();
                option.starts_with(&typed) && option != typed
            })
            .map(String::as_str)
    }

    /// What the suggestion adds after the text.
    pub fn completion(&self) -> Option<String> {
        let typed = self.text.text.chars().count();
        self.suggestion()
            .map(|option| option.chars().skip(typed).collect())
    }

    fn handle(&mut self, key: KeyEvent) {
        let current = Self::key(&self.text.text);
        let new = match key.code {
            KeyCode::Right | KeyCode::End => self.suggestion().map(str::to_string),
            KeyCode::Down => self
                .options
                .iter()
                .find(|option| Self::key(option) > current)
                .cloned(),
            // Before the first category there is no category.
            KeyCode::Up => Some(
                self.options
                    .iter()
                    .rfind(|option| Self::key(option) < current)
                    .cloned()
                    .unwrap_or_default(),
            ),
            _ => None,
        };
        match new {
            Some(text) => self.text = TextField::new(&text),
            None => self.text.handle(key),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Input {
    Date(DateField),
    Choice(Choice),
    Text(TextField),
    Category(CategoryField),
    /// Expense or income, switched with `←`/`→` or Space.
    Kind(Kind),
    /// Shown but not editable.
    Fixed(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Field {
    pub label: &'static str,
    pub input: Input,
}

impl Field {
    fn new(label: &'static str, input: Input) -> Self {
        Self { label, input }
    }

    fn handle(&mut self, key: KeyEvent) {
        match &mut self.input {
            Input::Date(date) => date.handle(key),
            Input::Choice(choice) => choice.handle(key),
            Input::Text(text) => text.handle(key),
            Input::Category(category) => category.handle(key),
            Input::Kind(kind) => {
                if matches!(
                    key.code,
                    KeyCode::Left | KeyCode::Right | KeyCode::Char(' ')
                ) {
                    *kind = match kind {
                        Kind::Expense => Kind::Income,
                        Kind::Income => Kind::Expense,
                    };
                }
            }
            Input::Fixed(_) => {}
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Button {
    /// Add, Save or Transfer.
    Submit(&'static str),
    Delete,
    Cancel,
}

impl Button {
    pub fn label(self) -> &'static str {
        match self {
            Self::Submit(label) => label,
            Self::Delete => "Delete",
            Self::Cancel => "Cancel",
        }
    }
}

/// What a form is for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Purpose {
    NewEntry,
    EditEntry { id: EntryId, original: Entry },
    Transfer,
    NewAccount,
    EditAccount(Shortcut),
}

/// What the form wants after a key.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    Stay,
    Cancel,
    Submit,
    Delete,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Form {
    pub title: &'static str,
    pub purpose: Purpose,
    pub fields: Vec<Field>,
    pub buttons: Vec<Button>,
    /// Index over the fields, then the buttons.
    pub focus: usize,
    /// A problem with one of the fields, shown under it.
    pub error: Option<(usize, String)>,
}

// Field positions, by form.
const DATE: usize = 0;
const ACCOUNT: usize = 1;
const DESCRIPTION: usize = 2;
const CATEGORY: usize = 3;
const TAGS: usize = 4;
const VALUE: usize = 5;
const KIND: usize = 6;
const TRANSFER_FROM: usize = 1;
const TRANSFER_TO: usize = 2;
const TRANSFER_VALUE: usize = 3;
const SHORTCUT: usize = 0;
const ACCOUNT_DESCRIPTION: usize = 1;

impl Form {
    fn new(
        title: &'static str,
        purpose: Purpose,
        fields: Vec<Field>,
        buttons: Vec<Button>,
    ) -> Self {
        let mut form = Self {
            title,
            purpose,
            fields,
            buttons,
            focus: 0,
            error: None,
        };
        if !form.focusable(0) {
            form.move_focus(true);
        }
        form
    }

    fn entry_fields(
        date: NaiveDate,
        accounts: &[Account],
        categories: &[Category],
        account: Option<&Shortcut>,
        entry: Option<&Entry>,
    ) -> Vec<Field> {
        let text = |value: Option<String>| Input::Text(TextField::new(&value.unwrap_or_default()));
        vec![
            Field::new("Date", Input::Date(DateField::new(date))),
            Field::new("Account", Input::Choice(Choice::new(accounts, account))),
            Field::new(
                "Description",
                text(entry.map(|e| e.description.to_string())),
            ),
            Field::new(
                "Category",
                Input::Category(CategoryField::new(
                    categories,
                    entry.and_then(|e| e.category.as_ref()),
                )),
            ),
            Field::new("Tags", text(entry.map(|e| e.tags.to_string()))),
            Field::new("Value", text(entry.map(|e| e.amount.to_string()))),
            Field::new("Type", Input::Kind(entry.map_or(Kind::Expense, |e| e.kind))),
        ]
    }

    pub fn new_entry(
        date: NaiveDate,
        accounts: &[Account],
        categories: &[Category],
        account: Option<&Shortcut>,
    ) -> Self {
        Self::new(
            "New entry",
            Purpose::NewEntry,
            Self::entry_fields(date, accounts, categories, account, None),
            vec![Button::Submit("Add"), Button::Cancel],
        )
    }

    pub fn edit_entry(
        id: EntryId,
        entry: &Entry,
        accounts: &[Account],
        categories: &[Category],
    ) -> Self {
        Self::new(
            "Edit entry",
            Purpose::EditEntry {
                id,
                original: entry.clone(),
            },
            Self::entry_fields(
                entry.date,
                accounts,
                categories,
                Some(&entry.account),
                Some(entry),
            ),
            vec![Button::Submit("Save"), Button::Delete, Button::Cancel],
        )
    }

    pub fn transfer(date: NaiveDate, accounts: &[Account], from: Option<&Shortcut>) -> Self {
        let from = Choice::new(accounts, from);
        let to_index = (0..accounts.len())
            .map(|offset| (from.index + 1 + offset) % accounts.len())
            .find(|index| *index != from.index)
            .unwrap_or(0);
        let to = Choice {
            index: to_index,
            ..from.clone()
        };
        Self::new(
            "Transfer",
            Purpose::Transfer,
            vec![
                Field::new("Date", Input::Date(DateField::new(date))),
                Field::new("From", Input::Choice(from)),
                Field::new("To", Input::Choice(to)),
                Field::new("Value", Input::Text(TextField::default())),
            ],
            vec![Button::Submit("Transfer"), Button::Cancel],
        )
    }

    pub fn new_account() -> Self {
        Self::new(
            "New account",
            Purpose::NewAccount,
            vec![
                Field::new("Shortcut", Input::Text(TextField::default())),
                Field::new("Description", Input::Text(TextField::default())),
            ],
            vec![Button::Submit("Add"), Button::Cancel],
        )
    }

    pub fn edit_account(account: &Account) -> Self {
        Self::new(
            "Edit account",
            Purpose::EditAccount(account.shortcut().clone()),
            vec![
                Field::new("Shortcut", Input::Fixed(account.shortcut().to_string())),
                Field::new(
                    "Description",
                    Input::Text(TextField::new(account.description())),
                ),
            ],
            vec![Button::Submit("Save"), Button::Cancel],
        )
    }

    pub fn focused_field(&self) -> Option<usize> {
        (self.focus < self.fields.len()).then_some(self.focus)
    }

    pub fn focused_button(&self) -> Option<Button> {
        self.focus
            .checked_sub(self.fields.len())
            .and_then(|index| self.buttons.get(index).copied())
    }

    fn focusable(&self, index: usize) -> bool {
        self.fields
            .get(index)
            .is_none_or(|field| !matches!(field.input, Input::Fixed(_)))
    }

    fn move_focus(&mut self, forward: bool) {
        let count = self.fields.len() + self.buttons.len();
        loop {
            self.focus = if forward {
                (self.focus + 1) % count
            } else {
                (self.focus + count - 1) % count
            };
            if self.focusable(self.focus) {
                break;
            }
        }
    }

    pub fn handle(&mut self, key: KeyEvent) -> Outcome {
        match key.code {
            KeyCode::Esc => return Outcome::Cancel,
            KeyCode::Tab => self.move_focus(true),
            KeyCode::BackTab => self.move_focus(false),
            KeyCode::Enter => match self.focused_button() {
                None => self.move_focus(true),
                Some(Button::Submit(_)) => return Outcome::Submit,
                Some(Button::Delete) => return Outcome::Delete,
                Some(Button::Cancel) => return Outcome::Cancel,
            },
            KeyCode::Left if self.focused_button().is_some() => {
                if self.focus > self.fields.len() {
                    self.focus -= 1;
                }
            }
            KeyCode::Right if self.focused_button().is_some() => {
                if self.focus + 1 < self.fields.len() + self.buttons.len() {
                    self.focus += 1;
                }
            }
            _ => {
                if let Some(index) = self.focused_field() {
                    self.fields[index].handle(key);
                }
            }
        }
        Outcome::Stay
    }

    /// Marks a field as having a problem, and moves the focus to it.
    pub fn fail(&mut self, field: usize, message: impl Into<String>) {
        self.error = Some((field, message.into()));
        self.focus = field;
    }

    /// The change the form describes. If a field is invalid, it is marked and `None` is returned.
    pub fn change(&mut self) -> Option<Change> {
        match self.build() {
            Ok(change) => {
                self.error = None;
                Some(change)
            }
            Err((field, message)) => {
                self.fail(field, message);
                None
            }
        }
    }

    /// The account chosen in the first account field, for remembering it.
    pub fn chosen_account(&self) -> Option<&Shortcut> {
        self.fields.iter().find_map(|field| match &field.input {
            Input::Choice(choice) => Some(choice.selected()),
            _ => None,
        })
    }

    fn text(&self, index: usize) -> &str {
        match &self.fields[index].input {
            Input::Text(text) => &text.text,
            Input::Category(category) => &category.text.text,
            Input::Fixed(text) => text,
            _ => "",
        }
    }

    fn date(&self, index: usize) -> Result<NaiveDate, (usize, String)> {
        let Input::Date(field) = &self.fields[index].input else {
            unreachable!("field {index} is a date")
        };
        let date = field
            .date()
            .ok_or_else(|| (index, "not a valid date".to_string()))?;
        if !(1000..=9999).contains(&date.year()) {
            return Err((index, "the year must be between 1000 and 9999".into()));
        }
        Ok(date)
    }

    fn choice(&self, index: usize) -> &Shortcut {
        let Input::Choice(choice) = &self.fields[index].input else {
            unreachable!("field {index} is a choice")
        };
        choice.selected()
    }

    fn amount(&self, index: usize) -> Result<Amount, (usize, String)> {
        self.text(index)
            .trim()
            .parse::<Amount>()
            .map_err(|e| (index, e.to_string()))
    }

    fn build(&self) -> Result<Change, (usize, String)> {
        let at =
            |index: usize| move |error: fernico_core::ValidationError| (index, error.to_string());
        match &self.purpose {
            Purpose::NewEntry | Purpose::EditEntry { .. } => {
                let Input::Kind(kind) = self.fields[KIND].input else {
                    unreachable!("the type field")
                };
                let category =
                    Category::parse_optional(self.text(CATEGORY)).map_err(at(CATEGORY))?;
                let entry = Entry {
                    date: self.date(DATE)?,
                    account: self.choice(ACCOUNT).clone(),
                    description: Description::new(self.text(DESCRIPTION))
                        .map_err(at(DESCRIPTION))?,
                    tags: Tags::parse(self.text(TAGS)).map_err(at(TAGS))?,
                    kind,
                    amount: self.amount(VALUE)?,
                    category,
                    extra: String::new(),
                };
                Ok(match &self.purpose {
                    Purpose::EditEntry { id, original } => Change::Edit {
                        id: *id,
                        expected: original.clone(),
                        new: entry,
                    },
                    _ => Change::Add(entry),
                })
            }
            Purpose::Transfer => {
                let date = self.date(DATE)?;
                let from = self.choice(TRANSFER_FROM).clone();
                let to = self.choice(TRANSFER_TO).clone();
                if from == to {
                    return Err((TRANSFER_TO, "choose a different account".into()));
                }
                let amount = self.amount(TRANSFER_VALUE)?;
                Ok(Change::Transfer {
                    date,
                    from,
                    to,
                    amount,
                })
            }
            Purpose::NewAccount => {
                let shortcut = Shortcut::new(self.text(SHORTCUT).trim()).map_err(at(SHORTCUT))?;
                let account = Account::new(shortcut, self.text(ACCOUNT_DESCRIPTION))
                    .map_err(at(ACCOUNT_DESCRIPTION))?;
                Ok(Change::AddAccount(account))
            }
            Purpose::EditAccount(shortcut) => {
                let account = Account::new(shortcut.clone(), self.text(ACCOUNT_DESCRIPTION))
                    .map_err(at(ACCOUNT_DESCRIPTION))?;
                Ok(Change::EditAccount {
                    shortcut: shortcut.clone(),
                    description: account.description().to_string(),
                })
            }
        }
    }
}

/// What a confirmation wants after a key.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Answer {
    Waiting,
    Yes,
    No,
}

/// A yes/no question before a change that deletes data. **No** has the focus when it opens.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Confirm {
    pub title: &'static str,
    pub question: String,
    /// Shown in the warning colour.
    pub warning: Option<String>,
    pub note: Option<String>,
    pub change: Change,
    /// The form to go back to if the answer is no.
    pub back: Option<Form>,
    pub yes: bool,
}

impl Confirm {
    pub fn new(title: &'static str, question: String, change: Change) -> Self {
        Self {
            title,
            question,
            warning: None,
            note: None,
            change,
            back: None,
            yes: false,
        }
    }

    pub fn handle(&mut self, key: KeyEvent) -> Answer {
        match key.code {
            KeyCode::Char('y' | 'Y') => Answer::Yes,
            KeyCode::Char('n' | 'N') | KeyCode::Esc => Answer::No,
            KeyCode::Enter if self.yes => Answer::Yes,
            KeyCode::Enter => Answer::No,
            KeyCode::Left | KeyCode::Right | KeyCode::Tab | KeyCode::BackTab => {
                self.yes = !self.yes;
                Answer::Waiting
            }
            _ => Answer::Waiting,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tui::app::tests::{date, entry, key, sc};
    use ratatui::crossterm::event::{KeyEventKind, KeyEventState};

    fn accounts() -> Vec<Account> {
        vec![
            Account::new(sc("bank"), "Main bank account").unwrap(),
            Account::new(sc("wallet"), "Cash").unwrap(),
        ]
    }

    fn type_text(form: &mut Form, text: &str) {
        for c in text.chars() {
            form.handle(key(KeyCode::Char(c)));
        }
    }

    fn shift_tab() -> KeyEvent {
        KeyEvent {
            code: KeyCode::BackTab,
            modifiers: KeyModifiers::SHIFT,
            kind: KeyEventKind::Press,
            state: KeyEventState::NONE,
        }
    }

    #[test]
    fn text_fields_edit_at_the_cursor() {
        let mut field = TextField::new("Lunh");
        field.handle(key(KeyCode::Left));
        field.handle(key(KeyCode::Char('c')));
        assert_eq!((field.text.as_str(), field.cursor), ("Lunch", 4));
        field.handle(key(KeyCode::Home));
        field.handle(key(KeyCode::Delete));
        field.handle(key(KeyCode::Char('ç')));
        field.handle(key(KeyCode::End));
        field.handle(key(KeyCode::Backspace));
        assert_eq!(field.text, "çunc");
        field.handle(key(KeyCode::Home));
        field.handle(key(KeyCode::Backspace));
        assert_eq!(field.text, "çunc");
    }

    #[test]
    fn dates_change_by_part() {
        let mut field = DateField::new(date("2026-05-31"));
        assert_eq!(field.part, 2);
        field.handle(key(KeyCode::Up));
        assert_eq!(field.parts(), ["2026", "05", "01"]);
        field.handle(key(KeyCode::Left));
        field.handle(key(KeyCode::Down));
        field.handle(key(KeyCode::Down));
        assert_eq!(field.parts(), ["2026", "03", "01"]);
        field.handle(key(KeyCode::Left));
        field.handle(key(KeyCode::Left));
        field.handle(key(KeyCode::Up));
        assert_eq!(field.date(), Some(date("2027-03-01")));

        // Typing a part moves on to the next one when it is complete.
        let mut field = DateField::new(date("2026-05-31"));
        field.part = 0;
        for c in "20271209".chars() {
            field.handle(key(KeyCode::Char(c)));
        }
        assert_eq!(field.date(), Some(date("2027-12-09")));
        field.handle(key(KeyCode::Left));
        field.handle(key(KeyCode::Char('2')));
        assert_eq!(field.parts(), ["2027", "02", "09"]);
        field.handle(key(KeyCode::Right));
        for c in "30".chars() {
            field.handle(key(KeyCode::Char(c)));
        }
        assert_eq!(field.date(), None);
    }

    #[test]
    fn a_new_entry_form_builds_an_add() {
        let mut form = Form::new_entry(date("2026-05-03"), &accounts(), &[], Some(&sc("wallet")));
        assert_eq!(form.focused_field(), Some(DATE));
        form.handle(key(KeyCode::Tab));
        form.handle(key(KeyCode::Up));
        assert_eq!(form.chosen_account(), Some(&sc("bank")));
        form.handle(key(KeyCode::Enter));
        type_text(&mut form, "Lunch");
        form.handle(key(KeyCode::Tab));
        type_text(&mut form, "Food/Out");
        form.handle(key(KeyCode::Tab));
        type_text(&mut form, "food, out");
        form.handle(key(KeyCode::Tab));
        type_text(&mut form, "25,5");
        form.handle(key(KeyCode::Tab));
        form.handle(key(KeyCode::Char(' ')));
        form.handle(key(KeyCode::Char(' ')));
        form.handle(key(KeyCode::Tab));
        assert_eq!(form.focused_button(), Some(Button::Submit("Add")));
        assert_eq!(form.handle(key(KeyCode::Enter)), Outcome::Submit);

        let mut expected = entry("2026-05-03", "bank", "Lunch", Kind::Expense, "25.50");
        expected.tags = Tags::parse("food,out").unwrap();
        expected.category = Some(Category::parse("Food/Out").unwrap());
        assert_eq!(form.change(), Some(Change::Add(expected)));
    }

    #[test]
    fn typing_a_letter_jumps_to_an_account() {
        let accounts = ["bank", "card", "cash", "wallet"]
            .map(|shortcut| Account::new(sc(shortcut), "An account").unwrap());
        let mut form = Form::new_entry(date("2026-05-03"), &accounts, &[], None);
        form.focus = ACCOUNT;
        for (letter, expected) in [
            ('w', "wallet"),
            ('c', "card"),
            // The first match again, not the next one.
            ('c', "card"),
            // No shortcut starts with it.
            ('x', "card"),
            ('B', "bank"),
        ] {
            form.handle(key(KeyCode::Char(letter)));
            assert_eq!(form.choice(ACCOUNT), &sc(expected), "after {letter}");
        }
        form.handle(KeyEvent::new(KeyCode::Char('w'), KeyModifiers::CONTROL));
        assert_eq!(form.choice(ACCOUNT), &sc("bank"));
        assert_eq!(form.focused_field(), Some(ACCOUNT));
    }

    #[test]
    fn categories_are_suggested() {
        let options = ["Food", "House", "House/Cleaning", "House/Repairs"]
            .map(|c| Category::parse(c).unwrap());
        let mut field = CategoryField::new(&options, None);
        assert_eq!(field.completion(), None);
        let press = |field: &mut CategoryField, code| field.handle(key(code));

        press(&mut field, KeyCode::Char('h'));
        assert_eq!(field.completion().as_deref(), Some("ouse"));
        press(&mut field, KeyCode::Right);
        assert_eq!(field.text, TextField::new("House"));
        for c in "/r".chars() {
            press(&mut field, KeyCode::Char(c));
        }
        assert_eq!(field.completion().as_deref(), Some("epairs"));
        // Not in the middle of the text, where → moves the cursor.
        press(&mut field, KeyCode::Left);
        assert_eq!(field.completion(), None);
        press(&mut field, KeyCode::Right);
        assert_eq!(field.text.text, "House/r");
        press(&mut field, KeyCode::Right);
        assert_eq!(field.text.text, "House/Repairs");
        assert_eq!(field.completion(), None);

        // Up and down go through all of them, and past the first to none.
        press(&mut field, KeyCode::Down);
        assert_eq!(field.text.text, "House/Repairs");
        for expected in ["House/Cleaning", "House", "Food", "", ""] {
            press(&mut field, KeyCode::Up);
            assert_eq!(field.text.text, expected);
        }
        press(&mut field, KeyCode::Down);
        assert_eq!(field.text.text, "Food");
    }

    #[test]
    fn invalid_categories_are_marked() {
        let mut form = Form::new_entry(date("2026-05-03"), &accounts(), &[], None);
        form.focus = DESCRIPTION;
        type_text(&mut form, "Tap");
        form.focus = CATEGORY;
        type_text(&mut form, "House//Repairs");
        form.focus = VALUE;
        type_text(&mut form, "40");
        assert_eq!(form.change(), None);
        assert_eq!(form.focused_field(), Some(CATEGORY));
    }

    #[test]
    fn invalid_fields_are_marked() {
        let mut form = Form::new_entry(date("2026-05-03"), &accounts(), &[], None);
        form.focus = VALUE;
        type_text(&mut form, "1.234");
        assert_eq!(form.change(), None);
        assert_eq!(
            form.error,
            Some((DESCRIPTION, "the description cannot be empty".into()))
        );
        assert_eq!(form.focused_field(), Some(DESCRIPTION));
        type_text(&mut form, "Lunch");
        assert_eq!(form.change(), None);
        assert_eq!(
            form.error,
            Some((VALUE, "the value has more than two decimal places".into()))
        );

        let Input::Date(date_field) = &mut form.fields[DATE].input else {
            panic!()
        };
        date_field.day = 31;
        date_field.month = 2;
        assert_eq!(form.change(), None);
        assert_eq!(form.error, Some((DATE, "not a valid date".into())));
    }

    #[test]
    fn editing_keeps_the_original_for_conflict_detection() {
        let original = entry("2026-05-03", "wallet", "Lunch", Kind::Expense, "25.50");
        let id = EntryId {
            month: original.month(),
            index: 3,
        };
        let mut form = Form::edit_entry(id, &original, &accounts(), &[]);
        assert_eq!(
            form.buttons,
            [Button::Submit("Save"), Button::Delete, Button::Cancel]
        );
        form.focus = KIND;
        form.handle(key(KeyCode::Right));
        let Some(Change::Edit {
            id: changed,
            expected,
            new,
        }) = form.change()
        else {
            panic!("not an edit")
        };
        assert_eq!(changed, id);
        assert_eq!(expected, original);
        assert_eq!(new.kind, Kind::Income);
        assert_eq!(new.description, original.description);

        // Focus goes around: back from the first field to the last button.
        form.focus = 0;
        form.handle(shift_tab());
        assert_eq!(form.focused_button(), Some(Button::Cancel));
        form.handle(key(KeyCode::Left));
        assert_eq!(form.handle(key(KeyCode::Enter)), Outcome::Delete);
        assert_eq!(form.handle(key(KeyCode::Esc)), Outcome::Cancel);
    }

    #[test]
    fn transfers_need_two_different_accounts() {
        let mut form = Form::transfer(date("2026-05-03"), &accounts(), Some(&sc("bank")));
        assert_eq!(form.choice(TRANSFER_TO), &sc("wallet"));
        form.focus = TRANSFER_VALUE;
        type_text(&mut form, "100");
        assert!(matches!(form.change(), Some(Change::Transfer { .. })));
        form.focus = TRANSFER_TO;
        form.handle(key(KeyCode::Down));
        assert_eq!(form.change(), None);
        assert_eq!(
            form.error,
            Some((TRANSFER_TO, "choose a different account".into()))
        );
    }

    #[test]
    fn account_forms() {
        let mut form = Form::new_account();
        type_text(&mut form, "Card");
        form.handle(key(KeyCode::Tab));
        type_text(&mut form, "Credit card");
        assert_eq!(form.change(), None);
        assert_eq!(form.error.as_ref().map(|e| e.0), Some(SHORTCUT));
        form.handle(key(KeyCode::Home));
        form.handle(key(KeyCode::Delete));
        form.handle(key(KeyCode::Char('c')));
        assert_eq!(
            form.change(),
            Some(Change::AddAccount(
                Account::new(sc("card"), "Credit card").unwrap()
            ))
        );

        // The shortcut of an existing account cannot change; focus skips it.
        let mut form = Form::edit_account(&accounts()[1]);
        assert_eq!(form.focused_field(), Some(ACCOUNT_DESCRIPTION));
        form.handle(key(KeyCode::Tab));
        form.handle(key(KeyCode::Tab));
        form.handle(key(KeyCode::Tab));
        assert_eq!(form.focused_field(), Some(ACCOUNT_DESCRIPTION));
        type_text(&mut form, " box");
        assert_eq!(
            form.change(),
            Some(Change::EditAccount {
                shortcut: sc("wallet"),
                description: "Cash box".into()
            })
        );
    }

    #[test]
    fn confirmations_default_to_no() {
        let change = Change::RemoveAccount(sc("wallet"));
        let mut confirm = Confirm::new("Remove account", "Remove?".into(), change);
        assert_eq!(confirm.handle(key(KeyCode::Enter)), Answer::No);
        assert_eq!(confirm.handle(key(KeyCode::Left)), Answer::Waiting);
        assert_eq!(confirm.handle(key(KeyCode::Enter)), Answer::Yes);
        assert_eq!(confirm.handle(key(KeyCode::Char('n'))), Answer::No);
        assert_eq!(confirm.handle(key(KeyCode::Char('y'))), Answer::Yes);
        assert_eq!(confirm.handle(key(KeyCode::Esc)), Answer::No);
    }
}
