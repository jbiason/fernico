//! A numerical representation upon cents instead of floating value.

use std::ops::{Add, Sub};

#[derive(sqlx::Type, Clone, Copy)]
#[sqlx(transparent)]
#[derive(PartialEq, PartialOrd)]
pub struct Cents(i64);

impl Default for Cents {
    fn default() -> Self {
        Self(0)
    }
}

impl Add for Cents {
    type Output = Cents;

    fn add(self, rhs: Self) -> Self::Output {
        let new_value = self.0 + rhs.0;
        Self(new_value)
    }
}

impl Sub for Cents {
    type Output = Cents;

    fn sub(self, rhs: Self) -> Self::Output {
        let new_value = self.0 - rhs.0;
        Self(new_value)
    }
}
