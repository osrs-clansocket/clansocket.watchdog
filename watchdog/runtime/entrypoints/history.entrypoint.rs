#[path = "../throttling/address.throttling.rs"]
mod address_throttling;
#[path = "../readers/clock.reader.rs"]
mod clock_reader;
#[path = "../../core/rules/clock.rule.rs"]
mod clock_rule;
#[path = "../../core/rules/figure.rule.rs"]
mod figure_rule;
#[path = "../../core/types/figure.types.rs"]
mod figure_types;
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
#[path = "../writers/sample.writer.rs"]
mod sample_writer;
#[path = "../writers/store.writer.rs"]
mod store_writer;

use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use clock_reader::now_ms;
use history_types::WatchdogFacts;
use invocation::{
    Command, Exit, Fault, Flag, Kind, Setting, Values, passed, read_arguments, read_settings,
};
use relay_orchestrator::{Watch, log};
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
const SETTINGS: [Setting; 4] = [
    needed(RELAY_VAR),
    needed(ADDR_VAR),
    needed(STORE_VAR),
    NOTICE,
];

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
        notice: settings
            .text(process_signal::SOCKET_VAR)
            .ok()
            .map(str::to_string),
    })
}

fn shown(faults: &[Fault]) -> Vec<String> {
    faults.iter().map(ToString::to_string).collect()
}

fn fail(subject: &str, state: &str) -> Exit {
    log(subject, state);
    Exit::Broken
}

fn refused(subject: &str, faults: &[String]) -> Exit {
    for fault in faults {
        log(subject, fault);
    }
    Exit::Refused
}

fn told(socket: Option<&str>, state: &str) {
    let Some(socket) = socket else {
        return;
    };
    match process_signal::notify(socket, state) {
        Ok(()) if state == process_signal::READY => log("systemd", "ready after the first probe"),
        Ok(()) => {}
        Err(err) => log("systemd", &format!("notice {state} failed: {err}")),
    }
}

fn main() -> Exit {
    let given = match arguments() {
        Ok(given) => given,
        Err(faults) => return refused("arguments", &faults),
    };
    if given.is_on(VERSION_FLAG) {
        println!("clansocket.watchdog {VERSION}");
        return Exit::Passed;
    }
    begun(given.is_on(CHECK_FLAG))
}

fn begun(is_checked: bool) -> Exit {
    let cfg = match config() {
        Ok(cfg) => cfg,
        Err(faults) => return refused("config", &faults),
    };
    if is_checked {
        println!("clansocket.watchdog: config: valid");
        return Exit::Passed;
    }

    let store = match Store::open(&cfg.store) {
        Ok(store) => store,
        Err(err) => {
            return fail("store", &format!("{}: {err}", cfg.store.display()));
        }
    };
    let server = match tiny_http::Server::http(&cfg.addr) {
        Ok(server) => server,
        Err(err) => return fail("server", &format!("{}: {err}", cfg.addr)),
    };

    let started_at_ms = match now_ms() {
        Ok(now) => now,
        Err(err) => return fail("clock", &err.to_string()),
    };

    let stop = Arc::new(AtomicBool::new(false));
    for signal in [signal_hook::consts::SIGTERM, signal_hook::consts::SIGINT] {
        if let Err(err) = signal_hook::flag::register(signal, Arc::clone(&stop)) {
            return fail("signals", &err.to_string());
        }
    }

    let watch = Arc::new(Watch {
        store: Mutex::new(store),
        facts: Mutex::new(WatchdogFacts {
            version: VERSION,
            started_at_ms,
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
            let told = |state: &str| told(notice.as_deref(), state);
            relay_orchestrator::run(&watch, &probe, PROBE_INTERVAL, &stop, told)
        })
    };

    log("server", &format!("listening on {}", cfg.addr));
    history_endpoint::serve(&server, &watch, &stop);
    let ended = prober.join().unwrap_or(Err("the probe thread panicked"));
    if let Err(reason) = ended {
        return fail("probe", reason);
    }
    log("server", "stopped");
    Exit::Passed
}

#[cfg(test)]
#[path = "../tests/setting.test.rs"]
mod tests;
