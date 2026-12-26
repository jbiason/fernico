//! Drawing the TUI (PRD §8.2–§8.8): borderless, one accent colour, dimmed secondary text.

use fernico_core::{Cents, Entry, Kind, RowKind, Scope, YearMonth};
use ratatui::{
    layout::{Constraint, Layout, Position, Rect},
    text::{Line, Span},
    widgets::{
        Block, BorderType, Cell, Clear, HighlightSpacing, Paragraph, Row, Scrollbar,
        ScrollbarOrientation, ScrollbarState, Table, Wrap,
    },
    Frame,
};

use super::app::{App, Popup, Screen, View};
use super::forms::{Confirm, Form, Input};
use super::theme::Theme;

pub const MIN_WIDTH: u16 = 80;
pub const MIN_HEIGHT: u16 = 24;

/// Space for the `> ` selection marker, left of every table row.
const MARKER: &str = "> ";
const GUTTER: u16 = 2;
const SPACING: u16 = 2;

const MONTHS: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];

fn month_name(month: YearMonth) -> String {
    format!("{} {}", MONTHS[month.month() as usize - 1], month.year())
}

fn short_month_name(month: YearMonth) -> String {
    format!(
        "{} {}",
        &MONTHS[month.month() as usize - 1][..3],
        month.year()
    )
}

pub fn draw(frame: &mut Frame, app: &mut App) {
    let area = frame.area();
    if area.width < MIN_WIDTH || area.height < MIN_HEIGHT {
        let message = format!(
            "The terminal is too small: Fernico needs at least {MIN_WIDTH}×{MIN_HEIGHT} (this one is {}×{}).",
            area.width, area.height
        );
        frame.render_widget(Paragraph::new(message).wrap(Wrap { trim: true }), area);
        return;
    }

    // Two columns of margin on the right, matching the selection gutter on the left.
    let area = Rect {
        width: area.width - GUTTER,
        ..area
    };
    let theme = app.theme;
    match &app.screen {
        Screen::Failed(error) => draw_failure(frame, area, theme, error),
        Screen::Ledger(_) if app.accounts.is_some() => draw_accounts(frame, area, app),
        Screen::Ledger(_) if app.report.is_some() => draw_report(frame, area, app),
        Screen::Ledger(_) => draw_ledger(frame, area, app),
    }

    match &app.popup {
        Some(Popup::Scope(highlighted)) => draw_scope_picker(frame, app, *highlighted),
        Some(Popup::Help) => draw_help(frame, theme),
        Some(Popup::Form(form)) => draw_form(frame, theme, form),
        Some(Popup::Confirm(confirm)) => draw_confirm(frame, theme, confirm),
        None => {}
    }
}

/// The area inside the left gutter, for lines that are not table rows.
fn padded(area: Rect) -> Rect {
    Rect {
        x: area.x + GUTTER,
        width: area.width.saturating_sub(GUTTER),
        ..area
    }
}

fn draw_failure(frame: &mut Frame, area: Rect, theme: Theme, error: &str) {
    let [title, _, body, keys] = Layout::vertical([
        Constraint::Length(1),
        Constraint::Length(1),
        Constraint::Fill(1),
        Constraint::Length(1),
    ])
    .areas(area);
    frame.render_widget(
        Paragraph::new("Fernico cannot read the data files")
            .style(theme.warning().patch(theme.bold())),
        padded(title),
    );
    frame.render_widget(
        Paragraph::new(error.to_string()).wrap(Wrap { trim: false }),
        padded(body),
    );
    frame.render_widget(
        key_hints(theme, &[("r", "reload"), ("q", "quit")]),
        padded(keys),
    );
}

/// Formats a balance, in red if it is negative.
fn balance_span(theme: Theme, value: Cents) -> Span<'static> {
    let style = if value.is_negative() {
        theme.warning()
    } else {
        Default::default()
    };
    Span::styled(value.grouped(), style)
}

/// Cuts text to `width` characters, ending in `…` if it was longer.
fn truncate(text: &str, width: usize) -> String {
    if text.chars().count() <= width {
        text.to_string()
    } else {
        let mut cut: String = text.chars().take(width.saturating_sub(1)).collect();
        cut.push('…');
        cut
    }
}

/// Column layout shared by the header, the balance rows and the entries, so they line up.
struct Columns {
    general: bool,
    account: u16,
    amount: u16,
    description: u16,
}

impl Columns {
    fn new(view: &View, rows: &[(Entry, Cents)], previous: Cents, area: Rect) -> Self {
        let general = view.scope == Scope::General;
        let account = view
            .ledger
            .accounts()
            .iter()
            .map(|a| a.shortcut().as_str().len() as u16)
            .max()
            .unwrap_or(0)
            .max("Account".len() as u16);
        let widest = rows
            .iter()
            .flat_map(|(entry, balance)| [entry.amount.cents(), *balance])
            .chain([previous])
            .map(|value| value.grouped().len() as u16)
            .max()
            .unwrap_or(0);
        let amount = widest.max("Balance".len() as u16);
        let fixed = GUTTER
            + 3
            + if general { account + SPACING } else { 0 }
            + 3 * (amount + SPACING)
            + SPACING;
        Self {
            general,
            account,
            amount,
            description: area.width.saturating_sub(fixed).max(10),
        }
    }

    fn widths(&self) -> Vec<Constraint> {
        let mut widths = vec![Constraint::Length(3), Constraint::Fill(1)];
        if self.general {
            widths.push(Constraint::Length(self.account));
        }
        widths.extend([Constraint::Length(self.amount); 3]);
        widths
    }

    fn table<'a>(&self, rows: Vec<Row<'a>>) -> Table<'a> {
        Table::new(rows, self.widths())
            .column_spacing(SPACING)
            .highlight_symbol(MARKER)
            .highlight_spacing(HighlightSpacing::Always)
    }

    /// A row from its cells: day, description, account, income, expense, balance. The account
    /// cell is dropped in a single-account view; amounts are right-aligned.
    fn row<'a>(&self, cells: [Line<'a>; 6]) -> Row<'a> {
        let [day, description, account, income, expense, balance] = cells;
        let mut cells = vec![Cell::from(day), Cell::from(description)];
        if self.general {
            cells.push(Cell::from(account));
        }
        cells.extend([income, expense, balance].map(|line| Cell::from(line.right_aligned())));
        Row::new(cells)
    }
}

