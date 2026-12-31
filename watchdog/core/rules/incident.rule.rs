use crate::incident_types::{Cause, Incident};
use crate::sample_types::{Reading, Sample};

pub const FAILURES_TO_OPEN: u32 = 3;
pub const SLOW_PROBES_TO_OPEN: u32 = 3;
pub const SLOW_MS: f64 = 1_000.0;

#[derive(Debug, Default, PartialEq)]
pub struct Observation {
    pub sample: Sample,
    pub changes: Vec<Incident>,
}

#[derive(Debug, Default)]
struct Streak {
    count: u32,
    first: Option<i64>,
}

impl Streak {
    fn hit(&mut self, now: i64, threshold: u32) -> Option<i64> {
        self.count += 1;
        let first = *self.first.get_or_insert(now);
        (self.count >= threshold).then_some(first)
    }

    fn reset(&mut self) {
        self.count = 0;
        self.first = None;
    }
}

#[derive(Debug, Default)]
pub struct Tracker {
    failures: Streak,
    slow: Streak,
    started_at: Option<i64>,
    open: Vec<Incident>,
}

impl Tracker {
    pub fn resume(open: Vec<Incident>, started_at: Option<i64>) -> Self {
        Self {
            started_at,
            open,
            ..Self::default()
        }
    }

    pub fn started_at(&self) -> Option<i64> {
        self.started_at
    }

    fn is_open(&self, cause: Cause) -> bool {
        self.open.iter().any(|i| i.cause == cause)
    }

    fn open_incident(&mut self, start_ms: i64, cause: Cause, changes: &mut Vec<Incident>) {
        if self.is_open(cause) {
            return;
        }
        let incident = Incident {
            start_ms,
            end_ms: None,
            cause,
        };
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
                if let Some(first) = self.failures.hit(now, FAILURES_TO_OPEN) {
                    self.open_incident(first, Cause::Unreachable, &mut changes);
                }
                Sample::down(now)
            }
            Ok(reading) => {
                self.failures.reset();
                self.close_incident(Cause::Unreachable, now, &mut changes);

                if let Some(previous) = self.started_at.replace(reading.started_at_ms)
                    && previous != reading.started_at_ms
                {
                    changes.push(Incident {
                        start_ms: reading.started_at_ms,
                        end_ms: Some(reading.started_at_ms),
                        cause: Cause::Restart,
                    });
                }

                if reading.latency_ms >= SLOW_MS {
                    if let Some(first) = self.slow.hit(now, SLOW_PROBES_TO_OPEN) {
                        self.open_incident(first, Cause::Slow, &mut changes);
                    }
                } else {
                    self.slow.reset();
                    self.close_incident(Cause::Slow, now, &mut changes);
                }
                Sample::up(now, reading)
            }
        };
        Observation { sample, changes }
    }
}

#[cfg(test)]
#[path = "../tests/incident.test.rs"]
mod tests;

#[cfg(test)]
#[path = "../tests/incident.vocabulary.test.rs"]
mod vocabulary_tests;
