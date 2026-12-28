#[path = "../throttling/address.throttling.rs"]
mod address_throttling;
#[path = "../endpoints/history.endpoint.rs"]
mod history_endpoint;
#[path = "../../core/reporters/history.reporter.rs"]
mod history_reporter;
#[path = "../../core/types/history.types.rs"]
mod history_types;
#[path = "../../core/rules/incident.rule.rs"]
mod incident_rule;
#[path = "../../core/types/incident.types.rs"]
mod incident_types;
#[path = "../signals/process.signal.rs"]
mod process_signal;
#[path = "../orchestrators/relay.orchestrator.rs"]
mod relay_orchestrator;
#[path = "../readers/relay.reader.rs"]
mod relay_reader;
#[path = "../../core/types/sample.types.rs"]
mod sample_types;
#[path = "../writers/store.writer.rs"]
mod store_writer;

use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use history_types::WatchdogFacts;
use invocation::{
    Command, Fault, Flag, Kind, Setting, Values, passed, read_arguments, read_settings,
};
use relay_orchestrator::{Watch, log, now_ms};
use relay_reader::CounterProbe;
use store_writer::Store;

const VERSION: &str = env!("CARGO_PKG_VERSION");
const RELAY_VAR: &str = "CLANSOCKET_WATCHDOG_RELAY";
const ADDR_VAR: &str = "CLANSOCKET_WATCHDOG_ADDR";
const STORE_VAR: &str = "CLANSOCKET_WATCHDOG_STORE";
const VERSION_FLAG: &str = "version";
const CHECK_FLAG: &str = "check-config";
const PROBE_INTERVAL: Duration = Duration::from_secs(10);
const PROBE_TIMEOUT: Duration = Duration::from_secs(5);
const EXIT_CONFIG: u8 = 2;
const EXIT_RUNTIME: u8 = 1;

struct Config {
    relay: String,
    addr: String,
    store: PathBuf,
    notice: Option<String>,
}

const fn switch(name: &'static str) -> Flag<'static> {
    Flag {
        name,
        kind: Kind::Switch,
        required: false,
    }
}

const fn needed(name: &'static str) -> Setting {
    Setting {
        name,
        required: true,
        secret: false,
    }
}

const COMMAND: Command = Command {
    operands: &[],
    flags: &[switch(VERSION_FLAG), switch(CHECK_FLAG)],
    groups: &[],
};
const NOTICE: Setting = Setting {
    name: process_signal::SOCKET_VAR,
    required: false,
    secret: false,
};
const SETTINGS: [Setting; 4] = [needed(RELAY_VAR), needed(ADDR_VAR), needed(STORE_VAR), NOTICE];

fn arguments() -> Result<Values<'static>, Vec<String>> {
    let words = passed().map_err(|fault| vec![fault.to_string()])?;
    read_arguments(&COMMAND, &words).map_err(|faults| shown(&faults))
}

fn config() -> Result<Config, Vec<String>> {
    let settings = read_settings(&SETTINGS).map_err(|faults| shown(&faults))?;
    let text = |name: &str| {
        let held = settings.text(name).map(str::to_string);
        held.map_err(|fault| vec![fault.to_string()])
    };
    let relay = text(RELAY_VAR)?;
    if !relay.starts_with("http://") && !relay.starts_with("https://") {
        return Err(vec![format!("{RELAY_VAR} must be an http or https URL")]);
    }
    Ok(Config {
        relay,
        addr: text(ADDR_VAR)?,
        store: PathBuf::from(text(STORE_VAR)?),
        notice: settings.text(process_signal::SOCKET_VAR).ok().map(str::to_string),
    })
}

fn shown(faults: &[Fault]) -> Vec<String> {
    faults.iter().map(ToString::to_string).collect()
}

fn fail(code: u8, subject: &str, state: &str) -> ExitCode {
    log(subject, state);
    ExitCode::from(code)
}

fn refused(subject: &str, faults: &[String]) -> ExitCode {
    for fault in faults {
        log(subject, fault);
    }
    ExitCode::from(EXIT_CONFIG)
}

fn ready(socket: Option<&str>) {
    let Some(socket) = socket else {
        return;
    };
    match process_signal::notify(socket, process_signal::READY) {
        Ok(()) => log("systemd", "ready after the first probe"),
        Err(err) => log("systemd", &format!("notice failed: {err}")),
    }
}

fn main() -> ExitCode {
    let given = match arguments() {
        Ok(given) => given,
        Err(faults) => return refused("arguments", &faults),
    };
    if given.is_on(VERSION_FLAG) {
        println!("clansocket.watchdog {VERSION}");
        return ExitCode::SUCCESS;
    }
    let cfg = match config() {
        Ok(cfg) => cfg,
        Err(faults) => return refused("config", &faults),
    };
    if given.is_on(CHECK_FLAG) {
        println!("clansocket.watchdog: config: valid");
        return ExitCode::SUCCESS;
    }

    let store = match Store::open(&cfg.store) {
        Ok(store) => store,
        Err(err) => {
            return fail(
                EXIT_RUNTIME,
                "store",
                &format!("{}: {err}", cfg.store.display()),
            );
        }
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
        facts: Mutex::new(WatchdogFacts {
            version: VERSION,
            started_at_ms: now_ms(),
            last_probe_ms: None,
            last_probe_ok: None,
        }),
    });
    let probe = CounterProbe::new(&cfg.relay, PROBE_TIMEOUT);
    let notice = cfg.notice.clone();
    let prober = {
        let watch = Arc::clone(&watch);
        let stop = Arc::clone(&stop);
        thread::spawn(move || {
            let noticed = || ready(notice.as_deref());
            relay_orchestrator::run(&watch, &probe, PROBE_INTERVAL, &stop, noticed);
        })
    };

    log("server", &format!("listening on {}", cfg.addr));
    history_endpoint::serve(&server, &watch, &stop);
    if prober.join().is_err() {
        return fail(EXIT_RUNTIME, "probe", "the probe thread panicked");
    }
    log("server", "stopped");
    ExitCode::SUCCESS
}