/// The neighbouring months, when there are any.
fn draw_months(frame: &mut Frame, area: Rect, theme: Theme, view: &View) {
    if let Some(month) = view.previous_month() {
        frame.render_widget(
            Paragraph::new(Span::styled(
                format!("‹ {}", short_month_name(month)),
                theme.dim(),
            )),
            area,
        );
    }
    if let Some(month) = view.next_month() {
        frame.render_widget(
            Paragraph::new(Span::styled(
                format!("{} ›", short_month_name(month)),
                theme.dim(),
            ))
            .right_aligned(),
            area,
        );
    }
}

fn scope_name(view: &View) -> String {
    match &view.scope {
        Scope::General => "General".to_string(),
        Scope::Account(shortcut) => {
            let description = view
                .ledger
                .account(shortcut)
                .map(|account| account.description())
                .unwrap_or_default();
            format!("{description} ({shortcut})")
        }
    }
}

fn draw_ledger(frame: &mut Frame, area: Rect, app: &mut App) {
    let theme = app.theme;
    let Screen::Ledger(view) = &app.screen else {
        return;
    };

    let [title, banner, header, rule_top, previous_row, entries_area, rule_bottom, current_row, _, months, keys] =
        Layout::vertical([
            Constraint::Length(1),
            Constraint::Length(1),
            Constraint::Length(1),
            Constraint::Length(1),
            Constraint::Length(1),
            Constraint::Fill(1),
            Constraint::Length(1),
            Constraint::Length(1),
            Constraint::Length(1),
            Constraint::Length(1),
            Constraint::Length(1),
        ])
        .areas(area);

    // Title, and the total balance on the right.
    frame.render_widget(
        Paragraph::new(Line::from(vec![
            Span::styled(month_name(view.month), theme.bold()),
            Span::raw(" · "),
            Span::styled(scope_name(view), theme.accent()),
        ])),
        padded(title),
    );
    frame.render_widget(
        Paragraph::new(Line::from(vec![
            Span::styled("Total balance  ", theme.dim()),
            balance_span(theme, view.ledger.total_balance(&view.scope)),
        ]))
        .right_aligned(),
        padded(title),
    );

    draw_banner(frame, padded(banner), app, view);

    // The entries, with their running balance.
    let previous = view.ledger.previous_balance(&view.scope, view.month);
    let mut balance = previous;
    let rows: Vec<(Entry, Cents)> = view
        .rows()
        .into_iter()
        .map(|(_, entry)| {
            balance += entry.signed();
            (entry.clone(), balance)
        })
        .collect();
    let columns = Columns::new(view, &rows, previous, area);
    let width = columns.description as usize;

    let header_row = columns.row(
        [
            "Day",
            "Description",
            "Account",
            "Income",
            "Expense",
            "Balance",
        ]
        .map(|title| Line::styled(title, theme.accent())),
    );
    frame.render_widget(columns.table(vec![header_row]), header);

    let rule =
        |area: Rect| Paragraph::new("─".repeat(padded(area).width as usize)).style(theme.rule());
    frame.render_widget(rule(rule_top), padded(rule_top));
    frame.render_widget(rule(rule_bottom), padded(rule_bottom));

    let balance_row = |label: &'static str, value: Cents| {
        columns.row([
            Line::default(),
            Line::styled(label, theme.dim()),
            Line::default(),
            Line::default(),
            Line::default(),
            Line::from(balance_span(theme, value)),
        ])
    };
    frame.render_widget(
        columns.table(vec![balance_row("Previous balance", previous)]),
        previous_row,
    );
    frame.render_widget(
        columns.table(vec![balance_row("Current balance", balance)]),
        current_row,
    );

    if rows.is_empty() {
        let indent = GUTTER + 3 + SPACING;
        let area = Rect {
            x: entries_area.x + indent,
            width: entries_area.width.saturating_sub(indent),
            height: 1,
            ..entries_area
        };
        frame.render_widget(
            Paragraph::new(Span::styled("No entries. Press n to add one.", theme.dim())),
            area,
        );
    } else {
        let table_rows: Vec<Row> = rows
            .iter()
            .map(|(entry, balance)| {
                let (income, expense) = match entry.kind {
                    Kind::Income => (entry.amount.cents().grouped(), String::new()),
                    Kind::Expense => (String::new(), entry.amount.cents().grouped()),
                };
                columns.row([
                    Line::raw(entry.date.format("%d").to_string()),
                    Line::raw(truncate(entry.description.as_str(), width)),
                    Line::styled(entry.account.to_string(), theme.dim()),
                    Line::raw(income),
                    Line::raw(expense),
                    Line::from(balance_span(theme, *balance)),
                ])
            })
            .collect();
        let table = columns
            .table(table_rows)
            .row_highlight_style(theme.selected());
        frame.render_stateful_widget(table, entries_area, &mut app.table);

        if rows.len() > entries_area.height as usize {
            let mut state =
                ScrollbarState::new(rows.len().saturating_sub(entries_area.height as usize))
                    .position(app.table.offset());
            let scrollbar_area = Rect {
                x: entries_area.right(),
                width: 1,
                ..entries_area
            };
            frame.render_stateful_widget(
                Scrollbar::new(ScrollbarOrientation::VerticalRight)
                    .begin_symbol(None)
                    .end_symbol(None)
                    .style(theme.dim()),
                scrollbar_area,
                &mut state,
            );
        }
    }
    app.page = entries_area.height as usize;

    // Neighbouring months and key hints.
    let Screen::Ledger(view) = &app.screen else {
        return;
    };
    draw_months(frame, padded(months), theme, view);
    frame.render_widget(
        key_hints(
            theme,
            &[
                ("←→", "month"),
                ("c", "account"),
                ("n", "new"),
                ("g", "report"),
                ("t", "transfer"),
                ("a", "accounts"),
                ("?", "help"),
                ("q", "quit"),
            ],
        ),
        padded(keys),
    );
}

/// The line under the title: a notice from the last key, or a warning about stale files.
fn draw_banner(frame: &mut Frame, area: Rect, app: &App, view: &View) {
    let theme = app.theme;
    let text = if let Some(notice) = &app.notice {
        Span::styled(notice.clone(), theme.dim())
    } else if view.stale > 0 {
        Span::styled(
            format!(
                "The derived files are out of date ({}): run `fernico rebuild`.",
                if view.stale == 1 {
                    "1 problem".to_string()
                } else {
                    format!("{} problems", view.stale)
                }
            ),
            theme.warning(),
        )
    } else {
        return;
    };
    frame.render_widget(Paragraph::new(Line::from(text)), area);
}

