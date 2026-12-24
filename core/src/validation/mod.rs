//! Validation errors shared by the domain types.

use chrono::NaiveDate;

use crate::ParseCentsError;

/// A value given by the user (or read from a file) does not follow Fernico's rules.
#[derive(thiserror::Error, Debug, Clone, PartialEq, Eq)]
pub enum ValidationError {
    #[error(
        "invalid shortcut {0:?}: use 1 to 16 lowercase letters, digits or '_', starting with a letter"
    )]
    InvalidShortcut(String),

    #[error("the shortcut \"general\" is reserved")]
    ReservedShortcut,

    #[error("the {field} cannot be empty")]
    Empty { field: &'static str },

    #[error("the {field} can have at most {max} characters")]
    TooLong { field: &'static str, max: usize },

    #[error("the {field} cannot contain tabs or line breaks")]
    ForbiddenCharacter { field: &'static str },

    #[error("a category cannot have empty levels: use a path such as House/Repairs")]
    EmptyCategoryLevel,

    #[error("{0}")]
    InvalidValue(#[from] ParseCentsError),

    #[error("the value must be greater than zero")]
    NotPositive,

    #[error("the date {0} is outside the supported years (1000 to 9999)")]
    DateOutOfRange(NaiveDate),
}

/// Validates a free-text field and returns it trimmed.
pub(crate) fn text<'a>(
    value: &'a str,
    field: &'static str,
    max: usize,
) -> Result<&'a str, ValidationError> {
    let value = value.trim();
    if value.is_empty() {
        return Err(ValidationError::Empty { field });
    }
    if value.contains(['\t', '\r', '\n']) {
        return Err(ValidationError::ForbiddenCharacter { field });
    }
    if value.chars().count() > max {
        return Err(ValidationError::TooLong { field, max });
    }
    Ok(value)
}
