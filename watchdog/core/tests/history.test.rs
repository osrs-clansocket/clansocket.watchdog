use super::*;
use crate::history_types::SECOND_MS;
use crate::incident_types::Cause;
use crate::sample_types::Reading;
use serde_json::{Value, json};
use std::collections::BTreeMap;

#[test]
fn uptime_counts_a_scripted_outage() -> Result<(), &'static str> {
    let mut samples: Vec<Sample> = (0..90)
        .map(|i| Sample::up(i * 10 * SECOND_MS, &Reading::default()))
        .collect();
    samples.extend((90..100).map(|i| Sample::down(i * 10 * SECOND_MS)));
    let value = uptime(&samples).ok_or("samples give no uptime")?;
    assert!((value - 0.9).abs() < 1e-9, "uptime is {value}");
    assert_eq!(uptime(&[]), None);
    Ok(())
}

#[test]
fn the_series_holds_at_most_one_point_per_bucket() -> Result<(), std::num::TryFromIntError> {
    let samples: Vec<Sample> = (0..8_640)
        .map(|i| Sample::up(i * 10 * SECOND_MS, &Reading::default()))
        .collect();
    let points = series(&samples, 0, DAY_MS / SERIES_POINTS);
    assert_eq!(i64::try_from(points.len())?, SERIES_POINTS);
    assert_eq!(points.iter().map(|s| s.n).sum::<u32>(), 8_640);
    Ok(())
}

#[test]
fn a_day_with_no_samples_has_no_uptime() {
    let samples = vec![Sample::up(DAY_MS + 5, &Reading::default())];
    let out = days(&samples, 0, 2 * DAY_MS);
    assert_eq!(out.len(), 3);
    assert_eq!(out[0].uptime, None);
    assert_eq!(out[1].uptime, Some(1.0));
}

#[test]
fn each_range_counts_the_samples_inside_it_alone() {
    let now = 90 * DAY_MS;
    let up = |days: i64| Sample::up(now - days * DAY_MS, &Reading::default());
    let samples = [
        up(95),
        up(40),
        up(10),
        Sample::down(now - 3 * DAY_MS),
        up(0),
    ];
    let report = incidents(Vec::new(), &samples, now, facts(None));
    let told: Vec<_> = report.ranges.iter().map(|s| (s.range, s.uptime)).collect();
    let expected = [
        (Range::Day, Some(1.0)),
        (Range::Week, Some(1.0 / 2.0)),
        (Range::Month, Some(2.0 / 3.0)),
        (Range::Quarter, Some(3.0 / 4.0)),
    ];
    assert_eq!(told, expected);
    assert_eq!(report.days.len(), 91);
    assert_eq!(report.days[87].uptime, Some(0.0));
    assert_eq!(report.days[88].uptime, None);
}

#[test]
fn range_parses_only_the_four_spans() {
    assert_eq!(Range::parse("7d"), Some(Range::Week));
    assert_eq!(Range::parse("1y"), None);
}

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

fn facts(last_probe: Option<(i64, bool)>) -> WatchdogFacts {
    WatchdogFacts {
        version: "1.0.0",
        started_at_ms: 1,
        last_probe_ms: last_probe.map(|(at, _)| at),
        last_probe_ok: last_probe.map(|(_, ok)| ok),
    }
}

#[test]
fn both_answers_have_the_declared_fields_and_no_other() -> Outcome<()> {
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