/// The category report: a tree with one balance per line.
fn draw_report(frame: &mut Frame, area: Rect, app: &mut App) {
    let theme = app.theme;
    let [title, banner, header, rule_top, list, rule_bottom, total, _, months, keys] =
        Layout::vertical([
            Constraint::Length(1),
            Constraint::Length(1),
            Constraint::Length(1),
            Constraint::Length(1),
            Constraint::Fill(1),
            Constraint::Length(1),
            Constraint::Length(1),
            Constraint::Length(1),
            Constraint::Length(1),
            Constraint::Length(1),
        ])
        .areas(area);
    let (Screen::Ledger(view), Some(screen)) = (&app.screen, &app.report) else {
        return;
    };
    let (report, rows) = screen.contents(view);

    frame.render_widget(
        Paragraph::new(Line::from(vec![
            Span::styled("Categories", theme.bold()),
            Span::raw(" · "),
            Span::styled(month_name(view.month), theme.bold()),
            Span::raw(" · "),
            Span::styled(scope_name(view), theme.accent()),
        ])),
        padded(title),
    );
    draw_banner(frame, padded(banner), app, view);

    let amount = rows
        .iter()
        .map(|row| row.balance)
        .chain([report.total()])
        .map(|balance| balance.grouped().len())
        .chain(["Balance".len()])
        .max()
        .unwrap_or(0) as u16;
    let width = area.width.saturating_sub(GUTTER + SPACING + amount) as usize;
    let table = |rows: Vec<Row<'static>>| {
        Table::new(rows, [Constraint::Fill(1), Constraint::Length(amount)])
            .column_spacing(SPACING)
            .highlight_symbol(MARKER)
            .highlight_spacing(HighlightSpacing::Always)
    };
    let line = |label: Line<'static>, balance: Line<'static>| {
        Row::new([Cell::from(label), Cell::from(balance.right_aligned())])
    };
    frame.render_widget(
        table(vec![line(
            Line::styled("Category", theme.accent()),
            Line::styled("Balance", theme.accent()),
        )]),
        header,
    );
    for rule in [rule_top, rule_bottom] {
        frame.render_widget(
            Paragraph::new("─".repeat(padded(rule).width as usize)).style(theme.rule()),
            padded(rule),
        );
    }
    frame.render_widget(
        table(vec![line(
            Line::styled("Total", theme.dim()),
            Line::from(balance_span(theme, report.total())),
        )]),
        total,
    );

    if rows.is_empty() {
        frame.render_widget(
            Paragraph::new(Span::styled("No entries.", theme.dim())),
            padded(list),
        );
    } else {
        let table_rows = rows
            .iter()
            .map(|row| {
                let (marker, style) = match &row.kind {
                    RowKind::Category {
                        key,
                        has_children: true,
                        ..
                    } if screen.is_collapsed(key) => ("▸ ", Default::default()),
                    RowKind::Category {
                        has_children: true, ..
                    } => ("▾ ", Default::default()),
                    RowKind::Category { .. } => ("  ", Default::default()),
                    RowKind::NoSubcategory | RowKind::Uncategorized => ("  ", theme.dim()),
                };
                let label = format!("{}{marker}{}", "  ".repeat(row.depth), row.label());
                line(
                    Line::styled(truncate(&label, width), style),
                    Line::from(balance_span(theme, row.balance)),
                )
            })
            .collect();
        let table = table(table_rows).row_highlight_style(theme.selected());
        if let Some(screen) = &mut app.report {
            frame.render_stateful_widget(table, list, &mut screen.table);
        }
    }
    app.page = list.height as usize;

    let Screen::Ledger(view) = &app.screen else {
        return;
    };
    draw_months(frame, padded(months), theme, view);
    frame.render_widget(
        key_hints(
            theme,
            &[
                ("←→", "month"),
                ("c", "account"),
                ("space", "collapse"),
                ("esc", "back"),
                ("?", "help"),
                ("q", "quit"),
            ],
        ),
        padded(keys),
    );
}

/// The Accounts screen (PRD §8.7), with the balance of each account over all months.
fn draw_accounts(frame: &mut Frame, area: Rect, app: &App) {
    let theme = app.theme;
    let Some(view) = app.view() else { return };
    let [title, banner, header, rule, list, _, keys] = Layout::vertical([
        Constraint::Length(1),
        Constraint::Length(1),
        Constraint::Length(1),
        Constraint::Length(1),
        Constraint::Fill(1),
        Constraint::Length(1),
        Constraint::Length(1),
    ])
    .areas(area);

    frame.render_widget(
        Paragraph::new(Span::styled("Accounts", theme.bold())),
        padded(title),
    );
    draw_banner(frame, padded(banner), app, view);

    let accounts = view.ledger.accounts();
    let balances: Vec<Cents> = accounts
        .iter()
        .map(|account| {
            view.ledger
                .total_balance(&Scope::Account(account.shortcut().clone()))
        })
        .collect();
    let shortcut_width = accounts
        .iter()
        .map(|a| a.shortcut().as_str().len())
        .chain(["Shortcut".len()])
        .max()
        .unwrap_or(0) as u16;
    let balance_width = balances
        .iter()
        .map(|balance| balance.grouped().len())
        .chain(["Balance".len()])
        .max()
        .unwrap_or(0) as u16;
    let widths = [
        Constraint::Length(shortcut_width),
        Constraint::Fill(1),
        Constraint::Length(balance_width),
    ];
    let table = |rows: Vec<Row<'static>>| {
        Table::new(rows, widths)
            .column_spacing(SPACING)
            .highlight_symbol(MARKER)
            .highlight_spacing(HighlightSpacing::Always)
    };
    let header_row = Row::new([
        Cell::from(Line::styled("Shortcut", theme.accent())),
        Cell::from(Line::styled("Description", theme.accent())),
        Cell::from(Line::styled("Balance", theme.accent()).right_aligned()),
    ]);
    frame.render_widget(table(vec![header_row]), header);
    frame.render_widget(
        Paragraph::new("─".repeat(padded(rule).width as usize)).style(theme.rule()),
        padded(rule),
    );

    if accounts.is_empty() {
        frame.render_widget(
            Paragraph::new(Span::styled(
                "No accounts. Press n to add one.",
                theme.dim(),
            )),
            padded(list),
        );
    } else {
        let rows: Vec<Row> = accounts
            .iter()
            .zip(balances)
            .map(|(account, balance)| {
                Row::new([
                    Cell::from(account.shortcut().to_string()),
                    Cell::from(account.description().to_string()),
                    Cell::from(Line::from(balance_span(theme, balance)).right_aligned()),
                ])
            })
            .collect();
        let mut state = ratatui::widgets::TableState::default().with_selected(app.accounts);
        frame.render_stateful_widget(
            table(rows).row_highlight_style(theme.selected()),
            list,
            &mut state,
        );
    }

    frame.render_widget(
        key_hints(
            theme,
            &[
                ("n", "new"),
                ("e", "edit"),
                ("d", "remove"),
                ("esc", "back"),
                ("q", "quit"),
            ],
        ),
        padded(keys),
    );
}

