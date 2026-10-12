use crate::history::stores::probe_store::Store;
use crate::history::types::probe_types::{DAY_MS, Day, History, Incidents, Peaks, Range, SCHEMA, Sample, WatchdogFacts};

pub const SERIES_POINTS: i64 = 288;

pub fn history(store: &Store, range: Range, now: i64, watchdog: WatchdogFacts) -> History {
    let from = now - range.span_ms();
    let samples = store.samples(from, now);
    History {
        schema: SCHEMA,
        range,
        from_ms: from,
        to_ms: now,
        uptime: uptime(&samples),
        peaks: peaks(&samples),
        samples: series(&samples, from, range.span_ms() / SERIES_POINTS),
        days: days(&samples, from, now),
        watchdog,
    }
}

pub fn incidents(store: &Store, watchdog: WatchdogFacts) -> Incidents {
    Incidents { schema: SCHEMA, incidents: store.incidents(), watchdog }
}

fn uptime(samples: &[Sample]) -> Option<f64> {
    let (n, up) = samples.iter().fold((0u64, 0u64), |(n, up), s| (n + u64::from(s.n), up + u64::from(s.n_up)));
    if n == 0 {
        return None;
    }
    Some(up as f64 / n as f64)
}

fn peaks(samples: &[Sample]) -> Peaks {
    samples.iter().fold(Peaks::default(), |p, s| Peaks {
        plugins: p.plugins.max(s.plugins_max),
        streams: p.streams.max(s.streams_max),
        consumers: p.consumers.max(s.consumers_max),
        events_in: p.events_in.max(s.events_in),
        events_out: p.events_out.max(s.events_out),
        latency_ms: p.latency_ms.max(s.latency_ms),
    })
}

fn series(samples: &[Sample], from: i64, bucket_ms: i64) -> Vec<Sample> {
    let mut out: Vec<Sample> = Vec::new();
    for sample in samples {
        let start = from + (sample.t - from).div_euclid(bucket_ms) * bucket_ms;
        match out.last_mut() {
            Some(bucket) if bucket.t == start => bucket.merge(sample),
            _ => out.push(Sample { t: start, ..*sample }),
        }
    }
    out
}

fn days(samples: &[Sample], from: i64, now: i64) -> Vec<Day> {
    let first = from.div_euclid(DAY_MS) * DAY_MS;
    let mut out = Vec::new();
    let mut start = first;
    while start <= now {
        let end = start + DAY_MS;
        let inside: Vec<Sample> = samples.iter().filter(|s| s.t >= start && s.t < end).copied().collect();
        out.push(Day { start_ms: start, uptime: uptime(&inside) });
        start = end;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::history::types::probe_types::{Reading, SECOND_MS};

    #[test]
    fn uptime_counts_a_scripted_outage() {
        let mut samples: Vec<Sample> = (0..90).map(|i| Sample::up(i * 10 * SECOND_MS, &Reading::default())).collect();
        samples.extend((90..100).map(|i| Sample::down(i * 10 * SECOND_MS)));
        let value = uptime(&samples).expect("samples give an uptime");
        assert!((value - 0.9).abs() < 1e-9, "uptime is {value}");
        assert_eq!(uptime(&[]), None);
    }

    #[test]
    fn the_series_holds_at_most_one_point_per_bucket() {
        let samples: Vec<Sample> = (0..8_640).map(|i| Sample::up(i * 10 * SECOND_MS, &Reading::default())).collect();
        let points = series(&samples, 0, DAY_MS / SERIES_POINTS);
        assert_eq!(i64::try_from(points.len()).expect("a count fits"), SERIES_POINTS);
        assert_eq!(points.iter().map(|s| s.n).sum::<u32>(), 8_640);
    }

    #[test]
    fn a_day_with_no_samples_has_no_uptime() {
        let samples = vec![Sample::up(DAY_MS + 5, &Reading::default())];
        let out = days(&samples, 0, 2 * DAY_MS);
        assert_eq!(out.len(), 3);
        assert_eq!(out[0].uptime, None);
        assert_eq!(out[1].uptime, Some(1.0));
    }
}
