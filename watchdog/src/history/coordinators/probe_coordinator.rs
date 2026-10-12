use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use crate::history::probes::counter_probe::CounterProbe;
use crate::history::stores::probe_store::Store;
use crate::history::types::probe_types::{Cause, Incident, Reading, Sample, WatchdogFacts};

pub const FAILURES_TO_OPEN: u32 = 3;
pub const SLOW_PROBES_TO_OPEN: u32 = 3;
pub const SLOW_MS: f64 = 1_000.0;
const STOP_CHECK: Duration = Duration::from_millis(250);

pub struct Watch {
    pub store: Mutex<Store>,
    pub facts: Mutex<WatchdogFacts>,
}

#[derive(Debug, Default, PartialEq)]
pub struct Observation {
    pub sample: Sample,
    pub changes: Vec<Incident>,
}

#[derive(Debug, Default)]
pub struct Tracker {
    failures: u32,
    first_failure: Option<i64>,
    slow: u32,
    first_slow: Option<i64>,
    started_at: Option<i64>,
    open: Vec<Incident>,
}

impl Tracker {
    pub fn resume(open: Vec<Incident>) -> Self {
        Self { open, ..Self::default() }
    }

    fn is_open(&self, cause: Cause) -> bool {
        self.open.iter().any(|i| i.cause == cause)
    }

    fn open_incident(&mut self, start_ms: i64, cause: Cause, changes: &mut Vec<Incident>) {
        if self.is_open(cause) {
            return;
        }
        let incident = Incident { start_ms, end_ms: None, cause };
        self.open.push(incident);
        changes.push(incident);
    }

    fn close_incident(&mut self, cause: Cause, end_ms: i64, changes: &mut Vec<Incident>) {
        if let Some(pos) = self.open.iter().position(|i| i.cause == cause) {
            let mut incident = self.open.remove(pos);
            incident.end_ms = Some(end_ms);
            changes.push(incident);
        }
    }

    pub fn observe(&mut self, now: i64, result: &Result<Reading, String>) -> Observation {
        let mut changes = Vec::new();
        let sample = match result {
            Err(_) => {
                self.failures += 1;
                let first = *self.first_failure.get_or_insert(now);
                if self.failures >= FAILURES_TO_OPEN {
                    self.open_incident(first, Cause::Unreachable, &mut changes);
                }
                Sample::down(now)
            }
            Ok(reading) => {
                self.failures = 0;
                self.first_failure = None;
                self.close_incident(Cause::Unreachable, now, &mut changes);

                if let Some(previous) = self.started_at.replace(reading.started_at_ms)
                    && previous != reading.started_at_ms
                {
                    changes.push(Incident { start_ms: reading.started_at_ms, end_ms: Some(reading.started_at_ms), cause: Cause::Restart });
                }

                if reading.latency_ms >= SLOW_MS {
                    self.slow += 1;
                    let first = *self.first_slow.get_or_insert(now);
                    if self.slow >= SLOW_PROBES_TO_OPEN {
                        self.open_incident(first, Cause::Slow, &mut changes);
                    }
                } else {
                    self.slow = 0;
                    self.first_slow = None;
                    self.close_incident(Cause::Slow, now, &mut changes);
                }
                Sample::up(now, reading)
            }
        };
        Observation { sample, changes }
    }
}

pub fn now_ms() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX))
}

fn log(subject: &str, state: &str) {
    eprintln!("clansocket-watchdog: {subject}: {state}");
}

pub fn run(watch: &Watch, probe: &CounterProbe, interval: Duration, stop: &AtomicBool) {
    let open = watch.store.lock().map(|s| s.open_incidents()).unwrap_or_default();
    let mut tracker = Tracker::resume(open);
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
            for incident in &observation.changes {
                let state = if incident.end_ms.is_some() { "closed" } else { "opened" };
                log("incident", &format!("{:?} {state}", incident.cause).to_lowercase());
                if let Err(err) = store.record_incident(*incident, now) {
                    log("store", &format!("incident write failed: {err}"));
                }
            }
        }
        if let Ok(mut facts) = watch.facts.lock() {
            facts.last_probe_ms = Some(now);
            facts.last_probe_ok = Some(ok);
        }

        let mut waited = Duration::ZERO;
        while waited < interval && !stop.load(Ordering::Relaxed) {
            thread::sleep(STOP_CHECK.min(interval - waited));
            waited += STOP_CHECK;
        }
    }
    log("probe", "stopped");
}

#[cfg(test)]
mod tests {
    use super::*;

    fn up(started: i64, latency: f64) -> Result<Reading, String> {
        Ok(Reading { started_at_ms: started, latency_ms: latency, ..Reading::default() })
    }

    fn down() -> Result<Reading, String> {
        Err("connection refused".to_owned())
    }

    fn run_script(script: &[Result<Reading, String>]) -> Vec<Incident> {
        let mut tracker = Tracker::default();
        let mut changes = Vec::new();
        for (i, result) in script.iter().enumerate() {
            changes.extend(tracker.observe(i64::try_from(i).expect("a step fits") * 10, result).changes);
        }
        changes
    }

    #[test]
    fn three_failures_open_an_outage_and_the_next_success_closes_it() {
        let changes = run_script(&[up(1, 5.0), down(), down(), down(), down(), up(1, 5.0)]);
        assert_eq!(
            changes,
            vec![
                Incident { start_ms: 10, end_ms: None, cause: Cause::Unreachable },
                Incident { start_ms: 10, end_ms: Some(50), cause: Cause::Unreachable },
            ]
        );
    }

    #[test]
    fn two_failures_open_nothing() {
        assert!(run_script(&[up(1, 5.0), down(), down(), up(1, 5.0)]).is_empty());
    }

    #[test]
    fn a_new_start_time_marks_a_restart() {
        let changes = run_script(&[up(1, 5.0), up(1, 5.0), up(70, 5.0)]);
        assert_eq!(changes, vec![Incident { start_ms: 70, end_ms: Some(70), cause: Cause::Restart }]);
    }

    #[test]
    fn slow_answers_open_a_slow_incident() {
        let changes = run_script(&[up(1, 5.0), up(1, 1_500.0), up(1, 1_500.0), up(1, 1_500.0), up(1, 5.0)]);
        assert_eq!(
            changes,
            vec![
                Incident { start_ms: 10, end_ms: None, cause: Cause::Slow },
                Incident { start_ms: 10, end_ms: Some(40), cause: Cause::Slow },
            ]
        );
    }

    #[test]
    fn an_outage_open_at_shutdown_closes_after_resume() {
        let mut tracker = Tracker::resume(vec![Incident { start_ms: 5, end_ms: None, cause: Cause::Unreachable }]);
        let changes = tracker.observe(100, &up(1, 5.0)).changes;
        assert_eq!(changes, vec![Incident { start_ms: 5, end_ms: Some(100), cause: Cause::Unreachable }]);
    }
}
