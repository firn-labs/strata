//! Conditions: compare one value with another.
//!
//! The value comes from the document as it is at that moment, or from the
//! input a run was started with.

use std::cmp::Ordering;

use serde::Deserialize;
use serde_json::Value;
use strata_common::{is_decimal, parse_date};

use crate::config::parse;
use crate::server::Document;

/// Whether documents can have something of this name, see
/// [`Document::field`].
pub(crate) fn is_field(name: &str) -> bool {
    ["title", "owner", "doc_type", "team", "folder", "status"].contains(&name)
        || name
            .strip_prefix("meta.")
            .is_some_and(|key| !key.is_empty())
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Condition {
    /// What to look at in the document: `title`, `owner`, `doc_type`,
    /// `team`, `folder`, `status`, or `meta.<key>`, as in search filters.
    field: Option<String>,
    /// Or a key of the run's input.
    input: Option<String>,
    operator: Operator,
    #[serde(default)]
    value: Value,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Operator {
    Equals,
    NotEquals,
    GreaterThan,
    AtLeast,
    LessThan,
    AtMost,
    Exists,
}

impl Operator {
    fn name(self) -> &'static str {
        match self {
            Operator::Equals => "equals",
            Operator::NotEquals => "not_equals",
            Operator::GreaterThan => "greater_than",
            Operator::AtLeast => "at_least",
            Operator::LessThan => "less_than",
            Operator::AtMost => "at_most",
            Operator::Exists => "exists",
        }
    }
}

impl Condition {
    pub fn read(config: Value) -> Result<Self, String> {
        let condition: Self = parse(config)?;
        match (&condition.field, &condition.input) {
            (Some(field), None) => {
                if !is_field(field) {
                    return Err(format!("documents have no field {field:?}"));
                }
            }
            (None, Some(_)) => {}
            _ => return Err("a condition looks at either a field or an input".into()),
        }
        let ordered = !matches!(
            condition.operator,
            Operator::Equals | Operator::NotEquals | Operator::Exists
        );
        if ordered && Comparable::of(&condition.value).is_none() {
            return Err(format!(
                "{} needs a number or a date such as \"2027-01-31\"",
                condition.operator.name()
            ));
        }
        if condition.operator != Operator::Exists
            && matches!(
                condition.value,
                Value::Null | Value::Array(_) | Value::Object(_)
            )
        {
            return Err(format!("{} needs a value", condition.operator.name()));
        }
        Ok(condition)
    }

    pub fn needs_document(&self) -> bool {
        self.field.is_some()
    }

    /// Whether the condition holds, the comparison in words for the log, and
    /// the value that was looked at.
    pub fn decide(
        &self,
        document: Option<&Document>,
        input: &Value,
    ) -> Result<(bool, String, Option<Value>), String> {
        let (name, actual) = match (&self.field, &self.input) {
            (Some(field), _) => {
                let value = document.and_then(|document| document.field(field));
                (field.clone(), value.map(Value::String))
            }
            (None, key) => {
                let key = key.as_deref().unwrap_or_default();
                (
                    format!("input.{key}"),
                    input.get(key).filter(|value| !value.is_null()).cloned(),
                )
            }
        };
        if self.operator == Operator::Exists {
            let reason = match &actual {
                Some(value) => format!("{name} is {value}"),
                None => format!("{name} is not there"),
            };
            return Ok((actual.is_some(), reason, actual));
        }
        // Not simply "false": an invoice without an amount must not pass for
        // a small one.
        let actual = actual.ok_or_else(|| {
            format!("{name} is not there; check that with \"exists\" before comparing it")
        })?;
        let holds = match self.operator {
            Operator::Equals => same(&actual, &self.value),
            Operator::NotEquals => !same(&actual, &self.value),
            operator => {
                let order = Comparable::of(&actual)
                    .zip(Comparable::of(&self.value))
                    .and_then(|(actual, wanted)| actual.compare(&wanted))
                    .ok_or_else(|| {
                        format!(
                            "{name} is {actual}, which cannot be compared with {}",
                            self.value
                        )
                    })?;
                match operator {
                    Operator::GreaterThan => order.is_gt(),
                    Operator::AtLeast => order.is_ge(),
                    Operator::LessThan => order.is_lt(),
                    _ => order.is_le(),
                }
            }
        };
        let reason = format!("{name} = {actual} {} {}", self.operator.name(), self.value);
        Ok((holds, reason, Some(actual)))
    }
}

/// Numbers are the same however they are written, `5` and `5.00`, but only
/// where a number was asked for: "007" as text is not "7".
fn same(actual: &Value, wanted: &Value) -> bool {
    match (wanted, text(actual), text(wanted)) {
        (Value::Number(_), Some(a), Some(b)) if is_decimal(&a) && is_decimal(&b) => {
            compare_decimals(&a, &b).is_eq()
        }
        (_, Some(a), Some(b)) => a == b,
        _ => actual == wanted,
    }
}

/// Metadata is text, whatever its type says; compare everything as such.
fn text(value: &Value) -> Option<String> {
    match value {
        Value::String(text) => Some(text.clone()),
        Value::Number(number) => Some(number.to_string()),
        Value::Bool(value) => Some(value.to_string()),
        _ => None,
    }
}

enum Comparable {
    Number(String),
    Date(jiff::civil::Date),
}

impl Comparable {
    fn of(value: &Value) -> Option<Self> {
        let text = text(value)?;
        if let Some(date) = parse_date(&text) {
            return Some(Self::Date(date));
        }
        is_decimal(&text).then_some(Self::Number(text))
    }

    fn compare(&self, other: &Self) -> Option<Ordering> {
        match (self, other) {
            (Self::Number(a), Self::Number(b)) => Some(compare_decimals(a, b)),
            (Self::Date(a), Self::Date(b)) => Some(a.cmp(b)),
            _ => None,
        }
    }
}

/// Digit by digit, because floating point would get cents wrong. Both must
/// be decimals.
fn compare_decimals(a: &str, b: &str) -> Ordering {
    // Sign, length of the whole part, whole part, fraction: without zeros
    // that do not matter, these compare like the numbers.
    fn parts(text: &str) -> (bool, usize, &str, &str) {
        let unsigned = text.strip_prefix('-');
        let (whole, fraction) = unsigned
            .unwrap_or(text)
            .split_once('.')
            .unwrap_or((unsigned.unwrap_or(text), ""));
        let whole = whole.trim_start_matches('0');
        let fraction = fraction.trim_end_matches('0');
        let negative = unsigned.is_some() && !(whole.is_empty() && fraction.is_empty());
        (negative, whole.len(), whole, fraction)
    }
    let (a, b) = (parts(a), parts(b));
    let size = (a.1, a.2, a.3).cmp(&(b.1, b.2, b.3));
    match (a.0, b.0) {
        (false, false) => size,
        (true, true) => size.reverse(),
        (true, false) => Ordering::Less,
        (false, true) => Ordering::Greater,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn document() -> Document {
        serde_json::from_value(json!({
            "title": "Bill 7", "owner": "nora", "doc_type": "Invoice", "team": null,
            "folder": "/in", "status": "in_use",
            "metadata": { "amount": "1000.50", "due": "2027-02-01", "number": "007" }
        }))
        .unwrap()
    }

    fn decide(config: Value) -> Result<bool, String> {
        Condition::read(config)?
            .decide(Some(&document()), &json!({ "count": 3 }))
            .map(|(holds, ..)| holds)
    }

    #[test]
    fn decimals_compare_like_numbers() {
        for (a, b, order) in [
            ("9", "10", Ordering::Less),
            ("1000.5", "1000.50", Ordering::Equal),
            ("007", "7", Ordering::Equal),
            ("0.1", "0.09", Ordering::Greater),
            ("-2", "-10", Ordering::Greater),
            ("-1", "1", Ordering::Less),
            ("-0", "0.0", Ordering::Equal),
            (
                "90071992547409930.01",
                "90071992547409930.02",
                Ordering::Less,
            ),
        ] {
            assert_eq!(compare_decimals(a, b), order, "{a} {b}");
            assert_eq!(compare_decimals(b, a), order.reverse(), "{b} {a}");
        }
    }

    #[test]
    fn details_are_compared_by_their_kind() {
        for (config, expected) in [
            (
                json!({ "field": "meta.amount", "operator": "greater_than", "value": 1000 }),
                true,
            ),
            (
                json!({ "field": "meta.amount", "operator": "less_than", "value": "999.99" }),
                false,
            ),
            (
                json!({ "field": "meta.amount", "operator": "equals", "value": 1000.5 }),
                true,
            ),
            (
                json!({ "field": "meta.due", "operator": "at_most", "value": "2027-02-01" }),
                true,
            ),
            (
                json!({ "field": "meta.due", "operator": "greater_than", "value": "2026-12-31" }),
                true,
            ),
            (
                json!({ "field": "meta.number", "operator": "equals", "value": "7" }),
                false,
            ),
            (
                json!({ "field": "status", "operator": "equals", "value": "in_use" }),
                true,
            ),
            (json!({ "field": "team", "operator": "exists" }), false),
            (json!({ "field": "meta.due", "operator": "exists" }), true),
            (
                json!({ "input": "count", "operator": "at_least", "value": 3 }),
                true,
            ),
        ] {
            assert_eq!(decide(config.clone()), Ok(expected), "{config}");
        }
    }

    #[test]
    fn what_cannot_be_compared_is_an_error_and_not_a_no() {
        let missing = json!({ "field": "meta.sum", "operator": "greater_than", "value": 1 });
        assert!(
            decide(missing)
                .unwrap_err()
                .contains("meta.sum is not there")
        );
        let mixed = json!({ "field": "meta.due", "operator": "greater_than", "value": 1 });
        assert!(decide(mixed).unwrap_err().contains("cannot be compared"));
    }

    #[test]
    fn nonsense_is_refused_when_saving() {
        for config in [
            json!({ "operator": "equals", "value": 1 }),
            json!({ "field": "amount", "operator": "equals", "value": 1 }),
            json!({ "field": "title", "input": "x", "operator": "exists" }),
            json!({ "field": "title", "operator": "greater_than", "value": "abc" }),
            json!({ "field": "title", "operator": "equals" }),
            json!({ "field": "title", "operator": "like", "value": "a" }),
        ] {
            assert!(Condition::read(config.clone()).is_err(), "{config}");
        }
    }
}
