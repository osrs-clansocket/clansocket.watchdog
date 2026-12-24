use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use serde::Serialize;
use serde::de::DeserializeOwned;

use crate::history_types::{DAY_MS, HOUR_MS, MINUTE_MS};
use crate::incident_types::Incident;
use crate::sample_types::{Sample, series};

pub const RAW_KEEP_MS: i64 = DAY_MS;
pub const MINUTE_KEEP_MS: i64 = 7 * DAY_MS;
pub const HISTORY_KEEP_MS: i64 = 90 * DAY_MS;
pub const COMPACT_SLACK_MS: i64 = HOUR_MS;
pub const TEN_MINUTES_MS: i64 = 10 * MINUTE_MS;

const RAW_FILE: &str = "raw.ndjson";
const MINUTE_FILE: &str = "minute.ndjson";
const TEN_MINUTE_FILE: &str = "ten-minute.ndjson";
const INCIDENT_FILE: &str = "incidents.ndjson";
const START_FILE: &str = "start.ndjson";
const TEMP_SUFFIX: &str = "tmp";
const WRITE_PROBE: &str = ".write-probe";
const NEWLINE: char = '\n';

pub struct Store {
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
        for entry in fs::read_dir(dir)? {
            let path = entry?.path();
            if path.extension().is_some_and(|ext| ext == TEMP_SUFFIX) {
                fs::remove_file(path)?;
            }
        }
        let probe = dir.join(WRITE_PROBE);
        File::create(&probe)?;
        fs::remove_file(probe)?;

        Ok(Self {
            dir: dir.to_path_buf(),
            raw: read_lines(&dir.join(RAW_FILE))?,
            minute: read_lines(&dir.join(MINUTE_FILE))?,
            ten_minute: read_lines(&dir.join(TEN_MINUTE_FILE))?,
            incidents: read_lines(&dir.join(INCIDENT_FILE))?,
            started_at: read_lines::<i64>(&dir.join(START_FILE))?.last().copied(),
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
        append_line(&self.dir.join(RAW_FILE), &sample)?;
        self.raw.push(sample);
        self.compact(sample.t)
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
        if self.ten_minute.first().is_some_and(|s| s.t < horizon - COMPACT_SLACK_MS) {
            self.ten_minute.retain(|s| s.t >= horizon);
            rewrite(&self.dir.join(TEN_MINUTE_FILE), &self.ten_minute)?;
        }
        Ok(())
    }

    pub fn record_incident(&mut self, incident: Incident, now: i64) -> io::Result<()> {
        match self.incidents.iter_mut().find(|i| i.start_ms == incident.start_ms && i.cause == incident.cause) {
            Some(held) => *held = incident,
            None => self.incidents.push(incident),
        }
        let horizon = now - HISTORY_KEEP_MS;
        self.incidents.retain(|i| i.end_ms.is_none_or(|end| end >= horizon));
        rewrite(&self.dir.join(INCIDENT_FILE), &self.incidents)
    }

    pub fn open_incidents(&self) -> Vec<Incident> {
        self.incidents.iter().filter(|i| i.end_ms.is_none()).copied().collect()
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

fn fold_older(tier: &mut Vec<Sample>, cutoff: i64, bucket_ms: i64) -> Option<Vec<Sample>> {
    if tier.first().is_none_or(|s| s.t >= cutoff - COMPACT_SLACK_MS) {
        return None;
    }
    let edge = cutoff - cutoff.rem_euclid(bucket_ms);
    let split = tier.partition_point(|s| s.t < edge);
    let older: Vec<Sample> = tier.drain(..split).collect();
    Some(series(&older, 0, bucket_ms))
}

fn append_folded(path: &Path, tier: &mut Vec<Sample>, folded: Vec<Sample>) -> io::Result<()> {
    let mut merged_tail = false;
    for sample in folded {
        match tier.last_mut() {
            Some(last) if last.t == sample.t => {
                last.merge(&sample);
                merged_tail = true;
            }
            _ => {
                if !merged_tail {
                    append_line(path, &sample)?;
                }
                tier.push(sample);
            }
        }
    }
    if merged_tail {
        rewrite(path, tier)?;
    }
    Ok(())
}

fn read_lines<T: DeserializeOwned>(path: &Path) -> io::Result<Vec<T>> {
    let text = match fs::read_to_string(path) {
        Ok(text) => text,
        Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(err) => return Err(err),
    };
    let lines: Vec<&str> = text.split_inclusive(NEWLINE).collect();
    let last = lines.len().saturating_sub(1);
    let mut out = Vec::with_capacity(lines.len());
    let mut kept = 0;
    for (i, raw) in lines.iter().enumerate() {
        match serde_json::from_str(raw.strip_suffix(NEWLINE).unwrap_or(raw)) {
            Ok(value) => {
                out.push(value);
                kept += raw.len();
            }
            Err(_) if i == last => {}
            Err(err) => return Err(io::Error::new(io::ErrorKind::InvalidData, format!("{}:{}: {err}", path.display(), i + 1))),
        }
    }
    if kept < text.len() || (!text.is_empty() && !text.ends_with(NEWLINE)) {
        cut(path, &text[..kept])?;
    }
    Ok(out)
}

fn cut(path: &Path, whole: &str) -> io::Result<()> {
    let temp = path.with_extension(TEMP_SUFFIX);
    {
        let mut file = File::create(&temp)?;
        file.write_all(whole.as_bytes())?;
        if !whole.is_empty() && !whole.ends_with(NEWLINE) {
            file.write_all(b"\n")?;
        }
        file.sync_data()?;
    }
    fs::rename(temp, path)
}

fn line<T: Serialize>(value: &T) -> io::Result<Vec<u8>> {
    let mut line = serde_json::to_vec(value).map_err(io::Error::other)?;
    line.push(b'\n');
    Ok(line)
}

fn append_line<T: Serialize>(path: &Path, value: &T) -> io::Result<()> {
    let bytes = line(value)?;
    let mut file = OpenOptions::new().create(true).append(true).open(path)?;
    file.write_all(&bytes)?;
    file.sync_data()
}

fn rewrite<T: Serialize>(path: &Path, values: &[T]) -> io::Result<()> {
    let temp = path.with_extension(TEMP_SUFFIX);
    {
        let mut file = File::create(&temp)?;
        for value in values {
            file.write_all(&line(value)?)?;
        }
        file.sync_data()?;
    }
    fs::rename(temp, path)
}

#[cfg(test)]
#[path = "../tests/store.test.rs"]
mod tests;
