use std::time::{Duration, Instant};

use serde::Deserialize;

use crate::history::types::probe_types::Reading;

const STATS_PATH: &str = "/v1/stats";

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Stats {
    relay: Relay,
    live: Live,
    latency: Latency,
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
        let agent: ureq::Agent = ureq::Agent::config_builder().timeout_global(Some(timeout)).build().into();
        Self { agent, url: format!("{}{STATS_PATH}", relay.trim_end_matches('/')) }
    }

    pub fn read(&self) -> Result<Reading, String> {
        let started = Instant::now();
        let stats: Stats = self
            .agent
            .get(&self.url)
            .call()
            .map_err(|err| err.to_string())?
            .body_mut()
            .read_json()
            .map_err(|err| err.to_string())?;
        Ok(Reading {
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
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::thread;

    const STATS: &str = r#"{"schema":1,"relay":{"version":"test","startedAtMs":42},"live":{"pluginsOnline":3,"streamsOpen":2,"consumersOnline":1,"eventsInPerSecond":4.5,"eventsOutPerSecond":9,"bytesInPerSecond":100,"bytesOutPerSecond":200,"clansLive":1},"latency":{"pluginPingP50Ms":null},"mix":{}}"#;

    fn fake_relay(body: &'static str) -> String {
        let server = tiny_http::Server::http("127.0.0.1:0").expect("the fake relay binds");
        let addr = server.server_addr().to_ip().expect("the fake relay has an address");
        thread::spawn(move || {
            if let Ok(request) = server.recv() {
                let _ = request.respond(tiny_http::Response::from_string(body));
            }
        });
        format!("http://{addr}")
    }

    #[test]
    fn a_live_relay_reads_with_a_missing_ping() {
        let reading = CounterProbe::new(&fake_relay(STATS), Duration::from_secs(2)).read().expect("the stats decode");
        assert_eq!(reading.started_at_ms, 42);
        assert!((reading.plugins - 3.0).abs() < f64::EPSILON);
        assert_eq!(reading.ping_ms, None);
    }

    const LEAKY_STATS: &str = r#"{"schema":1,"relay":{"version":"PrivacyProbeClan","startedAtMs":42},"live":{"pluginsOnline":1,"streamsOpen":1,"consumersOnline":1,"eventsInPerSecond":1,"eventsOutPerSecond":1,"bytesInPerSecond":1,"bytesOutPerSecond":1,"clan":"PrivacyProbeClan","rsn":"ProbeRsn"},"latency":{"pluginPingP50Ms":1},"mix":{"PrivacyProbeClan":1},"members":["ProbeRsn","probehash"]}"#;

    fn leaks(text: &str) -> Vec<&'static str> {
        let folded = text.to_lowercase();
        ["PrivacyProbeClan", "ProbeRsn", "probehash"].into_iter().filter(|probe| folded.contains(&probe.to_lowercase())).collect()
    }

    #[test]
    fn a_sample_keeps_no_name_the_relay_sends() {
        assert_eq!(leaks(LEAKY_STATS).len(), 3, "the planted body carries every probe string");
        let reading = CounterProbe::new(&fake_relay(LEAKY_STATS), Duration::from_secs(2)).read().expect("the stats decode");
        let stored = serde_json::to_string(&crate::history::types::probe_types::Sample::up(1, &reading)).expect("a sample serializes");
        assert!(leaks(&stored).is_empty(), "the stored sample carries {:?}: {stored}", leaks(&stored));
    }

    #[test]
    fn a_closed_port_is_a_failed_probe() {
        let addr = tiny_http::Server::http("127.0.0.1:0").expect("a port binds").server_addr().to_ip().expect("the port has an address");
        assert!(CounterProbe::new(&format!("http://{addr}"), Duration::from_secs(1)).read().is_err());
    }
}
