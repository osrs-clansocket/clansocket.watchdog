use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use crate::history_types::{SECOND_MS, WatchdogFacts};
use crate::incident_rule::Tracker;
use crate::relay_reader::CounterProbe;
use crate::store_writer::Store;

const STOP_CHECK: Duration = Duration::from_millis(250);

pub struct Watch {
    pub store: Mutex<Store>,
    pub facts: Mutex<WatchdogFacts>,
}

pub fn now_ms() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| {
        d.as_secs().cast_signed() * SECOND_MS + i64::from(d.subsec_millis())
    })
}

pub fn log(subject: &str, state: &str) {
    eprintln!("clansocket.watchdog: {subject}: {state}");
}

pub fn run(
    watch: &Watch,
    probe: &CounterProbe,
    interval: Duration,
    stop: &AtomicBool,
    ready: impl FnOnce(),
) {
    let mut ready = Some(ready);
    let (open, started_at) = watch
        .store
        .lock()
        .map_or_default(|s| (s.open_incidents(), s.started_at()));
    let mut tracker = Tracker::resume(open, started_at);
    let mut reachable: Option<bool> = None;

    while !stop.load(Ordering::Relaxed) {
        let now = now_ms();
        let result = probe.read();
        let ok = result.is_ok();
        if reachable != Some(ok) {
            match &result {
                Ok(_) => log("relay", "reachable"),
                Err(err) => log("relay", &format!("unreachable: {err}")),
            }
            reachable = Some(ok);
        }

        let observation = tracker.observe(now, &result);
        if let Ok(mut store) = watch.store.lock() {
            if let Err(err) = store.append(observation.sample) {
                log("store", &format!("append failed: {err}"));
            }
            if let Some(started_at) = tracker.started_at()
                && let Err(err) = store.record_start(started_at)
            {
                log("store", &format!("start write failed: {err}"));
            }
            for incident in &observation.changes {
                let state = if incident.end_ms.is_some() {
                    "closed"
                } else {
                    "opened"
                };
                log(
                    "incident",
                    &format!("{:?} {state}", incident.cause).to_lowercase(),
                );
                if let Err(err) = store.record_incident(*incident, now) {
                    log("store", &format!("incident write failed: {err}"));
                }
            }
        }
        if let Ok(mut facts) = watch.facts.lock() {
            facts.last_probe_ms = Some(now);
            facts.last_probe_ok = Some(ok);
        }
        if let Some(notice) = ready.take() {
            notice();
        }

        let mut waited = Duration::ZERO;
        while waited < interval && !stop.load(Ordering::Relaxed) {
            thread::sleep(STOP_CHECK.min(interval.saturating_sub(waited)));
            waited += STOP_CHECK;
        }
    }
    log("probe", "stopped");
}
