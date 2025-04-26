//! Common elements for balances.

use crate::{index::Index, Balance, Cents, Connection};

#[derive(Debug)]
pub struct Balancing<I: Index> {
    index: I,
    balance: Balance,
}

impl<I: Index> Balancing<I> {
    pub async fn new(index: I, conn: &Connection) -> Self {
        if let Some(balance) = index.get(conn).await {
            Self { index, balance }
        } else {
            if let Some((prev_index, prev_balance)) = index.prev(conn).await {
                // prev_index: 2025-01-01
                // here: 2025-04-01
                // 1. Advance prev
                // 2. Update balance.previous
                // 3. advance till date >= here
                let (mut idx_walker, balance) = prev_index.advance(conn).await;
                while idx_walker < index {
                    let (next, _) = idx_walker.advance(conn).await;
                    let mut new = Balancing {
                        index: idx_walker,
                        balance: prev_balance.clone(),
                    };
                    new.balance.prev_credit(balance.prev_credit);
                    new.balance.prev_debit(balance.prev_debit);
                    new.save(conn).await;

                    idx_walker = next;
                }

                Self {
                    index,
                    balance: prev_balance,
                }
            } else {
                // This is the very first balance.
                Self {
                    index,
                    balance: Balance::empty(),
                }
            }
        }
    }

    pub async fn save(&self, conn: &Connection) {
        self.index.save(&self.balance, conn).await;
    }

    pub fn credit(&mut self, credit: &Cents) {
        self.balance.credit(credit);
    }

    pub fn debit(&mut self, debit: &Cents) {
        self.balance.debit(debit);
    }

    async fn reconcile(&self, conn: &Connection) {
        let mut credit = self.balance.prev_credit + self.balance.credit;
        let mut debit = self.balance.prev_debit + self.balance.debit;

        let (mut idx_walker, mut balance) = self.index.advance(conn).await;
        // Dirty trick: When advancing, if there is no entry, it will produce an empty balance,
        // including the previous values; but, if a value exists, previous will always (well, most
        // of) time not being zero.
        while balance.prev_credit + balance.prev_debit > Cents::empty() {
            (credit, debit) = if credit > debit {
                (credit - debit, Cents::empty())
            } else {
                (Cents::empty(), debit - credit)
            };

            balance.prev_credit(credit);
            balance.prev_debit(debit);

            credit = credit + balance.credit;
            debit = debit + balance.debit;

            let (next_idx, next_balance) = idx_walker.advance(conn).await;

            let update = Balancing {
                index: idx_walker,
                balance: next_balance.clone(),
            };
            update.save(conn).await;

            idx_walker = next_idx;
            balance = next_balance;
        }
    }
}
