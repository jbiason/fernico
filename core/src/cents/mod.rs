//! A numerical representation upon cents instead of floating value.

use std::{
    ops::{Add, Sub},
    str::FromStr,
};

#[derive(sqlx::Type, Clone, Copy, PartialEq, PartialOrd, Debug)]
#[sqlx(transparent)]
pub struct Cents(i64);

impl Cents {
    /// Create a new value with an empty result (zero).
    pub fn empty() -> Self {
        Self(0)
    }

    /// Check if the value is empty (zero).
    pub fn is_empty(&self) -> bool {
        self.0 == 0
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

impl FromStr for Cents {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let mut frags = s.split('.');
        let significant = frags.next().ok_or(String::from("Empty"))?;
        let decimal = frags.next().unwrap_or("00");

        let actual = format!("{}{:2<0}", significant, decimal);
        let parsed = actual.parse::<i64>().or(Err(String::from("Invalid")))?;
        Ok(Cents(parsed))
    }
}

impl From<i64> for Cents {
    fn from(value: i64) -> Self {
        Self(value)
    }
}

