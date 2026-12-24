//! Entries: income and expense events.

use std::{fmt, str::FromStr};

use chrono::NaiveDate;

use crate::{validation, Category, Cents, Shortcut, ValidationError, YearMonth};

/// The description of an entry: 1 to 128 characters, without tabs or line breaks.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Description(String);

impl Description {
    pub const MAX_LEN: usize = 128;

    pub fn new(value: &str) -> Result<Self, ValidationError> {
        validation::text(value, "description", Self::MAX_LEN).map(|v| Self(v.to_string()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for Description {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.pad(&self.0)
    }
}

/// The tags of an entry, as written in the files: comma-separated, trimmed, without empty tags or
/// duplicates. Case is kept.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Tags(Vec<String>);

impl Tags {
    pub fn empty() -> Self {
        Self::default()
    }

    /// Parses and normalises a comma-separated list of tags.
    pub fn parse(value: &str) -> Result<Self, ValidationError> {
        if value.contains(['\t', '\r', '\n']) {
            return Err(ValidationError::ForbiddenCharacter { field: "tags" });
        }
        let mut tags: Vec<String> = Vec::new();
        for tag in value.split(',').map(str::trim).filter(|t| !t.is_empty()) {
            if !tags.iter().any(|t| t == tag) {
                tags.push(tag.to_string());
            }
        }
        Ok(Self(tags))
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn iter(&self) -> impl Iterator<Item = &str> {
        self.0.iter().map(String::as_str)
    }
}

impl fmt::Display for Tags {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0.join(","))
    }
}

/// The value of an entry: always greater than zero. Whether it adds or subtracts is given by
/// [`Kind`].
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct Amount(Cents);

impl Amount {
    pub fn new(value: Cents) -> Result<Self, ValidationError> {
        if value > Cents::empty() {
            Ok(Self(value))
        } else {
            Err(ValidationError::NotPositive)
        }
    }

    pub fn cents(self) -> Cents {
        self.0
    }
}

impl fmt::Display for Amount {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

impl FromStr for Amount {
    type Err = ValidationError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::new(s.parse()?)
    }
}

/// Whether an entry is money coming in or going out.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Kind {
    Income,
    Expense,
}

/// A single income or expense.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Entry {
    pub date: NaiveDate,
    pub account: Shortcut,
    pub description: Description,
    pub tags: Tags,
    pub kind: Kind,
    pub amount: Amount,
    pub category: Option<Category>,
    /// Fields after the ones Fernico knows, as they are in the file: written by a newer version,
    /// ignored here, and kept when the file is rewritten. Empty for new entries.
    pub extra: String,
}

impl Entry {
    /// The effect of the entry on a balance: positive for income, negative for expenses.
    pub fn signed(&self) -> Cents {
        match self.kind {
            Kind::Income => self.amount.cents(),
            Kind::Expense => -self.amount.cents(),
        }
    }

    /// The month the entry is in.
    pub fn month(&self) -> YearMonth {
        YearMonth::of(self.date)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalises_tags() {
        let tags = Tags::parse(" food, work,,food , Food ").unwrap();
        assert_eq!(tags.to_string(), "food,work,Food");
        assert!(Tags::parse("").unwrap().is_empty());
        assert!(Tags::parse(" , ").unwrap().is_empty());
        assert!(Tags::parse("a\tb").is_err());
    }

    #[test]
    fn amounts_are_positive() {
        assert_eq!(
            "25.50".parse::<Amount>().unwrap().cents(),
            Cents::from(2550)
        );
        assert_eq!("0".parse::<Amount>(), Err(ValidationError::NotPositive));
        assert!(matches!(
            "x".parse::<Amount>(),
            Err(ValidationError::InvalidValue(_))
        ));
    }

    #[test]
    fn descriptions_are_validated() {
        assert_eq!(Description::new(" Lunch ").unwrap().as_str(), "Lunch");
        assert!(Description::new("").is_err());
        assert!(Description::new("a\nb").is_err());
        assert!(Description::new(&"x".repeat(129)).is_err());
    }
}
