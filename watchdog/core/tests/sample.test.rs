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
    let mut a = Sample::up(
        0,
        &Reading {
            plugins: 2.0,
            ..Reading::default()
        },
    );
    a.merge(&Sample::up(
        10,
        &Reading {
            plugins: 4.0,
            ..Reading::default()
        },
    ));
    a.merge(&Sample::down(20));
    assert_eq!((a.n, a.n_up), (3, 2));
    assert!((a.plugins - 3.0).abs() < f64::EPSILON);
    assert!((a.plugins_max - 4.0).abs() < f64::EPSILON);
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
