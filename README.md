# Fernico

A personal finance manager for the terminal that keeps its data in plain TSV
files: one file per month, readable in any text editor or spreadsheet, easy to
keep in git.

```
  May 2026 · General                                   Total balance  4,474.50

  Day  Description                       Account    Income   Expense   Balance
  ────────────────────────────────────────────────────────────────────────────
       Previous balance                                               1,500.00
  01   Salary                            bank     3,000.00            4,500.00
  03   Transfer to Cash                  bank                 100.00  4,400.00
> 03   Transfer from Main bank account   wallet     100.00            4,500.00
  03   Lunch                             wallet                25.50  4,474.50

  ────────────────────────────────────────────────────────────────────────────
       Current balance                                                4,474.50

  ‹ Apr 2026
  ←→ month  c account  n new  g report  t transfer  a accounts  ? help  q quit
```

- **Plain files.** The data is a set of TSV files in one folder. Fernico keeps
  them consistent, but nothing stops you from opening them elsewhere, editing
  them by hand or putting them under version control.
- **A TUI and a CLI.** Browse and change the data in the terminal interface, or
  use the commands from the shell and from scripts.
- **Balances that carry over.** Every file starts with the balance carried in
  from the month before, for all accounts and for each account on its own.
- **Categories.** Give entries a category such as `House/Repairs`, and see the
  balance of each one as a tree.
- **Imports.** Load a list of entries that spans many months, such as the
  payments of a loan, in one go.

## Installing

