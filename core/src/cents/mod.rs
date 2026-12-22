//! A numerical representation upon cents instead of floating value.

use std::{
    fmt,
    iter::Sum,
    ops::{Add, AddAssign, Neg, Sub, SubAssign},
    str::FromStr,
};

/// A monetary value, stored as an integer number of cents.
///
/// Values can be negative (e.g. a negative balance), but [`FromStr`] only accepts non-negative
/// input: in Fernico files and user input, the direction of a value is given by the column or
/// field it is in, never by a sign.
#[derive(Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct Cents(i64);

/// Reasons a text cannot be parsed as [`Cents`].
#[derive(thiserror::Error, Debug, Clone, PartialEq, Eq)]
pub enum ParseCentsError {
    #[error("the value is empty")]
    Empty,

    #[error("the value cannot be negative")]
    Negative,

    #[error("the value has more than two decimal places")]
    TooManyDecimals,

    #[error("the value is not a valid number")]
    Invalid,

    #[error("the value is too large")]
    Overflow,
}

impl Cents {
    /// Create a new value with an empty result (zero).
    pub fn empty() -> Self {
        Self(0)
    }

    /// Check if the value is empty (zero).
    pub fn is_empty(&self) -> bool {
        self.0 == 0
    }

    /// Check if the value is below zero.
    pub fn is_negative(&self) -> bool {
        self.0 < 0
    }

    /// The value as a number of cents.
    pub fn as_cents(&self) -> i64 {
        self.0
    }

    /// The absolute value.
    pub fn abs(&self) -> Self {
        Self(self.0.abs())
    }

    /// The value as shown to people, with `,` between thousands: `1,234.50`.
    ///
    /// This is for display only: files and editable fields use [`Display`](fmt::Display), as
    /// [`FromStr`] does not accept thousands separators.
    pub fn grouped(&self) -> String {
        let plain = self.to_string();
        let (integer, decimals) = plain.split_at(plain.len() - 3);
        let (sign, digits) = match integer.strip_prefix('-') {
            Some(digits) => ("-", digits),
            None => ("", integer),
        };

        let mut text = String::from(sign);
        for (index, digit) in digits.chars().enumerate() {
            if index > 0 && (digits.len() - index).is_multiple_of(3) {
                text.push(',');
            }
            text.push(digit);
        }
        text + decimals
    }
}

impl Add for Cents {
    type Output = Cents;

    fn add(self, rhs: Self) -> Self::Output {
        Self(self.0 + rhs.0)
    }
}

impl AddAssign for Cents {
    fn add_assign(&mut self, rhs: Self) {
        self.0 += rhs.0;
    }
}

impl Sub for Cents {
    type Output = Cents;

    fn sub(self, rhs: Self) -> Self::Output {
        Self(self.0 - rhs.0)
    }
}

impl SubAssign for Cents {
    fn sub_assign(&mut self, rhs: Self) {
        self.0 -= rhs.0;
    }
}

impl Neg for Cents {
    type Output = Cents;

    fn neg(self) -> Self::Output {
        Self(-self.0)
    }
}

impl Sum for Cents {
    fn sum<I: Iterator<Item = Self>>(iter: I) -> Self {
        iter.fold(Cents::empty(), Add::add)
    }
}

impl<'a> Sum<&'a Cents> for Cents {
    fn sum<I: Iterator<Item = &'a Cents>>(iter: I) -> Self {
        iter.copied().sum()
    }
}

/// Parses a non-negative decimal with at most two decimal places.
///
/// Both `.` and `,` are accepted as the decimal separator: `123`, `123.4`, `123,45`. There must be
/// digits on both sides of the separator, and no sign, spaces or thousands separators.
impl FromStr for Cents {
    type Err = ParseCentsError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        if s.is_empty() {
            return Err(ParseCentsError::Empty);
        }
        if s.starts_with('-') {
            return Err(ParseCentsError::Negative);
        }

        let (integer, decimal) = match s.find(['.', ',']) {
            Some(pos) => (&s[..pos], Some(&s[pos + 1..])),
            None => (s, None),
        };

        let all_digits = |part: &str| !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit());

        if !all_digits(integer) {
            return Err(ParseCentsError::Invalid);
        }

        let fraction = match decimal {
            None => 0,
            Some(decimal) if !all_digits(decimal) => return Err(ParseCentsError::Invalid),
            Some(decimal) if decimal.len() > 2 => return Err(ParseCentsError::TooManyDecimals),
            // A single decimal digit means tenths: "1.5" is 150 cents.
            Some(decimal) if decimal.len() == 1 => decimal.parse::<i64>().unwrap() * 10,
            Some(decimal) => decimal.parse::<i64>().unwrap(),
        };

        integer
            .parse::<i64>()
            .ok()
            .and_then(|units| units.checked_mul(100))
            .and_then(|cents| cents.checked_add(fraction))
            .map(Cents)
            .ok_or(ParseCentsError::Overflow)
    }
}

