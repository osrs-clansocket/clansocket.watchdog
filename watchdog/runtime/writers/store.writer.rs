use std::fs::{self, File};
use std::io;
use std::path::{Path, PathBuf};

use durability::{Rights, append_line, read_lines, replace, sweep};
use serde::Serialize;
use serde::de::DeserializeOwned;

use crate::clock_reader::now_ms;
use crate::clock_rule::Clock;
use crate::history_types::{DAY_MS, HOUR_MS, MINUTE_MS};
use crate::incident_types::Incident;
use crate::sample_types::{Sample, series};

pub const RAW_KEEP_MS: i64 = DAY_MS;
pub const MINUTE_KEEP_MS: i64 = 7 * DAY_MS;
pub const HISTORY_KEEP_MS: i64 = 90 * DAY_MS;
pub const COMPACT_SLACK_MS: i64 = HOUR_MS;
pub const TEN_MINUTES_MS: i64 = 10 * MINUTE_MS;

pub const RAW_FILE: &str = "raw.ndjson";
const MINUTE_FILE: &str = "minute.ndjson";
const TEN_MINUTE_FILE: &str = "ten-minute.ndjson";
const INCIDENT_FILE: &str = "incidents.ndjson";
const START_FILE: &str = "start.ndjson";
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
    started_at: Option<i64>,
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
        let times = raw.iter().chain(&minute).chain(&ten_minute).map(|row| row.t);
        let newest = times.filter(|at| *at <= now).max();
        Ok(Self {
            clock: Clock::after(newest),
            dir: dir.to_path_buf(),
            raw,
            minute,
            ten_minute,
            incidents: read(&dir.join(INCIDENT_FILE))?,
            started_at: read::<i64>(&dir.join(START_FILE))?.last().copied(),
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

    pub fn append(&mut self, sample: Sample) -> io::Result<()> {
        add(&self.dir.join(RAW_FILE), &sample)?;
        let at = self.raw.partition_point(|row| row.t <= sample.t);
        self.raw.insert(at, sample);
        if self.clock.settles(sample.t) {
            return self.compact(sample.t);
        }
        Ok(())
    }

    fn compact(&mut self, now: i64) -> io::Result<()> {
        if let Some(moved) = fold_older(&mut self.raw, now - RAW_KEEP_MS, MINUTE_MS) {
            append_folded(&self.dir.join(MINUTE_FILE), &mut self.minute, moved)?;
            rewrite(&self.dir.join(RAW_FILE), &self.raw)?;
        }
        if let Some(moved) = fold_older(&mut self.minute, now - MINUTE_KEEP_MS, TEN_MINUTES_MS) {
            append_folded(&self.dir.join(TEN_MINUTE_FILE), &mut self.ten_minute, moved)?;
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
        let mut next = self.incidents.clone();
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
        rewrite(&self.dir.join(INCIDENT_FILE), &next)?;
        self.incidents = next;
        Ok(())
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

fn read<T: DeserializeOwned>(path: &Path) -> io::Result<Vec<T>> {
    Ok(read_lines(path, |line| serde_json::from_str(line))?.lines)
}

fn timed(path: &Path) -> io::Result<Vec<Sample>> {
    let mut rows: Vec<Sample> = read(path)?;
    rows.sort_by_key(|row| row.t);
    Ok(rows)
}

fn unfolded(path: &Path, coarser: &[Sample], bucket_ms: i64, now: i64) -> io::Result<Vec<Sample>> {
    let rows = timed(path)?;
    let mut ends = coarser.iter().rev().map(|row| row.t + bucket_ms);
    let Some(covered) = ends.find(|end| *end <= now) else {
        return Ok(rows);
    };
    let kept: Vec<Sample> = rows.iter().filter(|s| s.t >= covered).copied().collect();
    if kept.len() == rows.len() {
        return Ok(rows);
    }
    rewrite(path, &kept)?;
    Ok(kept)
}

fn add(path: &Path, sample: &Sample) -> io::Result<()> {
    let line = serde_json::to_string(sample).map_err(io::Error::other)?;
    append_line(path, &line, |held| {
        serde_json::from_str::<Sample>(held).is_ok()
    })?;
    Ok(())
}

fn rewrite<T: Serialize>(path: &Path, values: &[T]) -> io::Result<()> {
    let mut text = String::new();
    for value in values {
        text.push_str(&serde_json::to_string(value).map_err(io::Error::other)?);
        text.push('\n');
    }
    replace(path, &text, Rights::Kept)?;
    Ok(())
}

fn fold_older(tier: &mut Vec<Sample>, cutoff: i64, bucket_ms: i64) -> Option<Vec<Sample>> {
    if tier
        .first()
        .is_none_or(|s| s.t >= cutoff - COMPACT_SLACK_MS)
    {
        return None;
    }
    let edge = cutoff - cutoff.rem_euclid(bucket_ms);
    let split = tier.partition_point(|s| s.t < edge);
    let older: Vec<Sample> = tier.drain(..split).collect();
    Some(series(&older, 0, bucket_ms))
}

fn append_folded(path: &Path, tier: &mut Vec<Sample>, folded: Vec<Sample>) -> io::Result<()> {
    let mut is_merged = false;
    for sample in folded {
        let at = tier.partition_point(|row| row.t < sample.t);
        match tier.get_mut(at) {
            Some(held) if held.t == sample.t => {
                held.merge(&sample);
                is_merged = true;
            }
            _ => {
                if !is_merged {
                    add(path, &sample)?;
                }
                tier.insert(at, sample);
            }
        }
    }
    if is_merged {
        rewrite(path, tier)?;
    }
    Ok(())
}

#[cfg(test)]
#[path = "../tests/store.test.rs"]
mod tests;
