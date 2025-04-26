use sqlx::{sqlite::SqliteRow, Row};

use crate::Cents;

#[derive(Clone, Debug)]
pub struct Balance {
    pub prev_credit: Cents,
    pub prev_debit: Cents,
    pub credit: Cents,
    pub debit: Cents,
}

impl From<SqliteRow> for Balance {
    fn from(row: SqliteRow) -> Self {
        let previous_credit = row.try_get::<i64, &str>("previous_credit").unwrap();
        let previous_debit = row.try_get::<i64, &str>("previous_debit").unwrap();
        let credit = row.try_get::<i64, &str>("credit").unwrap();
        let debit = row.try_get::<i64, &str>("debit").unwrap();

        Self {
            prev_credit: previous_credit.into(),
            prev_debit: previous_debit.into(),
            credit: credit.into(),
            debit: debit.into(),
        }
    }
}

impl Balance {
    /// Create a new, empty balance.
    pub fn empty() -> Self {
        Self {
            prev_credit: Cents::empty(),
            prev_debit: Cents::empty(),
            credit: Cents::empty(),
            debit: Cents::empty(),
        }
    }

    /// Increase the current balance adding to the credit.
    pub fn credit(&mut self, credit: &Cents) {
        let new_credit = self.credit + *credit;
        let new_debit = self.debit;

        tracing::debug!(?self, ?new_credit, ?new_debit);

        self.update(new_credit, new_debit);
    }

    /// Increase the current balance adding to the debit.
    pub fn debit(&mut self, debit: &Cents) {
        let new_credit = self.credit;
        let new_debit = self.debit + *debit;

        tracing::debug!(?self, ?new_credit, ?new_debit);

        self.update(new_credit, new_debit);
    }

    /// Update the current values. Makes sure that one side of the values (credit or debit) goes to
    /// 0 if it gets higher than the other.
    fn update(&mut self, new_credit: Cents, new_debit: Cents) {
        if new_credit > new_debit {
            self.credit = new_credit - new_debit;
            self.debit = Cents::empty();
        } else {
            self.credit = Cents::empty();
            self.debit = new_debit - new_credit;
        }
        tracing::debug!(?self);
    }

    /// Update the previous credit.
    pub fn prev_credit(&mut self, credit: Cents) {
        self.prev_credit = credit;
    }

    /// Update the previous debit.
    pub fn prev_debit(&mut self, debit: Cents) {
        self.prev_debit = debit;
    }
}
