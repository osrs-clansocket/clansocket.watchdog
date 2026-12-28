use std::time::{Duration, Instant};

use serde::Deserialize;
use serde_json::Value;

use crate::figure_types::Counts;
use crate::sample_types::Reading;

const STATS_PATH: &str = "/v1/stats";

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Stats {
    relay: Relay,
    live: Live,
    latency: Latency,
    #[serde(default)]
    totals: Value,
    #[serde(default)]
    health: Value,
    #[serde(default)]
    mix: Value,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Relay {
    started_at_ms: i64,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Live {
    plugins_online: f64,
    streams_open: f64,
    consumers_online: f64,
    events_in_per_second: f64,
    events_out_per_second: f64,
    bytes_in_per_second: f64,
    bytes_out_per_second: f64,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Latency {
    plugin_ping_p50_ms: Option<f64>,
}

pub struct CounterProbe {
    agent: ureq::Agent,
    url: String,
}

impl CounterProbe {
    pub fn new(relay: &str, timeout: Duration) -> Self {
        let agent: ureq::Agent = ureq::Agent::config_builder()
            .timeout_global(Some(timeout))
            .build()
            .into();
        Self {
            agent,
            url: format!("{}{STATS_PATH}", relay.trim_end_matches('/')),
        }
    }

    pub fn read(&self) -> Result<(Reading, Counts), String> {
        let started = Instant::now();
        let stats: Stats = self
            .agent
            .get(&self.url)
            .call()
            .map_err(|err| err.to_string())?
            .body_mut()
            .read_json()
            .map_err(|err| err.to_string())?;
        let counts = Counts::read(&stats.totals, &stats.health, &stats.mix);
        let reading = Reading {
            latency_ms: started.elapsed().as_secs_f64() * 1_000.0,
            started_at_ms: stats.relay.started_at_ms,
            plugins: stats.live.plugins_online,
            streams: stats.live.streams_open,
            consumers: stats.live.consumers_online,
            events_in: stats.live.events_in_per_second,
            events_out: stats.live.events_out_per_second,
            bytes_in: stats.live.bytes_in_per_second,
            bytes_out: stats.live.bytes_out_per_second,
            ping_ms: stats.latency.plugin_ping_p50_ms,
        };
        Ok((reading, counts))
    }
}

#[cfg(test)]
#[path = "../tests/relay.test.rs"]
mod tests;
