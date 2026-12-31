use std::fs::{self, File};
use std::io;
use std::path::{Path, PathBuf};

use durability::sweep;

use crate::clock_reader::now_ms;
use crate::clock_rule::Clock;
use crate::figure_types::{Counts, Tally};
use crate::history_types::{DAY_MS, MINUTE_MS};
use crate::incident_types::Incident;
use crate::sample_types::Sample;
use crate::sample_writer::{COMPACT_SLACK_MS, add, fold_older, read, rewrite, timed, unfolded};

pub const RAW_KEEP_MS: i64 = DAY_MS;
pub const MINUTE_KEEP_MS: i64 = 7 * DAY_MS;
pub const HISTORY_KEEP_MS: i64 = 90 * DAY_MS;
pub const TEN_MINUTES_MS: i64 = 10 * MINUTE_MS;

pub const RAW_FILE: &str = "raw.ndjson";
const MINUTE_FILE: &str = "minute.ndjson";
const TEN_MINUTE_FILE: &str = "ten-minute.ndjson";
const INCIDENT_FILE: &str = "incidents.ndjson";
const START_FILE: &str = "start.ndjson";
const TALLY_FILE: &str = "totals.ndjson";
const FORM_FILE: &str = "form.ndjson";
pub const STORE_FORM: u32 = 1;
const WRITE_PROBE: &str = ".write-probe";

pub struct Store {
    clock: Clock,
    dir: PathBuf,
    raw: Vec<Sample>,
    minute: Vec<Sample>,
    ten_minute: Vec<Sample>,
    incidents: Vec<Incident>,
    unwritten: Vec<(Incident, i64)>,
    started_at: Option<i64>,
    tally: Option<Tally>,
}

impl Store {
    pub fn open(dir: &Path) -> io::Result<Self> {
        fs::create_dir_all(dir)?;
        let mut names = Vec::new();
        for entry in fs::read_dir(dir)? {
            names.push(entry?.file_name().to_string_lossy().into_owned());
        }
        sweep(dir, &names)?;
        let probe = dir.join(WRITE_PROBE);
        File::create(&probe)?;
        fs::remove_file(probe)?;
        let form_path = dir.join(FORM_FILE);
        match read::<u32>(&form_path)?.last().copied() {
            Some(form) if form > STORE_FORM => {
                let state = format!(
                    "the store holds form {form}, and this revision reads forms up to {STORE_FORM}"
                );
                return Err(io::Error::new(io::ErrorKind::InvalidData, state));
            }
            Some(form) if form == STORE_FORM => {}
            _ => rewrite(&form_path, &[STORE_FORM])?,
        }

        let now = now_ms()?;
        let ten_minute = timed(&dir.join(TEN_MINUTE_FILE))?;
        let minute = unfolded(&dir.join(MINUTE_FILE), &ten_minute, TEN_MINUTES_MS, now)?;
        let raw = unfolded(&dir.join(RAW_FILE), &minute, MINUTE_MS, now)?;
        let times = raw
            .iter()
            .chain(&minute)
            .chain(&ten_minute)
            .map(|row| row.t);
        let newest = times.filter(|at| *at <= now).max();
        Ok(Self {
            clock: Clock::after(newest),
            dir: dir.to_path_buf(),
            raw,
            minute,
            ten_minute,
            incidents: read(&dir.join(INCIDENT_FILE))?,
            unwritten: Vec::new(),
            started_at: read::<i64>(&dir.join(START_FILE))?.last().copied(),
            tally: read::<Tally>(&dir.join(TALLY_FILE))?.pop(),
        })
    }

    pub fn started_at(&self) -> Option<i64> {
        self.started_at
    }

    pub fn record_start(&mut self, started_at: i64) -> io::Result<()> {
        if self.started_at == Some(started_at) {
            return Ok(());
        }
        rewrite(&self.dir.join(START_FILE), &[started_at])?;
        self.started_at = Some(started_at);
        Ok(())
    }

    pub fn tally(&self) -> Option<Tally> {
        self.tally.clone()
    }

