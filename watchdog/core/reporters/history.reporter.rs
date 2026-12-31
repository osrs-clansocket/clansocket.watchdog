use crate::figure_types::Tally;
use crate::history_types::{
    DAY_MS, Day, History, IncidentReport, Peaks, Range, SCHEMA, Span, TotalReport, WatchdogFacts,
};
use crate::incident_types::Incident;
use crate::sample_types::{Sample, series};

pub const SERIES_POINTS: i64 = 288;

pub fn history(samples: &[Sample], range: Range, now: i64, watchdog: WatchdogFacts) -> History {
    let from = now - range.span_ms();
    History {
        schema: SCHEMA,
        range,
        from_ms: from,
        to_ms: now,
        uptime: uptime(samples),
        peaks: peaks(samples),
        samples: series(samples, from, range.span_ms() / SERIES_POINTS),
        days: days(samples, from, now),
        watchdog,
    }
}

pub fn incidents(
    incidents: Vec<Incident>,
    samples: &[Sample],
    now: i64,
    watchdog: WatchdogFacts,
) -> IncidentReport {
    let span = |range: Range| Span {
        range,
        uptime: uptime(samples.iter().filter(|s| s.t >= now - range.span_ms())),
    };
    IncidentReport {
        schema: SCHEMA,
        incidents,
        ranges: Range::ALL.map(span).to_vec(),
        days: days(samples, now - Range::Quarter.span_ms(), now),
        watchdog,
    }
}

pub fn totals(tally: Tally, watchdog: WatchdogFacts) -> TotalReport {
    TotalReport {
        schema: SCHEMA,
        tally,
        watchdog,
    }
}

fn uptime<'a>(samples: impl IntoIterator<Item = &'a Sample>) -> Option<f64> {
    let (n, up) = samples.into_iter().fold((0.0, 0.0), |(n, up), s| {
        (n + f64::from(s.n), up + f64::from(s.n_up))
    });
    if n <= 0.0 {
        return None;
    }
    Some(up / n)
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

fn days(samples: &[Sample], from: i64, now: i64) -> Vec<Day> {
    let first = from.div_euclid(DAY_MS) * DAY_MS;
    let mut out = Vec::new();
    let mut start = first;
    while start <= now {
        let end = start + DAY_MS;
        let inside = samples.iter().filter(|s| s.t >= start && s.t < end);
        out.push(Day {
            start_ms: start,
            uptime: uptime(inside),
        });
        start = end;
    }
    out
}

#[cfg(test)]
#[path = "../tests/history.test.rs"]
mod tests;

#[cfg(test)]
#[path = "../tests/history.answer.test.rs"]
mod answer_tests;
