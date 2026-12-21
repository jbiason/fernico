//! A calendar month, the unit of Fernico's files.

use std::{fmt, str::FromStr};

use chrono::{Datelike, NaiveDate};

/// Earliest year Fernico accepts, so a year always has four digits in file names.
pub(crate) const MIN_YEAR: i32 = 1000;
/// Latest year Fernico accepts.
pub(crate) const MAX_YEAR: i32 = 9999;

/// A year and month, written as `YYYY-MM`.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct YearMonth {
    year: i32,
    month: u32,
}

/// The text is not a month in the `YYYY-MM` format.
#[derive(thiserror::Error, Debug, Clone, PartialEq, Eq)]
#[error("invalid month {0:?}: expected YYYY-MM")]
pub struct ParseYearMonthError(String);

impl YearMonth {
    /// Creates a month, if the year is between 1000 and 9999 and the month between 1 and 12.
    pub fn new(year: i32, month: u32) -> Option<Self> {
        ((MIN_YEAR..=MAX_YEAR).contains(&year) && (1..=12).contains(&month))
            .then_some(Self { year, month })
    }

    /// The month a date is in.
    pub fn of(date: NaiveDate) -> Self {
        Self {
            year: date.year(),
            month: date.month(),
        }
    }

    pub fn year(self) -> i32 {
        self.year
    }

    pub fn month(self) -> u32 {
        self.month
    }

    /// The following month.
    pub fn next(self) -> Self {
        if self.month == 12 {
            Self {
                year: self.year + 1,
                month: 1,
            }
        } else {
            Self {
                month: self.month + 1,
                ..self
            }
        }
    }

    /// The month before.
    pub fn prev(self) -> Self {
        if self.month == 1 {
            Self {
                year: self.year - 1,
                month: 12,
            }
        } else {
            Self {
                month: self.month - 1,
                ..self
            }
        }
    }

    /// A day of this month, if it exists.
    pub fn date(self, day: u32) -> Option<NaiveDate> {
        NaiveDate::from_ymd_opt(self.year, self.month, day)
    }

    /// The first day of this month.
    pub fn first_day(self) -> NaiveDate {
        self.date(1).expect("every month has a first day")
    }

    /// Every month from this one up to `last`, inclusive. Empty if `last` is before this month.
    pub fn through(self, last: Self) -> impl Iterator<Item = Self> {
        std::iter::successors(Some(self), |month| Some(month.next()))
            .take_while(move |month| *month <= last)
    }
}

impl fmt::Display for YearMonth {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:04}-{:02}", self.year, self.month)
    }
}

impl FromStr for YearMonth {
    type Err = ParseYearMonthError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let error = || ParseYearMonthError(s.to_string());
        let (year, month) = s.split_once('-').ok_or_else(error)?;
        let digits =
            |part: &str, len: usize| part.len() == len && part.bytes().all(|b| b.is_ascii_digit());
        if !digits(year, 4) || !digits(month, 2) {
            return Err(error());
        }
        YearMonth::new(year.parse().unwrap(), month.parse().unwrap()).ok_or_else(error)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ym(s: &str) -> YearMonth {
        s.parse().unwrap()
    }

    #[test]
    fn parses_and_formats() {
        assert_eq!(ym("2026-05").to_string(), "2026-05");
        assert_eq!(ym("1000-01"), YearMonth::new(1000, 1).unwrap());
    }

    #[test]
    fn rejects_malformed_months() {
        for value in [
            "2026-5",
            "26-05",
            "2026-13",
            "2026-00",
            "2026/05",
            "0999-12",
            "2026-05-01",
            "",
        ] {
            assert!(value.parse::<YearMonth>().is_err(), "{value:?}");
        }
    }

    #[test]
    fn moves_across_years() {
        assert_eq!(ym("2026-12").next(), ym("2027-01"));
        assert_eq!(ym("2027-01").prev(), ym("2026-12"));
    }

    #[test]
    fn iterates_ranges() {
        let months: Vec<_> = ym("2026-11")
            .through(ym("2027-02"))
            .map(|m| m.to_string())
            .collect();
        assert_eq!(months, ["2026-11", "2026-12", "2027-01", "2027-02"]);
        assert_eq!(ym("2026-05").through(ym("2026-04")).count(), 0);
    }
}