/// Formats the value with exactly two decimal places, `.` as the separator, and a leading `-` if
/// it is negative: `1234.50`, `-0.05`.
impl fmt::Display for Cents {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let sign = if self.0 < 0 { "-" } else { "" };
        let abs = self.0.unsigned_abs();
        let text = format!("{sign}{}.{:02}", abs / 100, abs % 100);
        f.pad(&text)
    }
}

impl From<i64> for Cents {
    fn from(value: i64) -> Self {
        Self(value)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(s: &str) -> Result<i64, ParseCentsError> {
        s.parse::<Cents>().map(|c| c.as_cents())
    }

    #[test]
    fn parses_integers() {
        assert_eq!(parse("0"), Ok(0));
        assert_eq!(parse("7"), Ok(700));
        assert_eq!(parse("1234"), Ok(123400));
    }

    #[test]
    fn parses_one_decimal_as_tenths() {
        assert_eq!(parse("1.5"), Ok(150));
        assert_eq!(parse("0.5"), Ok(50));
    }

    #[test]
    fn parses_two_decimals() {
        assert_eq!(parse("1.05"), Ok(105));
        assert_eq!(parse("1234.50"), Ok(123450));
        assert_eq!(parse("0.00"), Ok(0));
    }

    #[test]
    fn accepts_comma_as_separator() {
        assert_eq!(parse("25,50"), Ok(2550));
        assert_eq!(parse("3,5"), Ok(350));
    }

    #[test]
    fn rejects_empty() {
        assert_eq!(parse(""), Err(ParseCentsError::Empty));
    }

    #[test]
    fn rejects_negative() {
        assert_eq!(parse("-1.00"), Err(ParseCentsError::Negative));
    }

    #[test]
    fn rejects_too_many_decimals() {
        assert_eq!(parse("1.234"), Err(ParseCentsError::TooManyDecimals));
    }

    #[test]
    fn rejects_malformed_values() {
        for value in [
            "abc", "1.2.3", "1,2.3", ".5", "5.", ",", "+1", " 1", "1 ", "1 000", "1_000", "1e3",
            "1.-5", "1.+5",
        ] {
            assert_eq!(parse(value), Err(ParseCentsError::Invalid), "{value:?}");
        }
    }

    #[test]
    fn rejects_overflow() {
        assert_eq!(parse("92233720368547759"), Err(ParseCentsError::Overflow));
        assert_eq!(
            parse("99999999999999999999"),
            Err(ParseCentsError::Overflow)
        );
    }

    #[test]
    fn formats_with_two_decimals() {
        assert_eq!(Cents::from(0).to_string(), "0.00");
        assert_eq!(Cents::from(5).to_string(), "0.05");
        assert_eq!(Cents::from(150).to_string(), "1.50");
        assert_eq!(Cents::from(123450).to_string(), "1234.50");
    }

    #[test]
    fn formats_negative_values() {
        assert_eq!(Cents::from(-5).to_string(), "-0.05");
        assert_eq!(Cents::from(-123450).to_string(), "-1234.50");
        assert_eq!(Cents::from(i64::MIN).to_string(), "-92233720368547758.08");
    }

    #[test]
    fn groups_thousands() {
        for (cents, expected) in [
            (0, "0.00"),
            (99_999, "999.99"),
            (100_000, "1,000.00"),
            (12_345_678, "123,456.78"),
            (123_456_789, "1,234,567.89"),
            (-5, "-0.05"),
            (-99_999, "-999.99"),
            (-123_450, "-1,234.50"),
            (i64::MIN, "-92,233,720,368,547,758.08"),
        ] {
            assert_eq!(Cents::from(cents).grouped(), expected);
        }
    }

    #[test]
    fn formatting_respects_width() {
        assert_eq!(format!("{:>9}", Cents::from(2550)), "    25.50");
    }

    #[test]
    fn display_round_trips_through_parse() {
        for cents in [0, 1, 10, 99, 100, 150, 123450, 99_999_999] {
            let value = Cents::from(cents);
            assert_eq!(value.to_string().parse::<Cents>(), Ok(value));
        }
    }

    #[test]
    fn arithmetic() {
        let a = Cents::from(1000);
        let b = Cents::from(250);
        assert_eq!(a + b, Cents::from(1250));
        assert_eq!(b - a, Cents::from(-750));
        assert_eq!(-a, Cents::from(-1000));
        assert_eq!((b - a).abs(), Cents::from(750));
        assert!((b - a).is_negative());

        let mut c = a;
        c += b;
        c -= Cents::from(50);
        assert_eq!(c, Cents::from(1200));
    }

    #[test]
    fn sums() {
        let values = [Cents::from(100), Cents::from(-30), Cents::from(5)];
        assert_eq!(values.iter().sum::<Cents>(), Cents::from(75));
        assert_eq!(values.into_iter().sum::<Cents>(), Cents::from(75));
        assert_eq!(std::iter::empty::<Cents>().sum::<Cents>(), Cents::empty());
    }
}