Each [release on GitHub](https://github.com/jbiason/fernico/releases) after 0.3.1
has a package with a binary for Linux on x86_64. It is static, so it runs on any
distribution. Extract the package and copy `fernico` to a directory in your `PATH`:

```sh
tar -xzf fernico-*-linux-musl.tar.gz
install -D fernico-*-linux-musl/fernico ~/.local/bin/fernico
```

To build it yourself, you need
[Rust](https://www.rust-lang.org/tools/install) 1.89 or later.

```sh
cargo install --git https://codeberg.org/jbiason/Fernico fernico
```

Or, from a clone of the repository:

```sh
cargo install --path cli
```

Either way, cargo installs the `fernico` binary in `~/.cargo/bin`.

## Quick start

Fernico works on the data in the current directory, so start in the folder you
want to keep it in:

```sh
mkdir ~/finances && cd ~/finances
fernico account add bank Main bank account
fernico account add wallet Cash
fernico credit bank 3000 Salary
fernico transfer bank wallet 100
fernico debit wallet 25,50 Lunch at the corner --tags food
fernico
```

The last command, `fernico` on its own, opens the TUI.

To keep the data somewhere else, pass `--data-dir <path>` or set
`FERNICO_DATA_DIR`. The folder is created when the first file is written.

## The TUI

Run `fernico` (or `fernico tui`). It opens on the current month, or on the
latest month with data, showing all accounts together (the **General** view).
The title line shows the total balance: everything ever recorded, including
entries dated in the future.

| Key | Action |
|---|---|
| `←` `→` | Previous / next month, within the months that have files |
| `↑` `↓` `PgUp` `PgDn` `Home` `End` | Select an entry |
| `c` | Show General or a single account |
| `n` | New entry |
| `e` `Enter` | Edit the selected entry |
| `d` | Delete the selected entry (asks first) |
| `t` | Transfer between accounts |
| `a` | Accounts: see the balance of each over all months, and add, edit and remove them |
| `g` | Category report for the month and account being shown |
| `r` | Reload the files from disk |
| `?` | Show every key |
| `q` `Esc` | Quit (`Esc` goes back from the Accounts screen) |

In forms, `Tab` and `Shift+Tab` move between fields, `Enter` on a button runs
it, and `Esc` cancels.
- **Date:** `←` `→` pick the year, month or day, and `↑` `↓` change it (or type
  the digits).
- **Account:** `↑` `↓` choose the account. Typing a letter goes to the first
  account whose shortcut starts with it, if there is one.
- **Category:** existing categories are suggested as you type. `→` accepts the
  suggestion, and `↑` `↓` go through all of them.
- **Type:** `←` `→` or `Space` switch between expense and income.

Values are shown with `,` between thousands (`1,234.50`), but are typed without
it: both `.` and `,` are accepted as the decimal separator. Problems are shown in red
under the field.

A new entry starts with today's date in the current month, or the first day of
the month being shown, and with the account being shown (or the last one used).
Saving an entry in a month that has no file yet creates it, along with any
months in between.

If the files change on disk while the TUI is open, for example through a
`fernico` command, a change to an entry that is no longer the same is refused:
the screen reloads and nothing is overwritten.

The TUI needs a terminal of at least 80×24, and honours
[`NO_COLOR`](https://no-color.org/).

## Commands

```
fernico [--data-dir <path>] [-v...] [<command>]
```

| Command | What it does |
|---|---|
| `account add <shortcut> <description...>` | Add an account |
| `account ls` | List the accounts by shortcut, as `shortcut<TAB>description` |
| `account edit <shortcut> <description...>` | Change an account's description |
| `account rm <shortcut> [--yes]` | Remove an account and all its entries |
| `credit <account> <value> <description...> [--date D] [--tags a,b] [--category C]` | Add an income (alias `income`) |
| `debit <account> <value> <description...> [--date D] [--tags a,b] [--category C]` | Add an expense (alias `expense`) |
| `transfer <from> <to> <value> [--date D]` | Move money between two accounts |
| `import <account> <file> [--dry-run]` | Import entries for one account from a TSV file |
| `report [<period>] [--from M] [--to M] [--account A] [--tsv]` | Show the balance of each category |
| `check` | Check that the files are consistent |
| `rebuild` | Regenerate the derived data from the month files |
| `tui` | Start the TUI, the same as no command |

- **Descriptions** are the remaining words, so quotes are optional:
  `fernico debit wallet 25.50 Lunch at the corner`.
- **Dates** default to today, and are written as `YYYY-MM-DD`.
- **Removing an account** that has entries asks for confirmation. Without a
  terminal to ask on, it refuses unless `--yes` is given, so a script never
  deletes data by accident. The other half of each transfer stays in the other
  account.
- **Logs:** `-v`, `-vv` and `-vvv` log more, to stderr. In the TUI, logs go to
  `$XDG_STATE_HOME/fernico/fernico.log` (usually
  `~/.local/state/fernico/fernico.log`).

`fernico --help` and `fernico <command> --help` describe each command in more
detail.

### Categories

An entry can have one category, written as a path. It also counts in every
parent: an entry in `House/Repairs` is part of `House` too, but has nothing to do
with `Vehicle/Repairs`. Categories don't need to be created: one exists while an
entry uses it. If a category is typed with different case, the existing spelling
is used.

```sh
fernico debit bank 40 New tap --category House/Repairs
fernico report 2026-05
```

```
2026-05 · General
Payments            3,000.00
  Salary            3,000.00
House                -115.00
  Cleaning            -60.00
  Repairs             -40.00
  (no subcategory)    -15.00
(uncategorized)       -25.50
Total               2,859.50
```

- **Balances** are income minus expenses, so spending is negative.
- **The order** is from the largest balance to the smallest, income or expense, at
  each level of the tree. Entries without a category or subcategory come last.
- **`(no subcategory)`** holds the entries placed directly in a category that
  also has subcategories.
- **Transfers** have no category. With all accounts together, their two halves
  cancel out.
- **The period** is a month (`2026-05`), a year (`2026`) or `--from` and `--to`.
  The default is the current month.
- **`--tsv`** prints `category<TAB>balance` lines for spreadsheets, each with only
  the entries directly in that category, so they can be summed.

In the TUI, `g` opens the report. `←` `→` change the month, `c` changes the
account, and `Space` or `Enter` collapses a category.

### Importing

`fernico import` loads a list of entries for one account. The entries can span
many months; each goes to the files of its date, and everything is written in
one go. The file has one entry per line, no header, and fields separated by tabs.
The category can be left out:

```
date<TAB>description<TAB>tags<TAB>income<TAB>expense<TAB>category
```

For example, `loan.tsv`:

```
2027-01-10	Car loan 1/24	loan		350.00
2027-02-10	Car loan 2/24	loan		350.00
```

```sh
fernico import car_loan loan.tsv --dry-run   # show what would change
fernico import car_loan loan.tsv
```

Every line is checked before anything is written. If any line has a problem,
all problems are listed with their line numbers and nothing changes.

### Exit codes

| Code | Meaning |
|---|---|
| 0 | Success |
| 1 | Usage or validation error, or a declined confirmation |
| 2 | Problems in the data files (also what `check` returns when it finds any) |
| 3 | I/O error, or another `fernico` holding the lock for too long |

## The data files

All files live in the data directory, with no subfolders:

```
accounts.tsv          the accounts
2026-04.tsv           the entries of April 2026, for every account
2026-05.tsv
bank-2026-04.tsv      the entries of the bank account in April 2026
bank-2026-05.tsv
wallet-2026-05.tsv
```

**The month files hold the data.** The account files, and the first line of
every file (the Previous balance), are derived from them. Fernico rewrites the
derived data on every change, and `fernico rebuild` regenerates it at any time.
So editing by hand means editing `accounts.tsv` and the month files, then
running `fernico rebuild`. `fernico check` reports anything that doesn't add up.

### Encoding

- UTF-8, with LF line endings and a newline after the last line.
- Fields are separated by a single tab. There are no header rows.
- There is no quoting or escaping: text fields cannot contain tabs or line
  breaks.
- Every line is written with all its fields, so empty trailing fields still
  have their tabs. The exception is the category, which is left out along with
  its tab when there is none. When reading, missing trailing fields count as
  empty and blank lines are ignored.
- Fields after the known ones, written by a newer version, are ignored. They stay
  in the files when Fernico rewrites them.
- Values are written with two decimals, `.` as the separator, and no thousands
  separator or currency symbol: `1234.50`. They are never negative; the column
  they are in gives the direction.

### `accounts.tsv`

```
shortcut<TAB>description
```

```
bank	Main bank account
wallet	Cash
```

- One account per line, sorted by shortcut. This is also the order they are
  shown in. Lines in another order are accepted, and sorted on the next change.
- **Shortcut:** 1 to 16 characters: lowercase letters, digits and `_`, starting
  with a letter. `general` is reserved. Shortcuts are used in file names and
  entries, so they never change.
- **Description:** 1 to 64 characters.

### Month files: `YYYY-MM.tsv`

```
day<TAB>account<TAB>description<TAB>tags<TAB>income<TAB>expense<TAB>category
```

| Field | Rules |
|---|---|
| `day` | Two digits, valid for the month: `01` to `31` |
| `account` | The shortcut of an account in `accounts.tsv` |
| `description` | 1 to 128 characters |
| `tags` | Comma-separated, possibly empty. Each tag is trimmed; empty and repeated tags are dropped; case is kept. |
| `income` | The value if the entry is an income, otherwise empty |
| `expense` | The value if the entry is an expense, otherwise empty |
| `category` | Optional: a path with levels separated by `/`, up to 128 characters. No level can be empty. |

Exactly one of `income` and `expense` has a value, greater than zero. Entries
are sorted by day. Entries on the same day keep the order they were added in.

**The first line is the Previous balance**, the balance carried in from the
month before:

```
<TAB><TAB>Previous balance<TAB><TAB>income<TAB>expense
```

- **Positive balance:** it goes in `income`, and `expense` is empty.
- **Negative balance:** its absolute value goes in `expense`, and `income` is
  empty.
- **Zero:** both are written as `0.00`.

Read back, the balance is always `income − expense`. The first month has a
Previous balance of 0.

### Account files: `shortcut-YYYY-MM.tsv`

The same format as a month file, Previous balance included. An account file
holds only that account's entries, in the same order as in the month file, and
its Previous balance is that account's balance.

### Rules that always hold

- **No missing months:** there is a month file for every month between the first
  and the last one.
- **Account files:**
  - **Start:** an account's files start with the month of its first entry. That
    first file's Previous balance is 0.
  - **End:** they continue to the last month, with no gaps. An account with no
    entries has no files.
- **Balances chain:** each Previous balance is the closing balance of the month
  before, for all accounts in month files and for the account in account files.
- **Account files match:** each account file has exactly that account's entries
  from the month file.
- **Known accounts:** every entry's account is in `accounts.tsv`.

Months are never deleted when entries are, so the range stays without gaps.
Removing an account is the only change that deletes files: its account files go,
along with its entries in the month files.

### Example

Suppose April 2026 closed with 1500.00 in `bank`, and `wallet` had never been
used. In May there is a salary, a transfer of 100.00 from `bank` to `wallet`,
and a lunch paid in cash.

`2026-05.tsv`:

```
		Previous balance		1500.00	
01	bank	Salary	work	3000.00	
03	bank	Transfer to Cash			100.00
03	wallet	Transfer from Main bank account		100.00	
03	wallet	Lunch	food		25.50
```

`bank-2026-05.tsv`:

```
		Previous balance		1500.00	
01	bank	Salary	work	3000.00	
03	bank	Transfer to Cash			100.00
```

`wallet-2026-05.tsv`, started by its first entry, the transfer:

```
		Previous balance		0.00	0.00
03	wallet	Transfer from Main bank account		100.00	
03	wallet	Lunch	food		25.50
```

June would then start with a Previous balance of 4474.50 in `2026-06.tsv` and of
74.50 in `wallet-2026-06.tsv`.

**Transfers** are two ordinary entries: an expense `Transfer to <description>`
in the first account and an income `Transfer from <description>` in the second.
After they are created they are independent, so editing or deleting one leaves
the other as it is.

### Writes

- Every change takes a lock (`.fernico.lock` in the data directory), so the TUI
  and the commands never write at the same time.
- Each file is written to a temporary file and renamed over the old one.
- The month files are written first, so an interrupted write leaves at most the
  derived data out of date. `fernico rebuild` fixes that.
- Only files whose content changed are rewritten.

## Development

The workspace has two packages:

- **`core`** (`fernico-core`): the data types, the TSV format, the ledger engine
  that keeps the files consistent, `check`, `rebuild` and import.
- **`cli`** (`fernico`): the binary, with the commands and the TUI
  ([ratatui](https://ratatui.rs)).

```sh
cargo test --workspace
cargo clippy --workspace --all-targets
cargo build --release
```

## License

[GNU Affero General Public License](LICENSE), version 3 or (at your option) any
later version.
