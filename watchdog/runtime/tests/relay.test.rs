use super::*;
use std::error::Error;
use std::thread;

type Failure = Box<dyn Error + Send + Sync>;
type Outcome = Result<(), Failure>;

const STATS: &str = r#"{"schema":1,"relay":{"version":"test","startedAtMs":42},"live":{"pluginsOnline":3,"streamsOpen":2,"consumersOnline":1,"eventsInPerSecond":4.5,"eventsOutPerSecond":9,"bytesInPerSecond":100,"bytesOutPerSecond":200,"clansLive":1},"latency":{"pluginPingP50Ms":null},"mix":{}}"#;

fn fake_relay(body: &'static str) -> Result<String, Failure> {
    let server = tiny_http::Server::http("127.0.0.1:0")?;
    let addr = server.server_addr().to_ip().ok_or("the fake relay has no address")?;
    thread::spawn(move || {
        if let Ok(request) = server.recv() {
            let _ = request.respond(tiny_http::Response::from_string(body));
        }
    });
    Ok(format!("http://{addr}"))
}

#[test]
fn a_live_relay_reads_with_a_missing_ping() -> Outcome {
    let reading = CounterProbe::new(&fake_relay(STATS)?, Duration::from_secs(2)).read()?;
    assert_eq!(reading.started_at_ms, 42);
    assert!((reading.plugins - 3.0).abs() < f64::EPSILON);
    assert_eq!(reading.ping_ms, None);
    Ok(())
}

const LEAKY_STATS: &str = r#"{"schema":1,"relay":{"version":"PrivacyProbeClan","startedAtMs":42},"live":{"pluginsOnline":1,"streamsOpen":1,"consumersOnline":1,"eventsInPerSecond":1,"eventsOutPerSecond":1,"bytesInPerSecond":1,"bytesOutPerSecond":1,"clan":"PrivacyProbeClan","rsn":"ProbeRsn"},"latency":{"pluginPingP50Ms":1},"mix":{"PrivacyProbeClan":1},"members":["ProbeRsn","probehash"]}"#;

fn leaks(text: &str) -> Vec<&'static str> {
    let folded = text.to_lowercase();
    ["PrivacyProbeClan", "ProbeRsn", "probehash"].into_iter().filter(|probe| folded.contains(&probe.to_lowercase())).collect()
}

#[test]
fn a_sample_keeps_no_name_the_relay_sends() -> Outcome {
    assert_eq!(leaks(LEAKY_STATS).len(), 3, "the planted body carries every probe string");
    let reading = CounterProbe::new(&fake_relay(LEAKY_STATS)?, Duration::from_secs(2)).read()?;
    let stored = serde_json::to_string(&crate::sample_types::Sample::up(1, &reading))?;
    assert_eq!(leaks(&stored), Vec::<&str>::new(), "the stored sample carries a probe string: {stored}");
    Ok(())
}

#[test]
fn a_closed_port_is_a_failed_probe() -> Outcome {
    let addr = tiny_http::Server::http("127.0.0.1:0")?.server_addr().to_ip().ok_or("the port has no address")?;
    assert!(CounterProbe::new(&format!("http://{addr}"), Duration::from_secs(1)).read().is_err());
    Ok(())
}
