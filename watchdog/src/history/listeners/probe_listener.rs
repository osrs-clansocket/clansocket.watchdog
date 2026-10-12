use std::collections::HashMap;
use std::net::IpAddr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use serde::Serialize;
use tiny_http::{Header, Method, Request, Response, Server};

use crate::history::coordinators::probe_coordinator::{Watch, now_ms};
use crate::history::reporters::probe_reporter;
use crate::history::types::probe_types::Range;

const RECV_TIMEOUT: Duration = Duration::from_millis(250);
const BURST: f64 = 30.0;
const REFILL_PER_SECOND: f64 = 1.0;
const LIMITER_IDLE: Duration = Duration::from_secs(600);
const HISTORY_PATH: &str = "/v1/history";
const INCIDENTS_PATH: &str = "/v1/incidents";
const RANGE_PARAM: &str = "range=";
const CLIENT_HEADER: &str = "X-Clansocket-Client";

fn caller(peer: IpAddr, client: Option<&str>) -> IpAddr {
    if !peer.is_loopback() {
        return peer;
    }
    client.and_then(|value| value.trim().parse().ok()).unwrap_or(peer)
}

fn client_header(request: &Request) -> Option<&str> {
    request.headers().iter().find(|h| h.field.equiv(CLIENT_HEADER)).map(|h| h.value.as_str())
}

struct Limiter {
    buckets: HashMap<IpAddr, (f64, Instant)>,
}

impl Limiter {
    fn allow(&mut self, ip: IpAddr, now: Instant) -> bool {
        self.buckets.retain(|_, (_, last)| now.duration_since(*last) < LIMITER_IDLE);
        let (tokens, last) = self.buckets.entry(ip).or_insert((BURST, now));
        *tokens = (*tokens + now.duration_since(*last).as_secs_f64() * REFILL_PER_SECOND).min(BURST);
        *last = now;
        if *tokens < 1.0 {
            return false;
        }
        *tokens -= 1.0;
        true
    }
}

fn header(name: &str, value: &str) -> Header {
    Header::from_bytes(name.as_bytes(), value.as_bytes()).expect("a static header is valid")
}

fn status(code: u16) -> Response<std::io::Cursor<Vec<u8>>> {
    Response::from_string("").with_status_code(code)
}

fn json<T: Serialize>(value: &T) -> Response<std::io::Cursor<Vec<u8>>> {
    match serde_json::to_string(value) {
        Ok(body) => Response::from_string(body).with_header(header("Content-Type", "application/json")),
        Err(_) => status(500),
    }
}

fn range_of(url: &str) -> Option<Range> {
    let query = url.split_once('?').map_or("", |(_, q)| q);
    query.split('&').find_map(|pair| pair.strip_prefix(RANGE_PARAM)).map_or(Some(Range::Day), Range::parse)
}

fn answer(watch: &Watch, request: &Request) -> Response<std::io::Cursor<Vec<u8>>> {
    if *request.method() != Method::Get {
        return status(405);
    }
    let url = request.url();
    let path = url.split_once('?').map_or(url, |(p, _)| p);
    let Ok(facts) = watch.facts.lock().map(|f| f.clone()) else {
        return status(500);
    };
    let Ok(store) = watch.store.lock() else {
        return status(500);
    };
    match path {
        HISTORY_PATH => match range_of(url) {
            Some(range) => json(&probe_reporter::history(&store, range, now_ms(), facts)),
            None => status(400),
        },
        INCIDENTS_PATH => json(&probe_reporter::incidents(&store, facts)),
        _ => status(404),
    }
}

