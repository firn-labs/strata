//! Document types and the fields they ask for (CAPTURE-10, STORE-13).
//!
//! Metadata stays a map of text to text. A type says which keys its
//! documents have, what their values look like, and which are mandatory.
//! Values are stored in one canonical form, so that they compare correctly
//! no matter who entered them: `2026-12-30`, `1234.5`, `true`.

use std::collections::{BTreeMap, HashSet};

use jiff::civil::Date;
use serde::{Deserialize, Serialize};

/// A kind of document, such as "Invoice".
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DocumentType {
    pub name: String,
    /// In the order in which people are asked for them.
    #[serde(default)]
    pub fields: Vec<Field>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Field {
    /// Key in the document's metadata; also what filters use, `meta.<key>`.
    pub key: String,
    /// What people see.
    pub label: String,
    #[serde(default)]
    pub kind: FieldKind,
    #[serde(default)]
    pub required: bool,
    /// The values to choose from; for [`FieldKind::Choice`] only.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub options: Vec<String>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FieldKind {
    #[default]
    Text,
    /// Decimal, with a point: `-1234.5`.
    Number,
    /// `YYYY-MM-DD`.
    Date,
    /// `true` or `false`.
    Boolean,
    Choice,
}

/// What is wrong with a document's value for a field.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FieldProblem {
    Missing,
    Invalid,
}

impl DocumentType {
    /// Check a definition before it is stored, and trim its texts.
    pub fn tidy(mut self) -> Result<Self, String> {
        let trim = |text: &mut String| *text = text.trim().to_owned();
        trim(&mut self.name);
        if self.name.is_empty() || self.name.chars().count() > 100 {
            return Err("a document type needs a name of at most 100 characters".into());
        }
        let mut keys = HashSet::new();
        for field in &mut self.fields {
            trim(&mut field.label);
            field.options.iter_mut().for_each(trim);
            let key = &field.key;
            let well_formed = (1..=50).contains(&key.len())
                && key
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_');
            if !well_formed {
                return Err(format!(
                    "'{key}' is not a valid field key; use up to 50 of a-z, 0-9, and _"
                ));
            }
            if !keys.insert(key.clone()) {
                return Err(format!("there are two fields with the key '{key}'"));
            }
            if field.label.is_empty() || field.label.chars().count() > 100 {
                return Err(format!(
                    "field '{key}' needs a label of at most 100 characters"
                ));
            }
            let mut options = HashSet::new();
            let distinct = field
                .options
                .iter()
                .all(|option| !option.is_empty() && options.insert(option));
            let is_choice = field.kind == FieldKind::Choice;
            if !distinct || field.options.is_empty() == is_choice {
                return Err(format!(
                    "field '{key}': a choice needs distinct options, other kinds have none"
                ));
            }
        }
        Ok(self)
    }

    /// Bring `metadata` into canonical form and report what does not fit.
    /// Values for keys the type does not know stay as they are.
    pub fn check(&self, metadata: &mut BTreeMap<String, String>) -> BTreeMap<String, FieldProblem> {
        let mut problems = BTreeMap::new();
        for field in &self.fields {
            let value = metadata.get(&field.key).map_or("", |value| value.trim());
            if value.is_empty() {
                metadata.remove(&field.key);
                if field.required {
                    problems.insert(field.key.clone(), FieldProblem::Missing);
                }
                continue;
            }
            match field.canonical(value) {
                Some(value) => {
                    metadata.insert(field.key.clone(), value);
                }
                None => {
                    problems.insert(field.key.clone(), FieldProblem::Invalid);
                }
            }
        }
        problems
    }
}

impl Field {
    fn canonical(&self, value: &str) -> Option<String> {
        match self.kind {
            FieldKind::Text => Some(value.to_owned()),
            FieldKind::Number => is_decimal(value).then(|| value.to_owned()),
            FieldKind::Date => parse_date(value).map(|date| date.to_string()),
            FieldKind::Boolean => matches!(value, "true" | "false").then(|| value.to_owned()),
            FieldKind::Choice => self.options.iter().find(|option| *option == value).cloned(),
        }
    }
}

