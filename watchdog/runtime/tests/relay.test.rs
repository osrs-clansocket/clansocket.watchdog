use super::*;
use std::error::Error;
use std::thread;

type Failure = Box<dyn Error + Send + Sync>;
type Outcome = Result<(), Failure>;

const STATS: &str = r#"{"schema":1,"relay":{"version":"test","startedAtMs":42},"live":{"pluginsOnline":3,"streamsOpen":2,"consumersOnline":1,"eventsInPerSecond":4.5,"eventsOutPerSecond":9,"bytesInPerSecond":100,"bytesOutPerSecond":200,"clansLive":1},"latency":{"pluginPingP50Ms":null},"mix":{}}"#;

fn fake_relay(body: &'static str) -> Result<String, Failure> {
    let server = tiny_http::Server::http("127.0.0.1:0")?;
    let addr = server
        .server_addr()
        .to_ip()
        .ok_or("the fake relay has no address")?;
    thread::spawn(move || {
        if let Ok(request) = server.recv() {
            let _ = request.respond(tiny_http::Response::from_string(body));
        }
    });
    Ok(format!("http://{addr}"))
}

#[test]
fn a_live_relay_reads_with_a_missing_ping() -> Outcome {
    let probe = CounterProbe::new(&fake_relay(STATS)?, Duration::from_secs(2));
    let (reading, counts) = probe.read()?;
    assert_eq!(counts, Counts::default());
    let told = Reading {
        latency_ms: reading.latency_ms,
        started_at_ms: 42,
        plugins: 3.0,
        streams: 2.0,
        consumers: 1.0,
        events_in: 4.5,
        events_out: 9.0,
        bytes_in: 100.0,
        bytes_out: 200.0,
        ping_ms: None,
    };
    assert_eq!(reading, told);
    Ok(())
}

const LEAKY_STATS: &str = r#"{"schema":1,"relay":{"version":"PrivacyProbeClan","startedAtMs":42},"live":{"pluginsOnline":1,"streamsOpen":1,"consumersOnline":1,"eventsInPerSecond":1,"eventsOutPerSecond":1,"bytesInPerSecond":1,"bytesOutPerSecond":1,"clan":"PrivacyProbeClan","rsn":"ProbeRsn"},"latency":{"pluginPingP50Ms":1},"mix":{"PrivacyProbeClan":1},"members":["ProbeRsn","probehash"]}"#;

fn leaks(text: &str) -> Vec<&'static str> {
    let folded = text.to_lowercase();
    ["PrivacyProbeClan", "ProbeRsn", "probehash"]
        .into_iter()
        .filter(|probe| folded.contains(&probe.to_lowercase()))
        .collect()
}

#[test]
fn a_sample_keeps_no_name_the_relay_sends() -> Outcome {
    assert_eq!(
        leaks(LEAKY_STATS).len(),
        3,
        "the planted body carries every probe string"
    );
    let probe = CounterProbe::new(&fake_relay(LEAKY_STATS)?, Duration::from_secs(2));
    let (reading, counts) = probe.read()?;
    let sample = serde_json::to_string(&crate::sample_types::Sample::up(1, &reading))?;
    let stored = format!("{sample}{}", serde_json::to_string(&counts)?);
    assert_eq!(
        leaks(&stored),
        Vec::<&str>::new(),
        "the stored sample carries a probe string: {stored}"
    );
    Ok(())
}

const CONTRACT: &str = "../relay/presentation/assets/protocol.generated.json";

fn contract_body(rows: &serde_json::Value) -> serde_json::Value {
    let mut body = serde_json::Map::new();
    let fields = rows
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|row| row.get("field")?.as_str());
    let mut paths: Vec<&str> = fields.collect();
    paths.sort_by_key(|path| std::cmp::Reverse(path.matches('.').count()));
    'paths: for path in paths {
        let mut parts: Vec<&str> = path.split('.').collect();
        let Some(last) = parts.pop() else { continue };
        let mut level = &mut body;
        for part in parts {
            let entry = level
                .entry(part)
                .or_insert_with(|| serde_json::Value::Object(serde_json::Map::new()));
            if !entry.is_object() {
                *entry = serde_json::Value::Object(serde_json::Map::new());
            }
            let Some(inner) = entry.as_object_mut() else {
                continue 'paths;
            };
            level = inner;
        }
        level.entry(last).or_insert(serde_json::Value::from(1));
    }
    serde_json::Value::Object(body)
}

#[test]
fn every_figure_the_watchdog_reads_is_one_the_relay_contract_writes() -> Outcome {
    let place = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(CONTRACT);
    let contract: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(place)?)?;
    let rows = contract
        .get("stats")
        .ok_or("the contract holds no stats rows")?;
    let body = contract_body(rows);
    serde_json::from_value::<Stats>(body.clone())?;
    let renamed = serde_json::to_string(&body)?.replace("pluginsOnline", "pluginsConnected");
    assert!(
        serde_json::from_str::<Stats>(&renamed).is_err(),
        "a renamed field still reads"
    );
    Ok(())
}

#[test]
fn a_closed_port_is_a_failed_probe() -> Outcome {
    let addr = tiny_http::Server::http("127.0.0.1:0")?
        .server_addr()
        .to_ip()
        .ok_or("the port has no address")?;
    assert!(
        CounterProbe::new(&format!("http://{addr}"), Duration::from_secs(1))
            .read()
            .is_err()
    );
    Ok(())
}
