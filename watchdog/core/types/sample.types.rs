use serde::{Deserialize, Serialize};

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
        Self {
            t,
            n: 1,
            ..Self::default()
        }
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
            self.ping_ms = (self.ping_ms * f64::from(self.n_ping)
                + other.ping_ms * f64::from(other.n_ping))
                / f64::from(pings);
        }
        self.n_ping = pings;
        self.plugins_max = self.plugins_max.max(other.plugins_max);
        self.streams_max = self.streams_max.max(other.streams_max);
        self.consumers_max = self.consumers_max.max(other.consumers_max);
        self.n += other.n;
        self.n_up = ups;
    }
}

pub fn series(samples: &[Sample], origin: i64, bucket_ms: i64) -> Vec<Sample> {
    let mut out: Vec<Sample> = Vec::new();
    for sample in samples {
        let start = origin + (sample.t - origin).div_euclid(bucket_ms) * bucket_ms;
        match out.last_mut() {
            Some(bucket) if bucket.t == start => bucket.merge(sample),
            _ => out.push(Sample {
                t: start,
                ..*sample
            }),
        }
    }
    out
}

#[cfg(test)]
#[path = "../tests/sample.test.rs"]
mod tests;