/// `-12.50`; no exponent, no thousands separators.
pub fn is_decimal(value: &str) -> bool {
    let digits = |part: &str| !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit());
    let unsigned = value.strip_prefix('-').unwrap_or(value);
    value.len() <= 50
        && match unsigned.split_once('.') {
            None => digits(unsigned),
            Some((whole, fraction)) => digits(whole) && digits(fraction),
        }
}

/// `YYYY-MM-DD` and nothing else.
pub fn parse_date(value: &str) -> Option<Date> {
    (value.len() == 10)
        .then(|| Date::strptime("%Y-%m-%d", value).ok())
        .flatten()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn field(key: &str, kind: FieldKind, required: bool) -> Field {
        Field {
            key: key.into(),
            label: key.into(),
            kind,
            required,
            options: match kind {
                FieldKind::Choice => vec!["EUR".into(), "CHF".into()],
                _ => Vec::new(),
            },
        }
    }

    fn invoice() -> DocumentType {
        DocumentType {
            name: "Invoice".into(),
            fields: vec![
                field("amount", FieldKind::Number, true),
                field("due", FieldKind::Date, false),
                field("paid", FieldKind::Boolean, false),
                field("currency", FieldKind::Choice, false),
            ],
        }
    }

    #[test]
    fn values_are_checked_and_unknown_keys_left_alone() {
        let mut metadata = BTreeMap::from(
            [
                ("amount", " 12.50 "),
                ("due", "2026-02-30"),
                ("paid", "yes"),
                ("currency", "CHF"),
                ("note", " as is "),
            ]
            .map(|(key, value)| (key.to_owned(), value.to_owned())),
        );
        let problems = invoice().check(&mut metadata);
        assert_eq!(
            problems.into_iter().collect::<Vec<_>>(),
            [
                ("due".to_owned(), FieldProblem::Invalid),
                ("paid".to_owned(), FieldProblem::Invalid)
            ]
        );
        assert_eq!(metadata["amount"], "12.50");
        assert_eq!(metadata["note"], " as is ");
    }

    #[test]
    fn blank_counts_as_missing() {
        let mut metadata = BTreeMap::from([
            ("amount".to_owned(), "  ".to_owned()),
            ("due".to_owned(), String::new()),
        ]);
        let problems = invoice().check(&mut metadata);
        assert_eq!(
            problems,
            [("amount".to_owned(), FieldProblem::Missing)].into()
        );
        assert!(metadata.is_empty());
    }

    #[test]
    fn decimals_and_dates_have_one_spelling() {
        for good in ["0", "-1", "1234.5", "007"] {
            assert!(is_decimal(good), "{good}");
        }
        for bad in ["", "-", "1,5", "1.", ".5", "1e3", "+1", "1.2.3"] {
            assert!(!is_decimal(bad), "{bad}");
        }
        assert!(parse_date("2028-02-29").is_some());
        for bad in ["2026-2-3", "30.12.2026", "2026-13-01", "2026-12-30T00"] {
            assert!(parse_date(bad).is_none(), "{bad}");
        }
    }

    #[test]
    fn sloppy_definitions_are_refused() {
        let with = |fields| DocumentType {
            name: "x".into(),
            fields,
        };
        assert!(invoice().tidy().is_ok());
        assert!(
            with(vec![field("Due date", FieldKind::Date, false)])
                .tidy()
                .is_err()
        );
        let twice = field("a", FieldKind::Text, false);
        assert!(with(vec![twice.clone(), twice]).tidy().is_err());
        let mut choice = field("a", FieldKind::Choice, false);
        choice.options.clear();
        assert!(with(vec![choice]).tidy().is_err());
        let mut text = field("a", FieldKind::Text, false);
        text.options = vec!["b".into()];
        assert!(with(vec![text]).tidy().is_err());
    }
}
