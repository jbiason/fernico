//! Categories: a path in a tree, such as `House/Repairs`.

use std::{collections::BTreeMap, fmt, str::FromStr};

use crate::{validation, ValidationError};

const SEPARATOR: char = '/';

/// The category of an entry. The whole path identifies it: `House/Repairs` and `Vehicle/Repairs`
/// are different categories. There is at least one level, and no level is empty.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Category(Vec<String>);

impl Category {
    /// Longest path, separators included.
    pub const MAX_LEN: usize = 128;

    /// Parses a path, trimming the spaces around each level.
    pub fn parse(value: &str) -> Result<Self, ValidationError> {
        let value = validation::text(value, "category", Self::MAX_LEN)?;
        let levels: Vec<String> = value
            .split(SEPARATOR)
            .map(|level| level.trim().to_string())
            .collect();
        if levels.iter().any(String::is_empty) {
            return Err(ValidationError::EmptyCategoryLevel);
        }
        Ok(Self(levels))
    }

    /// Parses an optional category: blank text is none.
    pub fn parse_optional(value: &str) -> Result<Option<Self>, ValidationError> {
        if value.trim_matches(' ').is_empty() {
            Ok(None)
        } else {
            Self::parse(value).map(Some)
        }
    }

    /// The names from the top of the tree down.
    pub fn levels(&self) -> &[String] {
        &self.0
    }
}

impl fmt::Display for Category {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0.join("/"))
    }
}

impl FromStr for Category {
    type Err = ValidationError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::parse(s)
    }
}

/// How a level is compared: categories that differ only in case are the same.
pub(crate) fn level_key(level: &str) -> String {
    level.to_lowercase()
}

/// The categories in use, with all their parents, and how each one is spelled.
#[derive(Default)]
pub(crate) struct Spellings(BTreeMap<Vec<String>, Category>);

impl Spellings {
    /// Adds a category and its parents. The first spelling of each is kept.
    pub fn add(&mut self, category: &Category) {
        let key: Vec<String> = category.0.iter().map(|level| level_key(level)).collect();
        for depth in (1..=key.len()).rev() {
            if self.0.contains_key(&key[..depth]) {
                // Its parents are here too.
                break;
            }
            let parent = Category(category.0[..depth].to_vec());
            self.0.insert(key[..depth].to_vec(), parent);
        }
    }

    /// The category with the levels that already exist spelled the way they are.
    pub fn apply(&self, category: Category) -> Category {
        let key: Vec<String> = category.0.iter().map(|level| level_key(level)).collect();
        for depth in (1..=key.len()).rev() {
            if let Some(known) = self.0.get(&key[..depth]) {
                let mut levels = known.0.clone();
                levels.extend_from_slice(&category.0[depth..]);
                return Category(levels);
            }
        }
        category
    }

    /// Every category, parents before children, by name.
    pub fn into_categories(self) -> Vec<Category> {
        self.0.into_values().collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn category(value: &str) -> Category {
        Category::parse(value).unwrap()
    }

    #[test]
    fn parses_paths() {
        assert_eq!(category(" House / Repairs ").to_string(), "House/Repairs");
        assert_eq!(category("House").levels(), ["House"]);
        for value in ["/", "House/", "/House", "House//Repairs", "House/ /Repairs"] {
            assert_eq!(
                Category::parse(value),
                Err(ValidationError::EmptyCategoryLevel),
                "{value:?}"
            );
        }
        assert!(Category::parse("").is_err());
        assert!(Category::parse("House\tRepairs").is_err());
        assert!(Category::parse(&"x".repeat(129)).is_err());
        assert_eq!(Category::parse_optional("  "), Ok(None));
        assert_eq!(
            Category::parse_optional("House"),
            Ok(Some(category("House")))
        );
    }

    #[test]
    fn existing_spellings_are_reused() {
        let mut spellings = Spellings::default();
        spellings.add(&category("House/Repairs"));
        spellings.add(&category("HOUSE/Cleaning"));
        for (typed, expected) in [
            ("house", "House"),
            ("house/repairs/Roof", "House/Repairs/Roof"),
            ("house/garden", "House/garden"),
            ("Vehicle/repairs", "Vehicle/repairs"),
        ] {
            assert_eq!(spellings.apply(category(typed)), category(expected));
        }
        let all: Vec<String> = spellings
            .into_categories()
            .iter()
            .map(Category::to_string)
            .collect();
        assert_eq!(all, ["House", "HOUSE/Cleaning", "House/Repairs"]);
    }
}
