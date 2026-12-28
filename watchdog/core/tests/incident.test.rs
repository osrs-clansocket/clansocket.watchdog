use super::*;

type Probe = Result<Reading, String>;

fn probe(answer: Option<(i64, f64)>) -> Probe {
    answer
        .map(|(started, latency)| Reading {
            started_at_ms: started,
            latency_ms: latency,
            ..Reading::default()
        })
        .ok_or_else(|| "connection refused".to_owned())
}

fn up(started: i64, latency: f64) -> Probe {
    probe(Some((started, latency)))
}

fn down() -> Probe {
    probe(None)
}

fn run_script(script: &[Probe]) -> Vec<Incident> {
    let mut tracker = Tracker::default();
    let mut changes = Vec::new();
    for (step, result) in (0..).step_by(10).zip(script) {
        changes.extend(tracker.observe(step, result).changes);
    }
    changes
}

#[test]
fn three_failures_open_an_outage_and_the_next_success_closes_it() {
    let changes = run_script(&[up(1, 5.0), down(), down(), down(), down(), up(1, 5.0)]);
    assert_eq!(
        changes,
        vec![
            Incident {
                start_ms: 10,
                end_ms: None,
                cause: Cause::Unreachable
            },
            Incident {
                start_ms: 10,
                end_ms: Some(50),
                cause: Cause::Unreachable
            },
        ]
    );
}

#[test]
fn two_failures_open_nothing() {
    assert_eq!(
        run_script(&[up(1, 5.0), down(), down(), up(1, 5.0)]),
        Vec::<Incident>::new()
    );
}

#[test]
fn a_new_start_time_marks_a_restart() {
    let changes = run_script(&[up(1, 5.0), up(1, 5.0), up(70, 5.0)]);
    assert_eq!(
        changes,
        vec![Incident {
            start_ms: 70,
            end_ms: Some(70),
            cause: Cause::Restart
        }]
    );
}

#[test]
fn an_answer_is_slow_from_one_second_on() {
    let answers = |latency| [up(1, latency), up(1, latency), up(1, latency)];
    assert_eq!(run_script(&answers(999.0)), Vec::<Incident>::new());
    let opened = Incident {
        start_ms: 0,
        end_ms: None,
        cause: Cause::Slow,
    };
    assert_eq!(run_script(&answers(1_000.0)), vec![opened]);
}

#[test]
fn slow_answers_open_a_slow_incident() {
    let changes = run_script(&[
        up(1, 5.0),
        up(1, 1_500.0),
        up(1, 1_500.0),
        up(1, 1_500.0),
        up(1, 5.0),
    ]);
    assert_eq!(
        changes,
        vec![
            Incident {
                start_ms: 10,
                end_ms: None,
                cause: Cause::Slow
            },
            Incident {
                start_ms: 10,
                end_ms: Some(40),
                cause: Cause::Slow
            },
        ]
    );
}

#[test]
fn an_outage_open_at_shutdown_closes_after_resume() {
    let mut tracker = Tracker::resume(
        vec![Incident {
            start_ms: 5,
            end_ms: None,
            cause: Cause::Unreachable,
        }],
        Some(1),
    );
    let changes = tracker.observe(100, &up(1, 5.0)).changes;
    assert_eq!(
        changes,
        vec![Incident {
            start_ms: 5,
            end_ms: Some(100),
            cause: Cause::Unreachable
        }]
    );
}

#[test]
fn a_restart_while_the_watchdog_was_down_is_marked_after_resume() {
    let mut resumed = Tracker::resume(Vec::new(), Some(1));
    let changes = resumed.observe(100, &up(70, 5.0)).changes;
    assert_eq!(
        changes,
        vec![Incident {
            start_ms: 70,
            end_ms: Some(70),
            cause: Cause::Restart
        }]
    );
    assert_eq!(resumed.started_at(), Some(70));
    let mut fresh = Tracker::resume(Vec::new(), None);
    assert_eq!(
        fresh.observe(100, &up(70, 5.0)).changes,
        Vec::<Incident>::new()
    );
}

#[test]
fn incident_cause_is_a_closed_set() -> Result<(), serde_json::Error> {
    let ok: Incident = serde_json::from_str(r#"{"startMs":1,"endMs":null,"cause":"restart"}"#)?;
    assert_eq!(ok.cause, Cause::Restart);
    assert!(
        serde_json::from_str::<Incident>(r#"{"startMs":1,"endMs":null,"cause":"meteor"}"#).is_err()
    );
    Ok(())
}

const VOCABULARY: &str = "../relay/core/declarations/vocabulary.declaration.json";

#[derive(serde::Deserialize)]
#[serde(rename_all = "lowercase")]
enum Planted {
    Fourth,
    Restart,
    Slow,
    Unreachable,
}

#[test]
fn a_fourth_cause_is_read_from_the_refusal() {
    let mut causes = admitted::<Cause>();
    causes.push("fourth".to_owned());
    causes.sort();
    assert_eq!(admitted::<Planted>(), causes);
    let named = [
        Planted::Fourth,
        Planted::Restart,
        Planted::Slow,
        Planted::Unreachable,
    ];
    assert_eq!(named.len(), causes.len());
}

fn admitted<T: serde::de::DeserializeOwned>() -> Vec<String> {
    let refusal = serde_json::from_str::<T>("\"\"")
        .err()
        .map_or_default(|error| error.to_string());
    let mut causes: Vec<String> = refusal
        .split('`')
        .skip(1)
        .step_by(2)
        .filter(|word| !word.is_empty())
        .map(str::to_owned)
        .collect();
    causes.sort();
    causes
}

#[test]
fn each_cause_has_its_text_in_the_relay_s_vocabulary_and_no_other_word_stands_there()
-> Result<(), Box<dyn std::error::Error>> {
    let place = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(VOCABULARY);
    let declared: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(place)?)?;
    let mut words: Vec<String> = declared["lists"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|list| list["program"] == "watchdog")
        .filter_map(|list| list["words"].as_array())
        .flatten()
        .filter_map(|entry| entry["word"].as_str().map(str::to_owned))
        .collect();
    words.sort();
    assert!(
        !words.is_empty(),
        "the vocabulary holds no word of the watchdog"
    );
    assert_eq!(admitted::<Cause>(), words);
    Ok(())
}
