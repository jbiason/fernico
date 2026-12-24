# Changelog

## Unreleased

- Accounts are always sorted by shortcut, in the TUI, in `account ls` and in
  `accounts.tsv`. An existing `accounts.tsv` is sorted on the next change.
- In the account fields of the TUI forms, typing a letter goes to the first
  account whose shortcut starts with it.

## 0.2.1

- Values in the TUI and in command output have a thousands separator:
  `1,234.50`. Files and typed values are unchanged.

## 0.2.0

A new start: Fernico now keeps its data in plain TSV files instead of SQLite.

- **Data files:**
  - `accounts.tsv` holds the accounts.
  - There is one file per month for all accounts (`2026-05.tsv`), and one per
    account and month (`bank-2026-05.tsv`).
  - Every file starts with the balance carried in from the month before.
  - The month files hold the data; the rest is derived from them and kept up to
    date on every change.
  - Writes are atomic and locked.
- **Commands:**
  - Accounts: `account add`, `ls`, `edit`, `rm`.
  - Entries: `credit` and `debit` (also `income` and `expense`), `transfer`.
  - `import`, for entries of one account spanning many months.
  - `check` and `rebuild`, to find and fix files that went out of step.
- **TUI:**
  - Browse months in General or for a single account, with running balances.
  - Add, edit and delete entries, make transfers and manage accounts.
  - Changes made on disk while the TUI is open are never overwritten.
- The data directory is the current directory, `--data-dir` or
  `FERNICO_DATA_DIR`.

The SQLite version (0.1.0) was never used with real data, so there is nothing to
migrate.