fn key_hints(theme: Theme, keys: &[(&'static str, &'static str)]) -> Paragraph<'static> {
    let mut spans = Vec::new();
    for (index, (key, label)) in keys.iter().enumerate() {
        if index > 0 {
            spans.push(Span::raw("  "));
        }
        spans.push(Span::styled(*key, theme.accent()));
        spans.push(Span::raw(" "));
        spans.push(Span::styled(*label, theme.dim()));
    }
    Paragraph::new(Line::from(spans))
}

/// A rectangle of the given size, centred in `area`.
fn centered(area: Rect, width: u16, height: u16) -> Rect {
    let width = width.min(area.width);
    let height = height.min(area.height);
    Rect {
        x: area.x + (area.width - width) / 2,
        y: area.y + (area.height - height) / 2,
        width,
        height,
    }
}

/// A pop-up frame: dimmed rounded border, the area under it cleared. Returns the inner area.
fn popup(frame: &mut Frame, theme: Theme, title: &'static str, width: u16, height: u16) -> Rect {
    let area = centered(frame.area(), width, height);
    let block = Block::bordered()
        .border_type(BorderType::Rounded)
        .border_style(theme.dim())
        .title(Line::from(vec![
            Span::styled("─", theme.dim()),
            Span::raw(format!(" {title} ")),
        ]));
    let inner = block.inner(area);
    frame.render_widget(Clear, area);
    frame.render_widget(block, area);
    inner
}

fn draw_scope_picker(frame: &mut Frame, app: &App, highlighted: usize) {
    let Some(view) = app.view() else { return };
    let theme = app.theme;
    let names: Vec<String> = view
        .scopes()
        .iter()
        .map(|scope| match scope {
            Scope::General => "General".to_string(),
            Scope::Account(shortcut) => view
                .ledger
                .account(shortcut)
                .map_or_else(|| shortcut.to_string(), |a| a.description().to_string()),
        })
        .collect();
    let longest = names.iter().map(|n| n.chars().count()).max().unwrap_or(0) as u16;
    let width = (longest + 8).max(28);
    let height = names.len() as u16 + 4;
    let inner = popup(frame, theme, "Show", width, height);

    let lines: Vec<Line> = names
        .into_iter()
        .enumerate()
        .map(|(index, name)| {
            if index == highlighted {
                let text = format!("> {name}");
                let padding = (inner.width as usize).saturating_sub(text.chars().count() + 1);
                Line::from(vec![
                    Span::raw(" "),
                    Span::styled(format!("{text}{}", " ".repeat(padding)), theme.selected()),
                ])
            } else {
                Line::raw(format!("   {name}"))
            }
        })
        .collect();
    let list_area = Rect {
        y: inner.y + 1,
        height: inner.height.saturating_sub(2),
        ..inner
    };
    frame.render_widget(Paragraph::new(lines), list_area);
}

fn draw_help(frame: &mut Frame, theme: Theme) {
    const KEYS: [(&str, &str); 17] = [
        ("← →", "previous / next month"),
        ("↑ ↓", "select an entry"),
        ("PgUp PgDn", "move a page"),
        ("Home End", "first / last entry"),
        ("c", "show General or one account"),
        ("n", "new entry"),
        ("e Enter", "edit the selected entry"),
        ("d", "delete the selected entry"),
        ("t", "transfer between accounts"),
        ("a", "accounts"),
        ("g", "category report; Space or Enter collapses a category"),
        ("r", "reload the files from disk"),
        ("?", "show this help"),
        ("q Esc", "quit"),
        (
            "",
            "In forms: Tab and Shift+Tab move, Enter on a button, Esc cancels.",
        ),
        ("", "In an account field, a letter goes to the first match."),
        (
            "",
            "In a category field, → completes and ↑ ↓ go through them.",
        ),
    ];
    let inner = popup(frame, theme, "Keys", 72, KEYS.len() as u16 + 4);
    let lines: Vec<Line> = KEYS
        .iter()
        .map(|(key, label)| {
            if key.is_empty() {
                Line::styled(format!("  {label}"), theme.dim())
            } else {
                Line::from(vec![
                    Span::styled(format!("  {key:<11}"), theme.accent()),
                    Span::raw(*label),
                ])
            }
        })
        .collect();
    let area = Rect {
        y: inner.y + 1,
        height: inner.height.saturating_sub(2),
        ..inner
    };
    frame.render_widget(Paragraph::new(lines), area);
}

/// Splits text into lines of at most `width` characters, at spaces.
fn wrap(text: &str, width: usize) -> Vec<String> {
    let mut lines = Vec::new();
    let mut line = String::new();
    for word in text.split_whitespace() {
        if !line.is_empty() && line.chars().count() + 1 + word.chars().count() > width {
            lines.push(std::mem::take(&mut line));
        }
        if !line.is_empty() {
            line.push(' ');
        }
        line.push_str(word);
    }
    if !line.is_empty() {
        lines.push(line);
    }
    lines
}

/// The buttons of a form or confirmation: the focused one in brackets and highlighted.
fn buttons(theme: Theme, labels: &[(&str, bool)]) -> Line<'static> {
    let mut spans = Vec::new();
    for (index, (label, focused)) in labels.iter().enumerate() {
        if index > 0 {
            spans.push(Span::raw(" "));
        }
        if *focused {
            spans.push(Span::styled(format!("[ {label} ]"), theme.selected()));
        } else {
            spans.push(Span::raw(format!("  {label}  ")));
        }
    }
    spans.push(Span::raw("   "));
    Line::from(spans).right_aligned()
}

const FORM_WIDTH: u16 = 60;
/// Where values start in a form line: two spaces and the label column.
const LABEL_WIDTH: usize = 2 + 13;

