use super::tests::facts;
use super::*;
use crate::incident_types::Cause;
use crate::sample_types::Reading;
use serde_json::{Value, json};
use std::collections::BTreeMap;

type Outcome<T> = Result<T, Box<dyn std::error::Error>>;
type Shape = BTreeMap<String, String>;

const DECLARATION: &str = "../relay/core/declarations/history.declaration.json";
const EMPTY: &str = "null";

fn kind(value: &Value) -> &'static str {
    match value {
        Value::Null => EMPTY,
        Value::Bool(_) => "bool",
        Value::Number(number) if number.is_f64() => "float64",
        Value::Number(_) => "int",
        Value::String(_) => "string",
        Value::Array(_) => "list",
        Value::Object(_) => "object",
    }
}

fn shape_of(value: &Value) -> Shape {
    let inner = match value {
        Value::Array(items) => items.first(),
        other => Some(other),
    };
    let mut shape = Shape::new();
    for (name, field) in inner.and_then(Value::as_object).into_iter().flatten() {
        shape.insert(name.clone(), kind(field).to_owned());
        for (below, told) in shape_of(field) {
            shape.insert(format!("{name}.{below}"), told);
        }
    }
    shape
}

fn written(full: &Value, bare: &Value) -> Shape {
    let bare = shape_of(bare);
    let mut shape = shape_of(full);
    for (field, told) in &mut shape {
        if bare.get(field).is_some_and(|kind| kind == EMPTY) {
            told.push_str(" or null");
        }
    }
    shape
}

fn declared(path: &str) -> Outcome<Shape> {
    let place = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(DECLARATION);
    let declaration: Value = serde_json::from_str(&std::fs::read_to_string(place)?)?;
    let answer = declaration["answers"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|answer| answer["path"] == path)
        .ok_or_else(|| format!("{path}: no declared answer"))?;
    let rows = answer["fields"].as_array().into_iter().flatten();
    Ok(rows
        .filter_map(|row| {
            Some((
                row["field"].as_str()?.to_owned(),
                row["type"].as_str()?.to_owned(),
            ))
        })
        .collect())
}

#[test]
fn every_answer_has_the_declared_fields_and_no_other() -> Outcome<()> {
    let probed = facts(Some((2, true)));
    let sample = Sample::up(1, &Reading::default());
    let told = written(
        &serde_json::to_value(history(&[sample], Range::Day, DAY_MS, probed.clone()))?,
        &serde_json::to_value(history(&[], Range::Day, DAY_MS, facts(None)))?,
    );
    assert_eq!(told, declared("/v1/history")?);
    let incident = |end_ms| Incident {
        start_ms: 1,
        end_ms,
        cause: Cause::Slow,
    };
    let kept = [Sample::up(-89 * DAY_MS, &Reading::default()), sample];
    let full = incidents(vec![incident(Some(2))], &kept, DAY_MS, probed);
    let bare = incidents(vec![incident(None)], &[], DAY_MS, facts(None));
    let told = written(&serde_json::to_value(full)?, &serde_json::to_value(bare)?);
    assert_eq!(told, declared("/v1/incidents")?);
    let tally = Tally::begun(1, crate::figure_types::Counts::default());
    let told = written(
        &serde_json::to_value(totals(tally.clone(), facts(Some((2, true)))))?,
        &serde_json::to_value(totals(tally, facts(None)))?,
    );
    assert_eq!(told, declared("/v1/totals")?);
    Ok(())
}

#[test]
fn a_renamed_a_retyped_and_an_emptied_field_each_change_the_shape() {
    let answer = json!({"days": [{"uptime": 0.5}]});
    let shape = written(&answer, &json!({"days": [{"uptime": null}]}));
    assert_eq!(shape["days"], "list");
    assert_eq!(shape["days.uptime"], "float64 or null");
    for other in [
        json!({"days": [{"share": 0.5}]}),
        json!({"days": [{"uptime": 1}]}),
        answer.clone(),
    ] {
        assert_ne!(written(&other, &answer), shape);
    }
}
