//! Generic structure to hold the credit and debit values.

use super::cents::Cents;

#[derive(sqlx::FromRow, Debug)]
pub struct Balancing {
    pub credit: Cents,
    pub debit: Cents,
}

impl Balancing {
    /// Create a new balance with the specified values.
    pub fn new(credit: Cents, debit: Cents) -> Self {
        Self { credit, debit }
    }

    /// Create a balance with all values zeroed.
    pub fn empty() -> Self {
        Self {
            credit: Cents::empty(),
            debit: Cents::empty(),
        }
    }

    /// Update the values adding some credit.
    pub fn credit(&mut self, credit: &Cents) {
        let new_credit = self.credit + *credit;
        let new_debit = self.debit;
        self.update(new_credit, new_debit);
    }

    /// Update the values adding some debit.
    pub fn debit(&mut self, debit: &Cents) {
        let new_credit = self.credit;
        let new_debit = self.debit + *debit;
        self.update(new_credit, new_debit);
    }

    fn update(&mut self, new_credit: Cents, new_debit: Cents) {
        if new_credit > new_debit {
            self.credit = new_credit - new_debit;
            self.debit = Cents::empty();
        } else {
            self.credit = Cents::empty();
            self.debit = new_debit - new_credit;
        }
    }
}
