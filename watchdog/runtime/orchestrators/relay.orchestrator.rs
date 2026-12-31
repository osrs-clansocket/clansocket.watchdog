use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::Duration;

use crate::clock_reader::now_ms;
use crate::history_types::WatchdogFacts;
use crate::incident_rule::{Observation, Tracker};
use crate::process_signal::{ALIVE, READY};
use crate::relay_reader::CounterProbe;
use crate::store_writer::Store;

const STOP_CHECK: Duration = Duration::from_millis(250);
const STORE_BROKEN: &str = "a thread stopped while it held the store";
const FACTS_BROKEN: &str = "a thread stopped while it held the facts";

pub struct Watch {
    pub store: Mutex<Store>,
    pub facts: Mutex<WatchdogFacts>,
}

pub fn log(subject: &str, state: &str) {
    eprintln!("clansocket.watchdog: {subject}: {state}");
}

fn kept(store: &mut Store, now: i64, observation: &Observation, started_at: Option<i64>) {
    if let Err(err) = store.append(observation.sample) {
        log("store", &format!("append failed: {err}"));
    }
    if let Some(started_at) = started_at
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

struct Round<'a> {
    watch: &'a Watch,
    probe: &'a CounterProbe,
    tracker: Tracker,
    reachable: Option<bool>,
}

impl Round<'_> {
    fn taken(&mut self, now: i64) -> Result<(), &'static str> {
        let (result, counts) = match self.probe.read() {
            Ok((reading, counts)) => (Ok(reading), Some((reading.started_at_ms, counts))),
            Err(err) => (Err(err), None),
        };
        let ok = result.is_ok();
        if self.reachable != Some(ok) {
            match &result {
                Ok(_) => log("relay", "reachable"),
                Err(err) => log("relay", &format!("unreachable: {err}")),
            }
            self.reachable = Some(ok);
        }
        let observation = self.tracker.observe(now, &result);
        let mut store = self.watch.store.lock().map_err(|_| STORE_BROKEN)?;
        kept(&mut store, now, &observation, self.tracker.started_at());
        if let Some((started_at, counts)) = counts
            && let Err(err) = store.record_counts(started_at, counts)
        {
            log("store", &format!("totals write failed: {err}"));
        }
        drop(store);
        let mut facts = self.watch.facts.lock().map_err(|_| FACTS_BROKEN)?;
        facts.last_probe_ms = Some(now);
        facts.last_probe_ok = Some(ok);
        drop(facts);
        Ok(())
    }
}

struct Ending<'a>(&'a AtomicBool);

impl Drop for Ending<'_> {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Relaxed);
    }
}

pub fn run(
    watch: &Watch,
    probe: &CounterProbe,
    interval: Duration,
    stop: &AtomicBool,
    mut told: impl FnMut(&str),
) -> Result<(), &'static str> {
    let _ending = Ending(stop);
    let mut is_ready = false;
    let held = watch.store.lock().map_err(|_| STORE_BROKEN)?;
    let (open, started_at) = (held.open_incidents(), held.started_at());
    drop(held);
    let mut round = Round {
        watch,
        probe,
        tracker: Tracker::resume(open, started_at),
        reachable: None,
    };
    let mut is_timed = true;

    while !stop.load(Ordering::Relaxed) {
        match now_ms() {
            Ok(now) => {
                is_timed = true;
                round.taken(now)?;
                if !is_ready {
                    is_ready = true;
                    told(READY);
                }
            }
            Err(err) if is_timed => {
                is_timed = false;
                log(
                    "clock",
                    &format!("{err}. No round is kept until it gives a time"),
                );
            }
            Err(_) => {}
        }
        told(ALIVE);

        let mut waited = Duration::ZERO;
        while waited < interval && !stop.load(Ordering::Relaxed) {
            thread::sleep(STOP_CHECK.min(interval.saturating_sub(waited)));
            waited += STOP_CHECK;
        }
    }
    log("probe", "stopped");
    Ok(())
}

#[cfg(test)]
#[path = "../tests/relay.notice.test.rs"]
mod notice_tests;
