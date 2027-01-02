//! Texts with gaps: `{{meta.amount}}` stands for a value of the document,
//! `{{input.rate}}` for one of the run, `{{document}}` for the document's ID.

use serde_json::Value;
use strata_common::DocumentId;

use crate::condition::is_field;
use crate::server::Document;

/// Where the values come from.
pub(crate) struct Values<'a> {
    pub id: Option<DocumentId>,
    pub document: Option<&'a Document>,
    pub input: &'a Value,
}

enum Part<'a> {
    Text(&'a str),
    Gap(&'a str),
}

fn parts(text: &str) -> Result<Vec<Part<'_>>, String> {
    let mut parts = Vec::new();
    let mut rest = text;
    while let Some((before, after)) = rest.split_once("{{") {
        let (name, after) = after
            .split_once("}}")
            .ok_or_else(|| format!("{text:?} has \"{{{{\" without \"}}}}\""))?;
        parts.push(Part::Text(before));
        parts.push(Part::Gap(name.trim()));
        rest = after;
    }
    parts.push(Part::Text(rest));
    Ok(parts)
}

/// Whether every gap names something that can exist.
pub(crate) fn check(text: &str) -> Result<(), String> {
    for part in parts(text)? {
        if let Part::Gap(name) = part {
            let input = name
                .strip_prefix("input.")
                .is_some_and(|key| !key.is_empty());
            if name != "document" && !input && !is_field(name) {
                return Err(format!("nothing is called {name:?}"));
            }
        }
    }
    Ok(())
}

/// Whether the document has to be looked at to fill the gaps.
pub(crate) fn needs_document(text: &str) -> bool {
    parts(text).is_ok_and(|parts| {
        parts
            .iter()
            .any(|part| matches!(part, Part::Gap(name) if is_field(name)))
    })
}

impl Values<'_> {
    fn get(&self, name: &str) -> Result<Value, String> {
        let value = match name.strip_prefix("input.") {
            Some(key) => self
                .input
                .get(key)
                .filter(|value| !value.is_null())
                .cloned(),
            None if name == "document" => self.id.map(|id| id.to_string().into()),
            None => self
                .document
                .and_then(|document| document.field(name))
                .map(Value::String),
        };
        // An empty gap would silently turn into a wrong request.
        value.ok_or_else(|| format!("{name} is not there"))
    }

    /// Fill the gaps; `write` puts each value into words.
    pub fn fill(&self, text: &str, write: impl Fn(&str) -> String) -> Result<String, String> {
        let mut out = String::new();
        for part in parts(text)? {
            match part {
                Part::Text(text) => out.push_str(text),
                Part::Gap(name) => match self.get(name)? {
                    Value::String(value) => out.push_str(&write(&value)),
                    value => out.push_str(&write(&value.to_string())),
                },
            }
        }
        Ok(out)
    }

    pub fn text(&self, text: &str) -> Result<String, String> {
        self.fill(text, str::to_owned)
    }

    /// For a place in a URL: a value cannot add a path or a parameter.
    pub fn url(&self, text: &str) -> Result<String, String> {
        self.fill(text, |value| {
            value
                .bytes()
                .map(|byte| match byte {
                    b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'_' | b'~' => {
                        char::from(byte).to_string()
                    }
                    // Dots as well, so that ".." stays a name.
                    _ => format!("%{byte:02X}"),
                })
                .collect()
        })
    }

    /// Every text in `value`. One that is nothing but a gap becomes the value
    /// itself, so that numbers stay numbers.
    pub fn json(&self, value: &Value) -> Result<Value, String> {
        Ok(match value {
            Value::String(text) => match parts(text)?[..] {
                [Part::Text(""), Part::Gap(name), Part::Text("")] => self.get(name)?,
                _ => Value::String(self.text(text)?),
            },
            Value::Array(items) => items
                .iter()
                .map(|item| self.json(item))
                .collect::<Result<_, _>>()?,
            Value::Object(fields) => Value::Object(
                fields
                    .iter()
                    .map(|(key, item)| Ok((key.clone(), self.json(item)?)))
                    .collect::<Result<_, String>>()?,
            ),
            value => value.clone(),
        })
    }
}

/// Every text in `value`, for checking them.
pub(crate) fn texts(value: &Value) -> Vec<&str> {
    match value {
        Value::String(text) => vec![text],
        Value::Array(items) => items.iter().flat_map(texts).collect(),
        Value::Object(fields) => fields.values().flat_map(texts).collect(),
        _ => Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn document() -> Document {
        serde_json::from_value(json!({
            "title": "a/../b?c=d", "owner": "nora", "doc_type": null, "team": null,
            "folder": "/in", "status": "draft", "metadata": { "amount": "12.50" }
        }))
        .unwrap()
    }

    #[test]
    fn gaps_are_filled_with_values() {
        let (document, input) = (document(), json!({ "rate": 1.5, "none": null }));
        let values = Values {
            id: None,
            document: Some(&document),
            input: &input,
        };
        assert_eq!(
            values.text("{{ meta.amount }} at {{input.rate}}").unwrap(),
            "12.50 at 1.5"
        );
        assert_eq!(
            values.json(&json!({ "a": ["{{input.rate}}", "x{{input.rate}}", 3] })),
            Ok(json!({ "a": [1.5, "x1.5", 3] }))
        );
        for missing in [
            "{{input.none}}",
            "{{input.x}}",
            "{{doc_type}}",
            "{{document}}",
        ] {
            assert!(values.text(missing).is_err(), "{missing}");
        }
    }

    #[test]
    fn values_stay_in_their_place_in_a_url() {
        let (document, input) = (document(), json!({}));
        let values = Values {
            id: None,
            document: Some(&document),
            input: &input,
        };
        assert_eq!(
            values.url("/x/{{title}}?y={{meta.amount}}").unwrap(),
            "/x/a%2F%2E%2E%2Fb%3Fc%3Dd?y=12%2E50"
        );
    }

    #[test]
    fn mistakes_are_found_before_a_run() {
        assert!(check("no gaps, { just } braces }}").is_ok());
        assert!(check("{{title}} {{meta.a b}} {{input.x}} {{document}}").is_ok());
        for wrong in ["{{title", "{{}}", "{{amount}}", "{{input.}}", "{{meta.}}"] {
            assert!(check(wrong).is_err(), "{wrong}");
        }
        assert!(needs_document("a {{title}}"));
        assert!(!needs_document("{{input.x}} {{document}}"));
    }
}
