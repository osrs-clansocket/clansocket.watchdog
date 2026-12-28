use super::*;
use std::sync::{Arc, Mutex};
use std::thread;

use crate::history_types::WatchdogFacts;
use crate::relay_orchestrator::run;
use crate::relay_reader::CounterProbe;
use crate::sample_types::Sample;
use crate::store_writer::Store;

type Outcome<T = ()> = Result<T, Box<dyn std::error::Error + Send + Sync>>;

const RELAY_CONSTANTS: &str = "../relay/core/constants/protocol_constants.go";

#[test]
fn the_client_header_is_the_one_the_relay_declares() -> Outcome {
    let place = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(RELAY_CONSTANTS);
    let source = std::fs::read_to_string(place)?;
    let quoted = |name: &str| source.contains(&format!("\"{name}\""));
    assert!(
        quoted(CLIENT_HEADER),
        "the relay declares no header {CLIENT_HEADER}"
    );
    assert!(
        !quoted("X-Clansocket-Caller"),
        "a planted header name is found"
    );
    Ok(())
}

fn watched(name: &str) -> Outcome<(Arc<Watch>, std::path::PathBuf)> {
    let dir = std::env::temp_dir().join(format!(
        "clansocket.watchdog-listener-{name}-{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    let mut store = Store::open(&dir)?;
    let now = now_ms()?;
    store.append(Sample::down(now - 20_000))?;
    let watch = Arc::new(Watch {
        store: Mutex::new(store),
        facts: Mutex::new(WatchdogFacts {
            version: "test",
            started_at_ms: now,
            last_probe_ms: Some(now),
            last_probe_ok: Some(false),
        }),
    });
    Ok((watch, dir))
}

fn broken<T: Send>(lock: &Mutex<T>) {
    let ended = thread::scope(|scope| {
        let holder = scope.spawn(|| {
            let _held = lock.lock();
            panic!("a planted stop beside a held lock");
        });
        holder.join().is_err()
    });
    assert!(ended && lock.is_poisoned());
}

#[test]
fn a_lock_a_stopped_thread_held_ends_the_watch_and_the_server() -> Outcome {
    let probe = CounterProbe::new("http://127.0.0.1:1", Duration::from_secs(1));
    let interval = Duration::from_secs(60);
    for (name, holds_the_store) in [("store", true), ("facts", false)] {
        let (watch, dir) = watched(name)?;
        if holds_the_store {
            broken(&watch.store);
        } else {
            broken(&watch.facts);
        }
        let stop = AtomicBool::new(false);
        let ended = run(&watch, &probe, interval, &stop, || {});
        assert!(ended.is_err_and(|reason| reason.contains(name)));
        assert!(stop.load(Ordering::Relaxed));
        std::fs::remove_dir_all(dir)?;
    }
    Ok(())
}

fn serve_scratch(name: &str) -> Outcome<(String, Arc<AtomicBool>, std::path::PathBuf)> {
    let (watch, dir) = watched(name)?;
    let server = Server::http("127.0.0.1:0")?;
    let addr = server
        .server_addr()
        .to_ip()
        .ok_or("the server has no address")?;
    let stop = Arc::new(AtomicBool::new(false));
    let flag = Arc::clone(&stop);
    thread::spawn(move || serve(&server, &watch, &flag));
    Ok((format!("http://{addr}"), stop, dir))
}

fn status_of(agent: &ureq::Agent, url: &str) -> u16 {
    match agent.get(url).call() {
        Ok(response) => response.status().as_u16(),
        Err(ureq::Error::StatusCode(code)) => code,
        Err(err) => panic!("the request failed: {err}"),
    }
}

#[test]
fn the_routes_answer_while_the_relay_is_down() -> Outcome {
    let (base, stop, dir) = serve_scratch("routes")?;
    let agent = ureq::Agent::new_with_defaults();

    let history: serde_json::Value = agent
        .get(format!("{base}{HISTORY_PATH}?range=7d"))
        .call()?
        .body_mut()
        .read_json()?;
    assert_eq!(history["schema"], 1);
    assert_eq!(history["range"], "7d");
    assert_eq!(history["uptime"], 0.0);
    assert_eq!(history["watchdog"]["version"], "test");
    assert_eq!(history["watchdog"]["lastProbeOk"], false);

    let incidents: serde_json::Value = agent
        .get(format!("{base}{INCIDENTS_PATH}"))
        .call()?
        .body_mut()
        .read_json()?;
    assert_eq!(incidents["schema"], 1);

    assert_eq!(
        status_of(&agent, &format!("{base}{HISTORY_PATH}?range=1y")),
        400
    );
    assert_eq!(status_of(&agent, &format!("{base}/v1/other")), 404);
    match agent.post(format!("{base}{HISTORY_PATH}")).send_empty() {
        Err(ureq::Error::StatusCode(code)) => assert_eq!(code, 405),
        other => panic!("taken: {other:?}"),
    }
    stop.store(true, Ordering::Relaxed);
    std::fs::remove_dir_all(dir)?;
    Ok(())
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
fn an_ipv6_visitor_is_counted_apart_from_the_relay() {
    let relay = IpAddr::from([127, 0, 0, 1]);
    let network = |fourth: u16| IpAddr::from([0x2001, 0xdb8, 1, fourth, 0, 0, 0, 0]);
    assert_eq!(caller(relay, Some("2001:db8:1:2::/64")), network(2));
    assert_eq!(caller(relay, Some("2001:db8:1:3::/64")), network(3));
    assert_eq!(caller(relay, Some("/64")), relay);
}
