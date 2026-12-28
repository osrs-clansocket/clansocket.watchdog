use super::*;

#[test]
fn sample_round_trips_through_json() -> Result<(), serde_json::Error> {
    let reading = Reading {
        latency_ms: 3.5,
        plugins: 4.0,
        streams: 2.0,
        ..Reading::default()
    };
    let sample = Sample::up(1_000, &reading);
    let json = serde_json::to_string(&sample)?;
    let back: Sample = serde_json::from_str(&json)?;
    assert_eq!(sample, back);
    Ok(())
}

#[test]
fn merge_weights_figures_by_reachable_samples() {
    let first = Reading {
        latency_ms: 8.0,
        started_at_ms: 42,
        plugins: 2.0,
        streams: 12.0,
        consumers: 6.0,
        events_in: 10.0,
        events_out: 20.0,
        bytes_in: 30.0,
        bytes_out: 40.0,
        ping_ms: Some(100.0),
    };
    let second = Reading {
        latency_ms: 16.0,
        plugins: 4.0,
        streams: 4.0,
        consumers: 8.0,
        events_in: 30.0,
        events_out: 60.0,
        bytes_in: 50.0,
        bytes_out: 80.0,
        ping_ms: None,
        ..first
    };
    let mut folded = Sample::up(0, &first);
    folded.merge(&Sample::up(10, &second));
    folded.merge(&Sample::down(20));
    let expected = Sample {
        t: 0,
        n: 3,
        n_up: 2,
        latency_ms: 12.0,
        plugins: 3.0,
        plugins_max: 4.0,
        streams: 8.0,
        streams_max: 12.0,
        consumers: 7.0,
        consumers_max: 8.0,
        events_in: 20.0,
        events_out: 40.0,
        bytes_in: 40.0,
        bytes_out: 60.0,
        ping_ms: 100.0,
        n_ping: 1,
    };
    assert_eq!(folded, expected);
}

#[test]
fn ping_averages_only_probes_that_carried_one() {
    let mut a = Sample::up(
        0,
        &Reading {
            ping_ms: Some(10.0),
            ..Reading::default()
        },
    );
    a.merge(&Sample::up(
        10,
        &Reading {
            ping_ms: None,
            ..Reading::default()
        },
    ));
    a.merge(&Sample::up(
        20,
        &Reading {
            ping_ms: Some(20.0),
            ..Reading::default()
        },
    ));
    assert_eq!(a.n_ping, 2);
    assert!((a.ping_ms - 15.0).abs() < f64::EPSILON);
}