pub fn serve(server: &Server, watch: &Watch, stop: &AtomicBool) {
    let mut limiter = Limiter { buckets: HashMap::new() };
    while !stop.load(Ordering::Relaxed) {
        let request = match server.recv_timeout(RECV_TIMEOUT) {
            Ok(Some(request)) => request,
            Ok(None) => continue,
            Err(err) => {
                eprintln!("clansocket-watchdog: server: {err}");
                continue;
            }
        };
        let allowed = request.remote_addr().is_none_or(|addr| limiter.allow(caller(addr.ip(), client_header(&request)), Instant::now()));
        let response = if allowed { answer(watch, &request) } else { status(429) };
        let response = response
            .with_header(header("Access-Control-Allow-Origin", "*"))
            .with_header(header("Access-Control-Allow-Methods", "GET"))
            .with_header(header("Cache-Control", "no-store"))
            .with_header(header("X-Content-Type-Options", "nosniff"));
        let _ = request.respond(response);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};
    use std::thread;

    use crate::history::stores::probe_store::Store;
    use crate::history::types::probe_types::{Sample, WatchdogFacts};

    fn serve_scratch(name: &str) -> (String, Arc<AtomicBool>) {
        let dir = std::env::temp_dir().join(format!("clansocket-watchdog-listener-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut store = Store::open(&dir).expect("the store opens");
        let now = now_ms();
        store.append(Sample::down(now - 20_000)).expect("a failed probe is stored");
        let watch = Arc::new(Watch {
            store: Mutex::new(store),
            facts: Mutex::new(WatchdogFacts { version: "test", started_at_ms: now, last_probe_ms: Some(now), last_probe_ok: Some(false) }),
        });
        let server = Server::http("127.0.0.1:0").expect("the server binds");
        let addr = server.server_addr().to_ip().expect("the server has an address");
        let stop = Arc::new(AtomicBool::new(false));
        let flag = Arc::clone(&stop);
        thread::spawn(move || serve(&server, &watch, &flag));
        (format!("http://{addr}"), stop)
    }

    fn status_of(agent: &ureq::Agent, url: &str) -> u16 {
        match agent.get(url).call() {
            Ok(response) => response.status().as_u16(),
            Err(ureq::Error::StatusCode(code)) => code,
            Err(err) => panic!("the request failed: {err}"),
        }
    }

    #[test]
    fn the_routes_answer_while_the_relay_is_down() {
        let (base, stop) = serve_scratch("routes");
        let agent = ureq::Agent::new_with_defaults();

        let history: serde_json::Value = agent.get(format!("{base}{HISTORY_PATH}?range=7d")).call().expect("history answers").body_mut().read_json().expect("history is json");
        assert_eq!(history["schema"], 1);
        assert_eq!(history["range"], "7d");
        assert_eq!(history["uptime"], 0.0);
        assert_eq!(history["watchdog"]["version"], "test");
        assert_eq!(history["watchdog"]["lastProbeOk"], false);

        let incidents: serde_json::Value = agent.get(format!("{base}{INCIDENTS_PATH}")).call().expect("incidents answer").body_mut().read_json().expect("incidents are json");
        assert_eq!(incidents["schema"], 1);

        assert_eq!(status_of(&agent, &format!("{base}{HISTORY_PATH}?range=1y")), 400);
        assert_eq!(status_of(&agent, &format!("{base}/v1/other")), 404);
        stop.store(true, Ordering::Relaxed);
    }

    #[test]
    fn the_range_defaults_to_a_day_and_refuses_an_unknown_span() {
        assert_eq!(range_of("/v1/history"), Some(Range::Day));
        assert_eq!(range_of("/v1/history?range=30d"), Some(Range::Month));
        assert_eq!(range_of("/v1/history?range=1y"), None);
    }

    #[test]
    fn the_relay_names_the_caller_and_a_remote_peer_cannot() {
        let relay = IpAddr::from([127, 0, 0, 1]);
        let visitor = IpAddr::from([198, 51, 100, 7]);
        assert_eq!(caller(relay, Some("198.51.100.7")), visitor);
        assert_eq!(caller(relay, Some("not an address")), relay);
        assert_eq!(caller(relay, None), relay);
        assert_eq!(caller(visitor, Some("203.0.113.9")), visitor);
    }

    #[test]
    fn an_address_is_limited_after_its_burst() {
        let mut limiter = Limiter { buckets: HashMap::new() };
        let ip = IpAddr::from([127, 0, 0, 1]);
        let now = Instant::now();
        let allowed = (0..40).filter(|_| limiter.allow(ip, now)).count();
        assert_eq!(allowed, 30);
    }
}
