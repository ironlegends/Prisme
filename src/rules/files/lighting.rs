//! A strict, data-only interchange format. Never used for the session file.
use super::INVALID;
use crate::rules::{Book, MAX_STEPS, Rule, Step, Trigger};
use serde::Deserialize;
use serde_json::Value;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Sheet {
    format: String,
    layers: Vec<Layer>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Layer {
    #[serde(deserialize_with = "crate::rules::label")]
    name: String,
    rules: Vec<Sequence>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Sequence {
    on: Trigger,
    value: String,
    #[serde(default = "once")]
    repeat: u8,
    steps: Vec<Step>,
}

fn once() -> u8 {
    1
}

// Only layers, rules and steps use arrays. Serde also accepts positional
// structs and tagged nulls, which are outside the public lighting format.
fn named_fields(value: &Value) -> bool {
    match value {
        Value::Array(entries) => entries.iter().all(|v| v.is_object() && named_fields(v)),
        Value::Object(fields) => fields.values().all(named_fields),
        Value::Null => false,
        _ => true,
    }
}

pub(super) fn convert(data: &[u8]) -> Result<Vec<Book>, String> {
    let sheet: Sheet = serde_json::from_slice(data).map_err(|_| INVALID)?;
    if sheet.format != "prisme-lighting-v1"
        || sheet.layers.len() > 1024
        || sheet.layers.iter().map(|b| b.rules.len()).sum::<usize>() > 4096
        || !named_fields(&serde_json::from_slice(data).map_err(|_| INVALID)?)
    {
        return Err(INVALID.into());
    }
    let mut result = Vec::new();
    for layer in sheet.layers {
        let mut rules = Vec::new();
        for sequence in layer.rules {
            if !(1..=MAX_STEPS).contains(&sequence.steps.len()) {
                return Err(INVALID.into());
            }
            let mut steps = sequence.steps.into_iter();
            let first = steps.next().ok_or(INVALID)?;
            rules.push(Rule::sequence(
                sequence.on,
                sequence.value,
                sequence.repeat,
                first,
                steps.collect(),
                false,
            ));
        }
        result.push(Book {
            name: layer.name,
            rules,
        });
    }
    Ok(result)
}
