use super::*;
use crate::history_types::SECOND_MS;
use crate::sample_types::Reading;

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



pub(super) fn facts(last_probe: Option<(i64, bool)>) -> WatchdogFacts {
    WatchdogFacts {
        version: "1.0.0",
        started_at_ms: 1,
        last_probe_ms: last_probe.map(|(at, _)| at),
        last_probe_ok: last_probe.map(|(_, ok)| ok),
    }
}
