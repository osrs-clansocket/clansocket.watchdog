use super::*;
use serde_json::json;

fn read(accepted: u64, claims: &Value, mix: &Value) -> Counts {
    let totals = json!({"eventsAccepted": accepted, "claims": claims});
    let health = json!({"duplicates": 1, "deliveryRatio": 1, "dedupRatio": null});
    Counts::read(&totals, &health, mix)
}

#[test]
fn a_new_start_adds_the_ended_run_once_and_the_same_start_replaces_it() {
    let mut tally = Tally::begun(1, read(10, &json!({"ok": 2}), &json!({"loot": 10})));
    tally.take(1, read(100, &json!({"ok": 3}), &json!({"loot": 100})));
    assert_eq!(tally.earlier, Counts::default());

    let after = read(7, &json!({"ok": 1, "timed_out": 4}), &json!({"chat": 7}));
    tally.take(2, after.clone());
    tally.take(2, after.clone());
    let first = read(100, &json!({"ok": 3}), &json!({"loot": 100}));
    assert_eq!((&tally.earlier, &tally.current), (&first, &after));

    tally.take(3, Counts::default());
    let both = Counts {
        health: section(&json!({"duplicates": 2})),
        ..read(
            107,
            &json!({"ok": 4, "timed_out": 4}),
            &json!({"loot": 100, "chat": 7}),
        )
    };
    assert_eq!(tally.earlier, both);
    assert_eq!((tally.since_ms, tally.started_at_ms), (1, 3));
}

#[test]
fn a_count_at_its_end_stays_there() {
    let mut tally = Tally::begun(1, read(u64::MAX, &json!({}), &json!({"loot": u64::MAX})));
    tally.take(2, read(5, &json!({}), &json!({"loot": 5})));
    tally.take(3, Counts::default());
    assert_eq!(tally.earlier.totals["eventsAccepted"], Count::One(u64::MAX));
    assert_eq!(tally.earlier.mix["loot"], u64::MAX);
}

#[test]
fn only_counts_under_the_words_of_the_relay_are_kept() {
    let counts = Counts::read(
        &json!({"eventsAccepted": 3, "share": 0.5, "note": "text", "a name": 1}),
        &json!({"refusals": {"auth expected": 2, "Some Player": 9}, "fanOutRatio": 1}),
        &json!({"xp_gained": 4, "SomeClan": 1, "loot": -1}),
    );
    let expected = Counts {
        totals: Section::from([("eventsAccepted".to_owned(), Count::One(3))]),
        health: Section::from([(
            "refusals".to_owned(),
            Count::Named(Named::from([("auth expected".to_owned(), 2)])),
        )]),
        mix: Named::from([("xp_gained".to_owned(), 4)]),
    };
    assert_eq!(counts, expected);
}

#[test]
fn a_map_past_its_bound_keeps_the_bound() {
    let many: serde_json::Map<String, Value> = (0..NAMES + 5)
        .map(|index| (format!("word_{index}"), Value::from(1)))
        .collect();
    let counts = Counts::read(&Value::Null, &Value::Null, &Value::Object(many));
    assert_eq!(counts.mix.len(), NAMES);
}
