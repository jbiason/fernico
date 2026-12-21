//! Drawing the TUI (PRD §8.2, §8.3, §8.8): borderless, one accent colour, dimmed secondary text.

use fernico_core::{Cents, Entry, Kind, Scope, YearMonth};
use ratatui::{
    layout::{Constraint, Layout, Rect},
    text::{Line, Span},
    widgets::{
        Block, BorderType, Cell, Clear, HighlightSpacing, Paragraph, Row, Scrollbar,
        ScrollbarOrientation, ScrollbarState, Table, Wrap,
    },
    Frame,
};

use super::app::{App, Popup, Screen, View};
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
        Screen::Ledger(_) => draw_ledger(frame, area, app),
    }

    match app.popup.clone() {
        Some(Popup::Scope(highlighted)) => draw_scope_picker(frame, app, highlighted),
        Some(Popup::Help) => draw_help(frame, theme),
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
    Span::styled(value.to_string(), style)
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
            .map(|value| value.to_string().len() as u16)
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
    let scope_name = match &view.scope {
        Scope::General => "General".to_string(),
        Scope::Account(shortcut) => {
            let description = view
                .ledger
                .account(shortcut)
                .map(|account| account.description())
                .unwrap_or_default();
            format!("{description} ({shortcut})")
        }
    };
    frame.render_widget(
        Paragraph::new(Line::from(vec![
            Span::styled(month_name(view.month), theme.bold()),
            Span::raw(" · "),
            Span::styled(scope_name, theme.accent()),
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

    // Notice or warning banner.
    let banner_text = if let Some(notice) = &app.notice {
        Some(Span::styled(notice.clone(), theme.dim()))
    } else if view.stale > 0 {
        Some(Span::styled(
            format!(
                "The derived files are out of date ({}): run `fernico rebuild`.",
                if view.stale == 1 {
                    "1 problem".to_string()
                } else {
                    format!("{} problems", view.stale)
                }
            ),
            theme.warning(),
        ))
    } else {
        None
    };
    if let Some(text) = banner_text {
        frame.render_widget(Paragraph::new(Line::from(text)), padded(banner));
    }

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
            Paragraph::new(Span::styled("No entries.", theme.dim())),
            area,
        );
    } else {
        let table_rows: Vec<Row> = rows
            .iter()
            .map(|(entry, balance)| {
                let (income, expense) = match entry.kind {
                    Kind::Income => (entry.amount.to_string(), String::new()),
                    Kind::Expense => (String::new(), entry.amount.to_string()),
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
    if let Some(month) = view.previous_month() {
        frame.render_widget(
            Paragraph::new(Span::styled(
                format!("‹ {}", short_month_name(month)),
                theme.dim(),
            )),
            padded(months),
        );
    }
    if let Some(month) = view.next_month() {
        frame.render_widget(
            Paragraph::new(Span::styled(
                format!("{} ›", short_month_name(month)),
                theme.dim(),
            ))
            .right_aligned(),
            padded(months),
        );
    }
    frame.render_widget(
        key_hints(
            theme,
            &[
                ("←→", "month"),
                ("↑↓", "select"),
                ("c", "account"),
                ("r", "reload"),
                ("?", "help"),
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
    const KEYS: [(&str, &str); 9] = [
        ("← →", "previous / next month"),
        ("↑ ↓", "select an entry"),
        ("PgUp PgDn", "move a page"),
        ("Home End", "first / last entry"),
        ("c", "show General or one account"),
        ("r", "reload the files from disk"),
        ("?", "show this help"),
        ("q Esc", "quit"),
        ("", "Adding and editing entries comes in a later version."),
    ];
    let inner = popup(frame, theme, "Keys", 60, KEYS.len() as u16 + 4);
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
            "  May 2026 · General                                    Total balance  4474.50  "
                .to_string(),
            " ".repeat(80),
            "  Day  Description                          Account   Income  Expense  Balance  "
                .to_string(),
            format!("  {}  ", "─".repeat(76)),
            "       Previous balance                                                1500.00  "
                .to_string(),
            "  01   Salary                               bank     3000.00           4500.00  "
                .to_string(),
            "  03   Transfer to Cash                     bank               100.00  4400.00  "
                .to_string(),
            "> 03   Transfer from Main bank account      wallet    100.00           4500.00  "
                .to_string(),
            "  03   Lunch                                wallet              25.50  4474.50  "
                .to_string(),
        ];
        expected.extend(blank(10));
        expected.extend([
            format!("  {}  ", "─".repeat(76)),
            "       Current balance                                                 4474.50  "
                .to_string(),
            " ".repeat(80),
            "  ‹ Apr 2026                                                                    "
                .to_string(),
            "  ←→ month  ↑↓ select  c account  r reload  ? help  q quit                      "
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
            "       No entries.                                                              "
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
        assert!(lines[20].ends_with("4418.50  "), "{}", lines[20]);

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
            lines[9].contains("A very long description that does …  bank"),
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
        app.handle(key(KeyCode::Char('n')));
        assert!(render(&mut app, 80, 24)[1].contains("not available yet"));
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
}
