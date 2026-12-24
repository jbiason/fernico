//! Accounts: where money is kept.

use std::{fmt, str::FromStr};

use crate::{validation, ValidationError};

/// The key of an account: 1 to 16 lowercase letters, digits or `_`, starting with a letter.
///
/// Shortcuts are used in file names (`{shortcut}-{year}-{month}.tsv`), so they cannot contain `-`
/// and cannot start with a digit (which could be mistaken for a year). `general` is reserved for
/// the view over all accounts.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct Shortcut(String);

impl Shortcut {
    pub const MAX_LEN: usize = 16;

    pub fn new(value: &str) -> Result<Self, ValidationError> {
        if value == "general" {
            return Err(ValidationError::ReservedShortcut);
        }
        let mut chars = value.chars();
        let valid = value.len() <= Self::MAX_LEN
            && chars.next().is_some_and(|c| c.is_ascii_lowercase())
            && chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_');
        if valid {
            Ok(Self(value.to_string()))
        } else {
            Err(ValidationError::InvalidShortcut(value.to_string()))
        }
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for Shortcut {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.pad(&self.0)
    }
}

impl FromStr for Shortcut {
    type Err = ValidationError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::new(s)
    }
}

/// An account: a shortcut and a description for people to read.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Account {
    shortcut: Shortcut,
    description: String,
    /// Fields after the description, kept as they are. See [`Entry::extra`](crate::Entry::extra).
    extra: String,
}

impl Account {
    pub const MAX_DESCRIPTION: usize = 64;

    pub fn new(shortcut: Shortcut, description: &str) -> Result<Self, ValidationError> {
        let description = Self::validate_description(description)?;
        Ok(Self {
            shortcut,
            description,
            extra: String::new(),
        })
    }

    pub(crate) fn with_extra(mut self, extra: &str) -> Self {
        self.extra = extra.to_string();
        self
    }

    pub(crate) fn extra(&self) -> &str {
        &self.extra
    }

    pub fn shortcut(&self) -> &Shortcut {
        &self.shortcut
    }

    pub fn description(&self) -> &str {
        &self.description
    }

    pub(crate) fn set_description(&mut self, description: &str) -> Result<(), ValidationError> {
        self.description = Self::validate_description(description)?;
        Ok(())
    }

    fn validate_description(description: &str) -> Result<String, ValidationError> {
        validation::text(description, "account description", Self::MAX_DESCRIPTION)
            .map(String::from)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_valid_shortcuts() {
        for value in ["a", "bank", "card_2", "abcdefghijklmnop"] {
            assert!(Shortcut::new(value).is_ok(), "{value:?}");
        }
    }

    #[test]
    fn rejects_invalid_shortcuts() {
        for value in [
            "",
            "2026",
            "_x",
            "Bank",
            "my-bank",
            "bank account",
            "abcdefghijklmnopq",
            "conta_ç",
        ] {
            assert_eq!(
                Shortcut::new(value),
                Err(ValidationError::InvalidShortcut(value.to_string())),
                "{value:?}"
            );
        }
        assert_eq!(
            Shortcut::new("general"),
            Err(ValidationError::ReservedShortcut)
        );
    }

    #[test]
    fn validates_descriptions() {
        let bank = Shortcut::new("bank").unwrap();
        assert_eq!(
            Account::new(bank.clone(), "  Main bank  ")
                .unwrap()
                .description(),
            "Main bank"
        );
        assert!(Account::new(bank.clone(), " ").is_err());
        assert!(Account::new(bank.clone(), "a\tb").is_err());
        assert!(Account::new(bank.clone(), &"x".repeat(65)).is_err());
        assert!(Account::new(bank, &"ç".repeat(64)).is_ok());
    }
}