    pub fn record_counts(&mut self, started_at: i64, counts: Counts) -> io::Result<()> {
        let next = match self.tally.clone() {
            Some(mut held) => {
                held.take(started_at, counts);
                held
            }
            None => Tally::begun(started_at, counts),
        };
        if self.tally.as_ref() != Some(&next) {
            rewrite(&self.dir.join(TALLY_FILE), std::slice::from_ref(&next))?;
            self.tally = Some(next);
        }
        Ok(())
    }

    pub fn append(&mut self, sample: Sample) -> io::Result<()> {
        add(&self.dir.join(RAW_FILE), &sample)?;
        let at = self.raw.partition_point(|row| row.t <= sample.t);
        self.raw.insert(at, sample);
        self.write_incidents()?;
        if self.clock.settles(sample.t) {
            return self.compact(sample.t);
        }
        Ok(())
    }

    fn compact(&mut self, now: i64) -> io::Result<()> {
        let raw_cutoff = now - RAW_KEEP_MS;
        if let Some((raw, minute)) = fold_older(&self.raw, &self.minute, raw_cutoff, MINUTE_MS) {
            rewrite(&self.dir.join(MINUTE_FILE), &minute)?;
            (self.raw, self.minute) = (raw, minute);
            rewrite(&self.dir.join(RAW_FILE), &self.raw)?;
        }
        let cutoff = now - MINUTE_KEEP_MS;
        if let Some((minute, ten)) =
            fold_older(&self.minute, &self.ten_minute, cutoff, TEN_MINUTES_MS)
        {
            rewrite(&self.dir.join(TEN_MINUTE_FILE), &ten)?;
            (self.minute, self.ten_minute) = (minute, ten);
            rewrite(&self.dir.join(MINUTE_FILE), &self.minute)?;
        }
        let horizon = now - HISTORY_KEEP_MS;
        if self
            .ten_minute
            .first()
            .is_some_and(|s| s.t < horizon - COMPACT_SLACK_MS)
        {
            let kept: Vec<Sample> = self
                .ten_minute
                .iter()
                .filter(|s| s.t >= horizon)
                .copied()
                .collect();
            rewrite(&self.dir.join(TEN_MINUTE_FILE), &kept)?;
            self.ten_minute = kept;
        }
        Ok(())
    }

    pub fn record_incident(&mut self, incident: Incident, now: i64) -> io::Result<()> {
        self.unwritten.push((incident, now));
        self.write_incidents()
    }

    fn write_incidents(&mut self) -> io::Result<()> {
        if self.unwritten.is_empty() {
            return Ok(());
        }
        let mut next = self.incidents.clone();
        for (incident, now) in &self.unwritten {
            self.place_incident(&mut next, *incident, *now);
        }
        rewrite(&self.dir.join(INCIDENT_FILE), &next)?;
        self.incidents = next;
        self.unwritten.clear();
        Ok(())
    }

    fn place_incident(&self, next: &mut Vec<Incident>, incident: Incident, now: i64) {
        match next
            .iter_mut()
            .find(|i| i.start_ms == incident.start_ms && i.cause == incident.cause)
        {
            Some(held) => *held = incident,
            None => next.push(incident),
        }
        if self.clock.is_settled() {
            let horizon = now - HISTORY_KEEP_MS;
            next.retain(|i| i.end_ms.is_none_or(|end| end >= horizon));
        }
    }

    pub fn open_incidents(&self) -> Vec<Incident> {
        self.incidents
            .iter()
            .filter(|i| i.end_ms.is_none())
            .copied()
            .collect()
    }

    pub fn incidents(&self) -> Vec<Incident> {
        let mut out = self.incidents.clone();
        out.sort_by_key(|i| std::cmp::Reverse(i.start_ms));
        out
    }

    pub fn samples(&self, from: i64, to: i64) -> Vec<Sample> {
        self.ten_minute
            .iter()
            .chain(&self.minute)
            .chain(&self.raw)
            .filter(|s| s.t >= from && s.t <= to)
            .copied()
            .collect()
    }

    #[cfg(test)]
    pub fn rows(&self) -> (usize, usize, usize) {
        (self.raw.len(), self.minute.len(), self.ten_minute.len())
    }
}

#[cfg(test)]
#[path = "../tests/store.test.rs"]
mod tests;

#[cfg(test)]
#[path = "../tests/store.clock.test.rs"]
mod clock_tests;

#[cfg(test)]
#[path = "../tests/store.incident.test.rs"]
mod incident_tests;