/// The Add/Edit, Transfer and account forms (PRD §8.5–§8.7).
fn draw_form(frame: &mut Frame, theme: Theme, form: &Form) {
    let value_width = FORM_WIDTH as usize - 2 - LABEL_WIDTH - 2;
    let error = form
        .error
        .as_ref()
        .map(|(field, message)| (*field, wrap(message, value_width)));
    let error_lines = error.as_ref().map_or(0, |(_, lines)| lines.len());
    let height = form.fields.len() + error_lines + 5;
    let inner = popup(frame, theme, form.title, FORM_WIDTH, height as u16);

    let mut lines = vec![Line::default()];
    let mut cursor = None;
    for (index, field) in form.fields.iter().enumerate() {
        let focused = form.focused_field() == Some(index);
        let label_style = if focused { theme.accent() } else { theme.dim() };
        let mut spans = vec![Span::styled(format!("  {:<13}", field.label), label_style)];
        match &field.input {
            Input::Date(date) => {
                for (part, text) in date.parts().into_iter().enumerate() {
                    if part > 0 {
                        spans.push(Span::raw("-"));
                    }
                    let style = if focused && part == date.part {
                        theme.selected()
                    } else {
                        Default::default()
                    };
                    spans.push(Span::styled(text, style));
                }
            }
            Input::Choice(choice) => {
                let (shortcut, description) = &choice.options[choice.index];
                spans.push(Span::raw(format!("{shortcut} ▾")));
                spans.push(Span::styled(format!("  {description}"), theme.dim()));
            }
            Input::Text(text) => {
                // Scroll sideways to keep the cursor in view.
                let start = text.cursor.saturating_sub(value_width - 1);
                let shown: String = text.text.chars().skip(start).take(value_width).collect();
                spans.push(Span::raw(shown));
                if focused {
                    // This field goes on the next line to be added.
                    cursor = Some((lines.len(), text.cursor - start));
                }
            }
            Input::Category(category) => {
                let text = &category.text;
                let start = text.cursor.saturating_sub(value_width - 1);
                let shown: String = text.text.chars().skip(start).take(value_width).collect();
                let left = value_width - shown.chars().count();
                spans.push(Span::raw(shown));
                if focused {
                    if let Some(completion) = category.completion() {
                        let completion: String = completion.chars().take(left).collect();
                        spans.push(Span::styled(completion, theme.dim()));
                    }
                    cursor = Some((lines.len(), text.cursor - start));
                }
            }
            Input::Kind(kind) => {
                let (expense, income) = match kind {
                    Kind::Expense => ("●", "○"),
                    Kind::Income => ("○", "●"),
                };
                spans.push(Span::raw(format!("{expense} Expense   {income} Income")));
            }
            Input::Fixed(text) => spans.push(Span::styled(text.clone(), theme.dim())),
        }
        lines.push(Line::from(spans));
        if let Some((field, messages)) = &error {
            if *field == index {
                for message in messages {
                    lines.push(Line::from(vec![
                        Span::raw(" ".repeat(LABEL_WIDTH)),
                        Span::styled(message.clone(), theme.warning()),
                    ]));
                }
            }
        }
    }
    lines.push(Line::default());
    let labels: Vec<(&str, bool)> = form
        .buttons
        .iter()
        .map(|button| (button.label(), form.focused_button() == Some(*button)))
        .collect();
    lines.push(buttons(theme, &labels));
    frame.render_widget(Paragraph::new(lines), inner);

    if let Some((line, column)) = cursor {
        frame.set_cursor_position(Position {
            x: inner.x + (LABEL_WIDTH + column) as u16,
            y: inner.y + line as u16,
        });
    }
}

