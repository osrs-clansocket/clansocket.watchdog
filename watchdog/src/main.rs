mod history {
    pub mod coordinators {
        pub mod probe_coordinator;
    }
    pub mod listeners {
        pub mod probe_listener;
    }
    pub mod probes {
        pub mod counter_probe;
    }
    pub mod reporters {
        pub mod probe_reporter;
    }
    pub mod stores {
        pub mod probe_store;
    }
    pub mod types {
        pub mod probe_types;
    }
}

use std::env;
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use history::coordinators::probe_coordinator::{self, Watch, now_ms};
use history::listeners::probe_listener;
use history::probes::counter_probe::CounterProbe;
use history::stores::probe_store::Store;
use history::types::probe_types::WatchdogFacts;

const VERSION: &str = env!("CARGO_PKG_VERSION");
const RELAY_VAR: &str = "CLANSOCKET_WATCHDOG_RELAY";
const ADDR_VAR: &str = "CLANSOCKET_WATCHDOG_ADDR";
const STORE_VAR: &str = "CLANSOCKET_WATCHDOG_STORE";
const PROBE_INTERVAL: Duration = Duration::from_secs(10);
const PROBE_TIMEOUT: Duration = Duration::from_secs(5);
const EXIT_CONFIG: u8 = 2;
const EXIT_RUNTIME: u8 = 1;

struct Config {
    relay: String,
    addr: String,
    store: PathBuf,
}

fn config() -> Result<Config, String> {
    let read = |name: &str| env::var(name).ok().filter(|v| !v.is_empty()).ok_or(format!("{name} is required"));
    let relay = read(RELAY_VAR)?;
    if !relay.starts_with("http://") && !relay.starts_with("https://") {
        return Err(format!("{RELAY_VAR} must be an http or https URL"));
    }
    Ok(Config { relay, addr: read(ADDR_VAR)?, store: PathBuf::from(read(STORE_VAR)?) })
}

fn fail(code: u8, subject: &str, state: &str) -> ExitCode {
    eprintln!("clansocket-watchdog: {subject}: {state}");
    ExitCode::from(code)
}

fn main() -> ExitCode {
    let flag = env::args().nth(1);
    if flag.as_deref() == Some("--version") {
        println!("clansocket-watchdog {VERSION}");
        return ExitCode::SUCCESS;
    }
    let cfg = match config() {
        Ok(cfg) => cfg,
        Err(err) => return fail(EXIT_CONFIG, "config", &err),
    };
    if flag.as_deref() == Some("--check-config") {
        println!("clansocket-watchdog: config: valid");
        return ExitCode::SUCCESS;
    }
    if let Some(other) = flag {
        return fail(EXIT_CONFIG, "arguments", &format!("unknown argument {other}"));
    }

    let store = match Store::open(&cfg.store) {
        Ok(store) => store,
        Err(err) => return fail(EXIT_RUNTIME, "store", &format!("{}: {err}", cfg.store.display())),
    };
    let server = match tiny_http::Server::http(&cfg.addr) {
        Ok(server) => server,
        Err(err) => return fail(EXIT_RUNTIME, "server", &format!("{}: {err}", cfg.addr)),
    };

    let stop = Arc::new(AtomicBool::new(false));
    for signal in [signal_hook::consts::SIGTERM, signal_hook::consts::SIGINT] {
        if let Err(err) = signal_hook::flag::register(signal, Arc::clone(&stop)) {
            return fail(EXIT_RUNTIME, "signals", &err.to_string());
        }
    }

    let watch = Arc::new(Watch {
        store: Mutex::new(store),
        facts: Mutex::new(WatchdogFacts { version: VERSION, started_at_ms: now_ms(), last_probe_ms: None, last_probe_ok: None }),
    });
    let probe = CounterProbe::new(&cfg.relay, PROBE_TIMEOUT);
    let prober = {
        let watch = Arc::clone(&watch);
        let stop = Arc::clone(&stop);
        thread::spawn(move || probe_coordinator::run(&watch, &probe, PROBE_INTERVAL, &stop))
    };

    eprintln!("clansocket-watchdog: server: listening on {}", cfg.addr);
    probe_listener::serve(&server, &watch, &stop);
    if prober.join().is_err() {
        return fail(EXIT_RUNTIME, "probe", "the probe thread panicked");
    }
    eprintln!("clansocket-watchdog: server: stopped");
    ExitCode::SUCCESS
}
