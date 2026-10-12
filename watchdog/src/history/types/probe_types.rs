use serde::{Deserialize, Serialize};

pub const SCHEMA: u32 = 1;

pub const SECOND_MS: i64 = 1_000;
pub const MINUTE_MS: i64 = 60 * SECOND_MS;
pub const HOUR_MS: i64 = 60 * MINUTE_MS;
pub const DAY_MS: i64 = 24 * HOUR_MS;

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Sample {
    pub t: i64,
    pub n: u32,
    pub n_up: u32,
    pub latency_ms: f64,
    pub plugins: f64,
    pub plugins_max: f64,
    pub streams: f64,
    pub streams_max: f64,
    pub consumers: f64,
    pub consumers_max: f64,
    pub events_in: f64,
    pub events_out: f64,
    pub bytes_in: f64,
    pub bytes_out: f64,
    pub ping_ms: f64,
    #[serde(default)]
    pub n_ping: u32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Reading {
    pub latency_ms: f64,
    pub started_at_ms: i64,
    pub plugins: f64,
    pub streams: f64,
    pub consumers: f64,
    pub events_in: f64,
    pub events_out: f64,
    pub bytes_in: f64,
    pub bytes_out: f64,
    pub ping_ms: Option<f64>,
}

impl Sample {
    pub fn down(t: i64) -> Self {
        Self { t, n: 1, ..Self::default() }
    }

    pub fn up(t: i64, r: &Reading) -> Self {
        Self {
            t,
            n: 1,
            n_up: 1,
            latency_ms: r.latency_ms,
            plugins: r.plugins,
            plugins_max: r.plugins,
            streams: r.streams,
            streams_max: r.streams,
            consumers: r.consumers,
            consumers_max: r.consumers,
            events_in: r.events_in,
            events_out: r.events_out,
            bytes_in: r.bytes_in,
            bytes_out: r.bytes_out,
            ping_ms: r.ping_ms.unwrap_or_default(),
            n_ping: u32::from(r.ping_ms.is_some()),
        }
    }

    pub fn merge(&mut self, other: &Self) {
        let ups = self.n_up + other.n_up;
        let mean = |a: f64, b: f64| {
            if ups == 0 {
                0.0
            } else {
                (a * f64::from(self.n_up) + b * f64::from(other.n_up)) / f64::from(ups)
            }
        };
        self.latency_ms = mean(self.latency_ms, other.latency_ms);
        self.plugins = mean(self.plugins, other.plugins);
        self.streams = mean(self.streams, other.streams);
        self.consumers = mean(self.consumers, other.consumers);
        self.events_in = mean(self.events_in, other.events_in);
        self.events_out = mean(self.events_out, other.events_out);
        self.bytes_in = mean(self.bytes_in, other.bytes_in);
        self.bytes_out = mean(self.bytes_out, other.bytes_out);
        let pings = self.n_ping + other.n_ping;
        if pings > 0 {
            self.ping_ms = (self.ping_ms * f64::from(self.n_ping) + other.ping_ms * f64::from(other.n_ping)) / f64::from(pings);
        }
        self.n_ping = pings;
        self.plugins_max = self.plugins_max.max(other.plugins_max);
        self.streams_max = self.streams_max.max(other.streams_max);
        self.consumers_max = self.consumers_max.max(other.consumers_max);
        self.n += other.n;
        self.n_up = ups;
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Cause {
    Unreachable,
    Slow,
    Restart,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Incident {
    pub start_ms: i64,
    pub end_ms: Option<i64>,
    pub cause: Cause,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Range {
    #[serde(rename = "24h")]
    Day,
    #[serde(rename = "7d")]
    Week,
    #[serde(rename = "30d")]
    Month,
    #[serde(rename = "90d")]
    Quarter,
}

impl Range {
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "24h" => Some(Self::Day),
            "7d" => Some(Self::Week),
            "30d" => Some(Self::Month),
            "90d" => Some(Self::Quarter),
            _ => None,
        }
    }

    pub fn span_ms(self) -> i64 {
        match self {
            Self::Day => DAY_MS,
            Self::Week => 7 * DAY_MS,
            Self::Month => 30 * DAY_MS,
            Self::Quarter => 90 * DAY_MS,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Peaks {
    pub plugins: f64,
    pub streams: f64,
    pub consumers: f64,
    pub events_in: f64,
    pub events_out: f64,
    pub latency_ms: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Day {
    pub start_ms: i64,
    pub uptime: Option<f64>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WatchdogFacts {
    pub version: &'static str,
    pub started_at_ms: i64,
    pub last_probe_ms: Option<i64>,
    pub last_probe_ok: Option<bool>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct History {
    pub schema: u32,
    pub range: Range,
    pub from_ms: i64,
    pub to_ms: i64,
    pub uptime: Option<f64>,
    pub peaks: Peaks,
    pub samples: Vec<Sample>,
    pub days: Vec<Day>,
    pub watchdog: WatchdogFacts,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Incidents {
    pub schema: u32,
    pub incidents: Vec<Incident>,
    pub watchdog: WatchdogFacts,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sample_round_trips_through_json() {
        let reading = Reading { latency_ms: 3.5, plugins: 4.0, streams: 2.0, ..Reading::default() };
        let sample = Sample::up(1_000, &reading);
        let json = serde_json::to_string(&sample).expect("a sample serializes");
        let back: Sample = serde_json::from_str(&json).expect("a sample parses");
        assert_eq!(sample, back);
    }

    #[test]
    fn incident_cause_is_a_closed_set() {
        let ok: Incident = serde_json::from_str(r#"{"startMs":1,"endMs":null,"cause":"restart"}"#).expect("a known cause parses");
        assert_eq!(ok.cause, Cause::Restart);
        assert!(serde_json::from_str::<Incident>(r#"{"startMs":1,"endMs":null,"cause":"meteor"}"#).is_err());
    }

    #[test]
    fn range_parses_only_the_four_spans() {
        assert_eq!(Range::parse("7d"), Some(Range::Week));
        assert_eq!(Range::parse("1y"), None);
    }

    #[test]
    fn merge_weights_figures_by_reachable_samples() {
        let mut a = Sample::up(0, &Reading { plugins: 2.0, ..Reading::default() });
        a.merge(&Sample::up(10, &Reading { plugins: 4.0, ..Reading::default() }));
        a.merge(&Sample::down(20));
        assert_eq!((a.n, a.n_up), (3, 2));
        assert!((a.plugins - 3.0).abs() < f64::EPSILON);
        assert!((a.plugins_max - 4.0).abs() < f64::EPSILON);
    }

    #[test]
    fn ping_averages_only_probes_that_carried_one() {
        let mut a = Sample::up(0, &Reading { ping_ms: Some(10.0), ..Reading::default() });
        a.merge(&Sample::up(10, &Reading { ping_ms: None, ..Reading::default() }));
        a.merge(&Sample::up(20, &Reading { ping_ms: Some(20.0), ..Reading::default() }));
        assert_eq!(a.n_ping, 2);
        assert!((a.ping_ms - 15.0).abs() < f64::EPSILON);
    }
}