/// A yes/no question before deleting data (PRD §8.8).
fn draw_confirm(frame: &mut Frame, theme: Theme, confirm: &Confirm) {
    let width: u16 = 60;
    let text_width = width as usize - 2 - 4;
    let indent = |text: String, style| Line::from(Span::styled(format!("  {text}"), style));
    let mut lines = vec![Line::default()];
    lines.extend(
        wrap(&confirm.question, text_width)
            .into_iter()
            .map(|line| indent(line, Default::default())),
    );
    if let Some(warning) = &confirm.warning {
        lines.extend(
            wrap(warning, text_width)
                .into_iter()
                .map(|line| indent(line, theme.warning())),
        );
    }
    if let Some(note) = &confirm.note {
        lines.push(Line::default());
        lines.extend(
            wrap(note, text_width)
                .into_iter()
                .map(|line| indent(line, theme.dim())),
        );
    }
    lines.push(Line::default());
    lines.push(buttons(
        theme,
        &[("Yes", confirm.yes), ("No", !confirm.yes)],
    ));
    let inner = popup(frame, theme, confirm.title, width, lines.len() as u16 + 2);
    frame.render_widget(Paragraph::new(lines), inner);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tui::app::tests::*;
    use fernico_core::Ledger;
    use ratatui::style::{Color, Modifier};
    use ratatui::{backend::TestBackend, crossterm::event::KeyCode, Terminal};

    /// Draws the app and returns the screen as text, one string per line.
    pub fn render(app: &mut App, width: u16, height: u16) -> Vec<String> {
        let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
        terminal.draw(|frame| draw(frame, app)).unwrap();
        let buffer = terminal.backend().buffer();
        buffer
            .content()
            .chunks(width as usize)
            .map(|row| row.iter().map(|cell| cell.symbol()).collect::<String>())
            .collect()
    }

    fn blank(lines: usize) -> Vec<String> {
        vec![" ".repeat(80); lines]
    }

    /// The position of the first occurrence of `text` on screen.
    fn find(app: &mut App, text: &str) -> (u16, u16) {
        let lines = render(app, 80, 24);
        for (y, line) in lines.iter().enumerate() {
            if let Some(byte) = line.find(text) {
                return (line[..byte].chars().count() as u16, y as u16);
            }
        }
        panic!("{text:?} is not on screen:\n{}", lines.join("\n"));
    }

    fn cell_style(app: &mut App, x: u16, y: u16) -> ratatui::style::Style {
        let mut terminal = Terminal::new(TestBackend::new(80, 24)).unwrap();
        terminal.draw(|frame| draw(frame, app)).unwrap();
        terminal.backend().buffer()[(x, y)].style()
    }

    #[test]
    fn main_screen_follows_the_mockup() {
        let mut app = app_with(example(), "2026-05-10");
        app.handle(key(KeyCode::Down));
        app.handle(key(KeyCode::Down));
        let mut expected = vec![
            "  May 2026 · General                                   Total balance  4,474.50  "
                .to_string(),
            " ".repeat(80),
            "  Day  Description                       Account    Income   Expense   Balance  "
                .to_string(),
            format!("  {}  ", "─".repeat(76)),
            "       Previous balance                                               1,500.00  "
                .to_string(),
            "  01   Salary                            bank     3,000.00            4,500.00  "
                .to_string(),
            "  03   Transfer to Cash                  bank                 100.00  4,400.00  "
                .to_string(),
            "> 03   Transfer from Main bank account   wallet     100.00            4,500.00  "
                .to_string(),
            "  03   Lunch                             wallet                25.50  4,474.50  "
                .to_string(),
        ];
        expected.extend(blank(10));
        expected.extend([
            format!("  {}  ", "─".repeat(76)),
            "       Current balance                                                4,474.50  "
                .to_string(),
            " ".repeat(80),
            "  ‹ Apr 2026                                                                    "
                .to_string(),
            "  ←→ month  c account  n new  g report  t transfer  a accounts  ? help  q quit  "
                .to_string(),
        ]);
        assert_eq!(render(&mut app, 80, 24), expected);
    }

    #[test]
    fn a_single_account_hides_the_account_column() {
        let mut app = app_with(example(), "2026-05-10");
        app.handle(key(KeyCode::Char('c')));
        app.handle(key(KeyCode::Down));
        app.handle(key(KeyCode::Down));
        app.handle(key(KeyCode::Enter));
        let lines = render(&mut app, 80, 24);
        assert_eq!(
            lines[0],
            "  May 2026 · Cash (wallet)                                Total balance  74.50  "
        );
        assert_eq!(
            lines[2],
            "  Day  Description                                    Income  Expense  Balance  "
        );
        assert_eq!(
            lines[4],
            "       Previous balance                                                   0.00  "
        );
        assert_eq!(
            lines[5],
            "> 03   Transfer from Main bank account                100.00            100.00  "
        );
        assert_eq!(
            lines[6],
            "  03   Lunch                                                    25.50    74.50  "
        );
        assert_eq!(
            lines[20],
            "       Current balance                                                   74.50  "
        );
    }

    #[test]
    fn an_empty_month_says_so() {
        let mut app = app_with(Ledger::new(), "2026-12-21");
        let lines = render(&mut app, 80, 24);
        assert_eq!(
            lines[0],
            "  December 2026 · General                                  Total balance  0.00  "
        );
        assert_eq!(
            lines[4],
            "       Previous balance                                                   0.00  "
        );
        assert_eq!(
            lines[5],
            "       No entries. Press n to add one.                                          "
        );
        assert_eq!(
            lines[20],
            "       Current balance                                                    0.00  "
        );
        // No neighbouring months to go to.
        assert_eq!(lines[22], " ".repeat(80));
    }

    #[test]
    fn month_hints_show_where_you_can_go() {
        let mut ledger = example();
        ledger
            .add_entry(entry("2026-06-01", "bank", "Rent", Kind::Expense, "10.00"))
            .unwrap();
        let mut app = app_with(ledger, "2026-05-10");
        let lines = render(&mut app, 80, 24);
        assert_eq!(
            lines[22],
            "  ‹ Apr 2026                                                        Jun 2026 ›  "
        );
        app.handle(key(KeyCode::Right));
        assert_eq!(
            render(&mut app, 80, 24)[22],
            "  ‹ May 2026                                                                    "
        );
    }

    #[test]
    fn negative_values_are_red_and_the_selection_is_highlighted() {
        let mut ledger = example();
        ledger
            .add_entry(entry(
                "2026-05-04",
                "wallet",
                "Laptop",
                Kind::Expense,
                "900.00",
            ))
            .unwrap();
        let mut app = app_with(ledger, "2026-05-10");
        app.handle(key(KeyCode::Char('c')));
        app.handle(key(KeyCode::Down));
        app.handle(key(KeyCode::Down));
        app.handle(key(KeyCode::Enter));

        let (x, y) = find(&mut app, "-825.50");
        assert_eq!(cell_style(&mut app, x, y).fg, Some(Color::Red));
        let (x, y) = find(&mut app, "Total balance  -825.50");
        assert_eq!(cell_style(&mut app, x + 15, y).fg, Some(Color::Red));
        let (x, y) = find(&mut app, "Transfer from");
        let style = cell_style(&mut app, x, y);
        assert_eq!(style.bg, Some(Color::Gray));
        assert!(style.add_modifier.contains(Modifier::BOLD));

        // Without colours, the selection is reversed and negatives are only marked by the sign.
        app.theme = Theme::new(false);
        let style = cell_style(&mut app, x, y);
        assert_ne!(style.bg, Some(Color::Gray));
        assert!(style.add_modifier.contains(Modifier::REVERSED));
        let (x, y) = find(&mut app, "-825.50");
        assert_ne!(cell_style(&mut app, x, y).fg, Some(Color::Red));
    }

    #[test]
    fn long_months_scroll_with_the_balances_fixed() {
        let mut ledger = example();
        for day in 1..=28 {
            for n in 0..2 {
                let description = format!("Coffee {day}.{n}");
                ledger
                    .add_entry(entry(
                        &format!("2026-06-{day:02}"),
                        "bank",
                        &description,
                        Kind::Expense,
                        "1.00",
                    ))
                    .unwrap();
            }
        }
        let mut app = app_with(ledger, "2026-06-10");
        let lines = render(&mut app, 80, 24);
        assert!(lines[5].starts_with("> 01   Coffee 1.0 "), "{}", lines[5]);
        assert!(lines[4].contains("Previous balance"));
        assert!(lines[20].contains("Current balance"));
        assert!(lines[20].ends_with("4,418.50  "), "{}", lines[20]);

        app.handle(key(KeyCode::End));
        let lines = render(&mut app, 80, 24);
        assert!(
            lines[18].starts_with("> 28   Coffee 28.1 "),
            "{}",
            lines[18]
        );
        assert!(lines[4].contains("Previous balance"));
        assert!(lines[20].contains("Current balance"));
        // A scrollbar in the right margin.
        let scrollbar: String = lines[5..19]
            .iter()
            .map(|line| line.chars().nth(78).unwrap())
            .collect();
        assert!(scrollbar.chars().any(|c| c != ' '), "{scrollbar:?}");
        assert_eq!(app.page, 14);
    }

    #[test]
    fn long_descriptions_are_cut_with_an_ellipsis() {
        let mut ledger = example();
        let long = "A very long description that does not fit in the column at all";
        ledger
            .add_entry(entry("2026-05-20", "bank", long, Kind::Expense, "1.00"))
            .unwrap();
        let mut app = app_with(ledger, "2026-05-10");
        let lines = render(&mut app, 80, 24);
        assert!(
            lines[9].contains("A very long description that do…  bank"),
            "{}",
            lines[9]
        );
        let wide = render(&mut app, 120, 24);
        assert!(wide[9].contains(long), "{}", wide[9]);
    }

    #[test]
    fn the_scope_picker_is_a_small_pop_up() {
        let mut app = app_with(example(), "2026-05-10");
        app.handle(key(KeyCode::Char('c')));
        app.handle(key(KeyCode::Down));
        let lines = render(&mut app, 80, 24);
        let popup: Vec<String> = lines[8..15]
            .iter()
            .map(|line| line.chars().skip(26).take(28).collect())
            .collect();
        assert_eq!(
            popup,
            [
                "╭─ Show ───────────────────╮",
                "│                          │",
                "│   General                │",
                "│ > Main bank account      │",
                "│   Cash                   │",
                "│                          │",
                "╰──────────────────────────╯",
            ]
        );
    }

    #[test]
    fn banners_show_notices_and_stale_files() {
        let mut app = App::new(
            Ok(crate::tui::app::Loaded {
                ledger: example(),
                stale: 3,
            }),
            date("2026-05-10"),
            Theme::new(true),
        );
        let lines = render(&mut app, 80, 24);
        assert_eq!(
            lines[1].trim_end(),
            "  The derived files are out of date (3 problems): run `fernico rebuild`."
        );
        // A notice replaces the warning until the next key.
        app.notice = Some("Something to say.".into());
        assert_eq!(
            render(&mut app, 80, 24)[1].trim_end(),
            "  Something to say."
        );
        app.handle(key(KeyCode::Down));
        assert!(render(&mut app, 80, 24)[1].contains("out of date"));
    }

    #[test]
    fn unreadable_data_shows_the_problems() {
        let mut app = App::new(
            Err(
                "the data files have problems:\n  2026-05.tsv:3: invalid day \"32\" for 2026-05"
                    .into(),
            ),
            date("2026-05-10"),
            Theme::new(true),
        );
        let lines = render(&mut app, 80, 24);
        assert_eq!(lines[0].trim_end(), "  Fernico cannot read the data files");
        assert_eq!(lines[2].trim_end(), "  the data files have problems:");
        assert_eq!(
            lines[3].trim_end(),
            "    2026-05.tsv:3: invalid day \"32\" for 2026-05"
        );
        assert_eq!(lines[23].trim_end(), "  r reload  q quit");
    }

    #[test]
    fn small_terminals_get_a_notice() {
        let mut app = app_with(example(), "2026-05-10");
        let lines = render(&mut app, 79, 24);
        assert!(
            lines[0].starts_with("The terminal is too small: Fernico needs at least 80×24"),
            "{}",
            lines[0]
        );
        let lines = render(&mut app, 80, 23);
        assert!(lines.join(" ").contains("(this one is 80×23)"));
    }

    /// The lines of the screen between two rows, cut to the columns of a centred pop-up.
    fn popup_lines(lines: &[String], rows: std::ops::Range<usize>, width: usize) -> Vec<String> {
        let left = (80 - width) / 2;
        lines[rows]
            .iter()
            .map(|line| line.chars().skip(left).take(width).collect())
            .collect()
    }

    #[test]
    fn the_entry_form_follows_the_mockup() {
        let mut app = app_with(example(), "2026-05-10");
        app.handle(key(KeyCode::Char('n')));
        for _ in 0..2 {
            app.handle(key(KeyCode::Tab));
        }
        for c in "Lunch".chars() {
            app.handle(key(KeyCode::Char(c)));
        }
        let lines = render(&mut app, 80, 24);
        assert_eq!(
            popup_lines(&lines, 6..18, 60),
            [
                "╭─ New entry ──────────────────────────────────────────────╮",
                "│                                                          │",
                "│  Date         2026-05-10                                 │",
                "│  Account      bank ▾  Main bank account                  │",
                "│  Description  Lunch                                      │",
                "│  Category                                                │",
                "│  Tags                                                    │",
                "│  Value                                                   │",
                "│  Type         ● Expense   ○ Income                       │",
                "│                                                          │",
                "│                                       Add     Cancel     │",
                "╰──────────────────────────────────────────────────────────╯",
            ]
        );

        // The terminal cursor is at the end of the description.
        let mut terminal = Terminal::new(TestBackend::new(80, 24)).unwrap();
        terminal.draw(|frame| draw(frame, &mut app)).unwrap();
        terminal
            .backend_mut()
            .assert_cursor_position((10 + 1 + 15 + 5, 10));

        // The focused label is in the accent colour; the focused button is highlighted.
        let (x, y) = find(&mut app, "Description  Lunch");
        assert_eq!(cell_style(&mut app, x, y).fg, Some(Color::LightBlue));
        let (x, y) = find(&mut app, "Tags");
        assert_ne!(cell_style(&mut app, x, y).fg, Some(Color::LightBlue));
        for _ in 0..5 {
            app.handle(key(KeyCode::Tab));
        }
        let lines = render(&mut app, 80, 24);
        assert!(lines[16].contains("[ Add ]   Cancel"), "{}", lines[16]);
        let (x, y) = find(&mut app, "[ Add ]");
        assert_eq!(cell_style(&mut app, x, y).bg, Some(Color::Gray));
    }

    #[test]
    fn form_errors_are_shown_under_the_field() {
        let mut app = app_with(example(), "2026-05-10");
        app.handle(key(KeyCode::Char('n')));
        for _ in 0..7 {
            app.handle(key(KeyCode::Tab));
        }
        app.handle(key(KeyCode::Enter));
        let lines = render(&mut app, 80, 24);
        let (x, y) = find(&mut app, "the description cannot be empty");
        assert_eq!(y, 10, "{}", lines.join("\n"));
        assert_eq!(x, 10 + 1 + 15);
        assert_eq!(cell_style(&mut app, x, y).fg, Some(Color::Red));
        assert!(lines[9].contains("Description"));
        assert!(lines[11].contains("Category"));
    }

    #[test]
    fn long_text_scrolls_to_keep_the_cursor_in_view() {
        let mut app = app_with(example(), "2026-05-10");
        app.handle(key(KeyCode::Char('n')));
        app.handle(key(KeyCode::Tab));
        app.handle(key(KeyCode::Tab));
        let text = "abcdefghijklmnopqrstuvwxyz0123456789ABCDEFGHIJ";
        for c in text.chars() {
            app.handle(key(KeyCode::Char(c)));
        }
        let lines = render(&mut app, 80, 24);
        assert!(
            lines[10].contains("Description  ghijklmnopqrstuvwxyz0123456789ABCDEFGHIJ   │"),
            "{}",
            lines[10]
        );
        assert!(!lines[10].contains("abc"));
        let mut terminal = Terminal::new(TestBackend::new(80, 24)).unwrap();
        terminal.draw(|frame| draw(frame, &mut app)).unwrap();
        terminal
            .backend_mut()
            .assert_cursor_position((10 + 1 + 15 + 40, 10));
    }

    #[test]
    fn the_delete_confirmation_has_no_focused() {
        let mut app = app_with(example(), "2026-05-10");
        app.handle(key(KeyCode::End));
        app.handle(key(KeyCode::Char('d')));
        let lines = render(&mut app, 80, 24);
        assert_eq!(
            popup_lines(&lines, 8..14, 60),
            [
                "╭─ Delete entry ───────────────────────────────────────────╮",
                "│                                                          │",
                "│  Delete \"Lunch\", 25.50 expense on 2026-05-03?            │",
                "│  This cannot be undone.                                  │",
                "│                                                          │",
                "│                                           Yes   [ No ]   │",
            ]
        );
        let (x, y) = find(&mut app, "This cannot be undone.");
        assert_eq!(cell_style(&mut app, x, y).fg, Some(Color::Red));
    }

    #[test]
    fn the_accounts_screen() {
        let mut app = app_with(example(), "2026-05-10");
        app.handle(key(KeyCode::Char('a')));
        app.handle(key(KeyCode::Down));
        let lines = render(&mut app, 80, 24);
        let mut expected = vec![
            "  Accounts                                                                      "
                .to_string(),
            " ".repeat(80),
            "  Shortcut  Description                                                Balance  "
                .to_string(),
            format!("  {}  ", "─".repeat(76)),
            "  bank      Main bank account                                         4,400.00  "
                .to_string(),
            "> wallet    Cash                                                         74.50  "
                .to_string(),
        ];
        expected.extend(blank(17));
        expected.push(
            "  n new  e edit  d remove  esc back  q quit                                     "
                .to_string(),
        );
        assert_eq!(lines, expected);

        app.handle(key(KeyCode::Char('d')));
        let lines = render(&mut app, 80, 24);
        assert_eq!(
            popup_lines(&lines, 7..17, 60),
            [
                "╭─ Remove account ─────────────────────────────────────────╮",
                "│                                                          │",
                "│  Remove \"Cash\" (wallet) and its 2 entries in 1 month?    │",
                "│  All of them will be deleted. This cannot be undone.     │",
                "│                                                          │",
                "│  Transfers to or from other accounts keep their other    │",
                "│  half.                                                   │",
                "│                                                          │",
                "│                                           Yes   [ No ]   │",
                "╰──────────────────────────────────────────────────────────╯",
            ]
        );
    }

    #[test]
    fn the_accounts_screen_adds_up_every_month() {
        let mut ledger = example();
        // After the month being shown.
        ledger
            .add_entry(entry("2026-06-01", "wallet", "Shoes", Kind::Expense, "100"))
            .unwrap();
        let mut app = app_with(ledger, "2026-05-10");
        app.handle(key(KeyCode::Char('a')));
        let (x, y) = find(&mut app, "-25.50");
        assert!(render(&mut app, 80, 24)[y as usize].starts_with("  wallet "));
        assert_eq!(cell_style(&mut app, x, y).fg, Some(Color::Red));
    }

    #[test]
    fn an_empty_accounts_screen_says_what_to_do() {
        let mut app = app_with(Ledger::new(), "2026-05-10");
        app.handle(key(KeyCode::Char('a')));
        let lines = render(&mut app, 80, 24);
        assert_eq!(lines[4].trim_end(), "  No accounts. Press n to add one.");
    }

    #[test]
    fn the_help_lists_every_key() {
        let mut app = app_with(example(), "2026-05-10");
        app.handle(key(KeyCode::Char('?')));
        let lines = render(&mut app, 80, 24);
        let popup = popup_lines(&lines, 1..22, 72);
        assert_eq!(popup[0], format!("╭─ Keys {}╮", "─".repeat(63)));
        for expected in [
            "│  n          new entry",
            "│  e Enter    edit the selected entry",
            "│  d          delete the selected entry",
            "│  t          transfer between accounts",
            "│  a          accounts",
            "│  In forms: Tab and Shift+Tab move, Enter on a button, Esc cancels.",
            "│  In an account field, a letter goes to the first match.",
        ] {
            assert!(
                popup.iter().any(|line| line.starts_with(expected)),
                "{expected:?} is missing:\n{}",
                popup.join("\n")
            );
        }
        assert_eq!(popup[20], format!("╰{}╯", "─".repeat(70)));
    }

    #[test]
    fn the_report_is_a_tree() {
        let mut ledger = example();
        for (category, value) in [
            ("House/Repairs", "40"),
            ("House/Cleaning", "60"),
            ("House", "15"),
        ] {
            let mut entry = entry("2026-05-04", "bank", "Thing", Kind::Expense, value);
            entry.category = Some(category.parse().unwrap());
            ledger.add_entry(entry).unwrap();
        }
        let mut app = app_with(ledger, "2026-05-10");
        app.handle(key(KeyCode::Char('g')));
        let lines = render(&mut app, 80, 24);
        let line = |label: &str, value: &str| {
            let gap = 78 - label.chars().count() - value.len();
            format!("{label}{}{value}  ", " ".repeat(gap))
        };
        assert_eq!(lines[0].trim_end(), "  Categories · May 2026 · General");
        assert_eq!(lines[2], line("  Category", "Balance"));
        assert_eq!(
            lines[4..10],
            [
                line("> ▾ House", "-115.00"),
                line("      Cleaning", "-60.00"),
                line("      Repairs", "-40.00"),
                line("      (no subcategory)", "-15.00"),
                line("    (uncategorized)", "2,974.50"),
                " ".repeat(80),
            ]
        );
        assert_eq!(lines[20], line("  Total", "2,859.50"));
        assert!(lines[22].contains("‹ Apr 2026"));

        app.handle(key(KeyCode::Char(' ')));
        let lines = render(&mut app, 80, 24);
        assert_eq!(lines[4], line("> ▸ House", "-115.00"));
        assert_eq!(lines[5], line("    (uncategorized)", "2,974.50"));
    }

    #[test]
    fn category_suggestions_are_shown_after_the_text() {
        let mut ledger = example();
        let mut tap = entry("2026-05-04", "bank", "Tap", Kind::Expense, "40");
        tap.category = Some("House/Repairs".parse().unwrap());
        ledger.add_entry(tap).unwrap();
        let mut app = app_with(ledger, "2026-05-10");
        app.handle(key(KeyCode::Char('n')));
        for _ in 0..3 {
            app.handle(key(KeyCode::Tab));
        }
        for c in "house/".chars() {
            app.handle(key(KeyCode::Char(c)));
        }
        let (x, y) = find(&mut app, "house/Repairs");
        assert!(cell_style(&mut app, x + 6, y)
            .add_modifier
            .contains(Modifier::DIM));
        app.handle(key(KeyCode::Right));
        find(&mut app, "House/Repairs");
    }
}
