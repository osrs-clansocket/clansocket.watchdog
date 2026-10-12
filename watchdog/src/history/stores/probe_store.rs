use std::fs::{self, File, OpenOptions};
use std::io::{self, BufRead, BufReader, Write};
use std::path::{Path, PathBuf};

use serde::Serialize;
use serde::de::DeserializeOwned;

use crate::history::types::probe_types::{DAY_MS, HOUR_MS, Incident, MINUTE_MS, Sample};

pub const RAW_KEEP_MS: i64 = DAY_MS;
pub const MINUTE_KEEP_MS: i64 = 7 * DAY_MS;
pub const HISTORY_KEEP_MS: i64 = 90 * DAY_MS;
pub const COMPACT_SLACK_MS: i64 = HOUR_MS;
pub const TEN_MINUTES_MS: i64 = 10 * MINUTE_MS;

const RAW_FILE: &str = "raw.ndjson";
const MINUTE_FILE: &str = "minute.ndjson";
const TEN_MINUTE_FILE: &str = "ten-minute.ndjson";
const INCIDENT_FILE: &str = "incidents.ndjson";
const TEMP_SUFFIX: &str = "tmp";
const WRITE_PROBE: &str = ".write-probe";

pub struct Store {
    dir: PathBuf,
    raw: Vec<Sample>,
    minute: Vec<Sample>,
    ten_minute: Vec<Sample>,
    incidents: Vec<Incident>,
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
        })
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
    let mut folded: Vec<Sample> = Vec::new();
    for sample in tier.drain(..split) {
        let start = sample.t - sample.t.rem_euclid(bucket_ms);
        match folded.last_mut() {
            Some(bucket) if bucket.t == start => bucket.merge(&sample),
            _ => folded.push(Sample { t: start, ..sample }),
        }
    }
    Some(folded)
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
    let file = match File::open(path) {
        Ok(file) => file,
        Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(err) => return Err(err),
    };
    let lines: Vec<String> = BufReader::new(file).lines().collect::<io::Result<_>>()?;
    let last = lines.len().saturating_sub(1);
    let mut out = Vec::with_capacity(lines.len());
    for (i, line) in lines.iter().enumerate() {
        match serde_json::from_str(line) {
            Ok(value) => out.push(value),
            Err(_) if i == last => {}
            Err(err) => return Err(io::Error::new(io::ErrorKind::InvalidData, format!("{}:{}: {err}", path.display(), i + 1))),
        }
    }
    Ok(out)
}

fn append_line<T: Serialize>(path: &Path, value: &T) -> io::Result<()> {
    let mut line = serde_json::to_vec(value).map_err(io::Error::other)?;
    line.push(b'\n');
    let mut file = OpenOptions::new().create(true).append(true).open(path)?;
    file.write_all(&line)?;
    file.sync_data()
}

fn rewrite<T: Serialize>(path: &Path, values: &[T]) -> io::Result<()> {
    let temp = path.with_extension(TEMP_SUFFIX);
    {
        let mut file = File::create(&temp)?;
        for value in values {
            let mut line = serde_json::to_vec(value).map_err(io::Error::other)?;
            line.push(b'\n');
            file.write_all(&line)?;
        }
        file.sync_data()?;
    }
    fs::rename(temp, path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::history::types::probe_types::{Cause, Reading, SECOND_MS};

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("clansocket-watchdog-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        dir
    }

    fn reading() -> Reading {
        Reading { latency_ms: 2.0, plugins: 3.0, streams: 1.0, ..Reading::default() }
    }

    #[test]
    fn the_series_survives_a_restart() {
        let dir = scratch("restart");
        let mut store = Store::open(&dir).expect("the store opens");
        for i in 0..5 {
            store.append(Sample::up(i * 10 * SECOND_MS, &reading())).expect("a sample appends");
        }
        drop(store);

        let reopened = Store::open(&dir).expect("the store reopens");
        assert_eq!(reopened.samples(0, i64::MAX).len(), 5);
        fs::remove_dir_all(dir).expect("the scratch store is removed");
    }

    #[test]
    fn tiers_stay_within_their_bounds_over_ninety_days() {
        let dir = scratch("tiers");
        let mut store = Store::open(&dir).expect("the store opens");
        let step = 30 * MINUTE_MS;
        let end = 91 * DAY_MS;
        let mut t = 0;
        while t <= end {
            store.append(Sample::up(t, &reading())).expect("a sample appends");
            t += step;
        }

        let (raw, minute, ten) = store.rows();
        let per = |span: i64, bucket: i64| usize::try_from((span + COMPACT_SLACK_MS) / bucket + 2).expect("a row bound fits");
        assert!(raw <= per(RAW_KEEP_MS, step), "raw holds {raw} rows");
        assert!(minute <= per(MINUTE_KEEP_MS - RAW_KEEP_MS, step), "minute holds {minute} rows");
        assert!(ten <= per(HISTORY_KEEP_MS - MINUTE_KEEP_MS, TEN_MINUTES_MS), "ten-minute holds {ten} rows");

        let oldest = store.samples(0, i64::MAX).first().map(|s| s.t).expect("samples remain");
        assert!(oldest >= end - HISTORY_KEEP_MS - COMPACT_SLACK_MS, "the oldest sample is {oldest}");

        let total: u32 = store.samples(end - DAY_MS * 30, end).iter().map(|s| s.n).sum();
        assert!(total > 0);
        fs::remove_dir_all(dir).expect("the scratch store is removed");
    }

    #[test]
    #[ignore = "writes a full 90-day store for the memory and query bench"]
    fn fill_a_full_store() {
        let dir = PathBuf::from(std::env::var("CLANSOCKET_WATCHDOG_BENCH_STORE").expect("CLANSOCKET_WATCHDOG_BENCH_STORE names the bench store"));
        fs::create_dir_all(&dir).expect("the bench store exists");
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| i64::try_from(d.as_millis()).expect("a time fits")).expect("the clock is set");
        let tier = |from: i64, to: i64, step: i64| -> Vec<Sample> {
            (0..).map(|i| from + i * step).take_while(|t| *t < to).map(|t| Sample::up(t, &reading())).collect()
        };
        rewrite(&dir.join(TEN_MINUTE_FILE), &tier(now - HISTORY_KEEP_MS, now - MINUTE_KEEP_MS, TEN_MINUTES_MS)).expect("the ten-minute tier is written");
        rewrite(&dir.join(MINUTE_FILE), &tier(now - MINUTE_KEEP_MS, now - RAW_KEEP_MS, MINUTE_MS)).expect("the minute tier is written");
        rewrite(&dir.join(RAW_FILE), &tier(now - RAW_KEEP_MS, now, 10 * SECOND_MS)).expect("the raw tier is written");
        let (raw, minute, ten) = Store::open(&dir).expect("the bench store opens").rows();
        assert_eq!((raw, minute, ten), (8_640, 8_640, 11_952));
    }

    #[test]
    fn a_leftover_temp_file_is_removed_on_open() {
        let dir = scratch("temp");
        fs::create_dir_all(&dir).expect("the scratch dir exists");
        fs::write(dir.join("raw.tmp"), b"half").expect("a temp file is planted");
        Store::open(&dir).expect("the store opens");
        assert!(!dir.join("raw.tmp").exists());
        fs::remove_dir_all(dir).expect("the scratch store is removed");
    }

    #[test]
    fn a_torn_last_line_is_dropped_and_a_torn_middle_line_fails() {
        let dir = scratch("torn");
        fs::create_dir_all(&dir).expect("the scratch dir exists");
        let good = serde_json::to_string(&Sample::down(1)).expect("a sample serializes");
        fs::write(dir.join(RAW_FILE), format!("{good}\n{{\"t\":")).expect("a torn file is planted");
        assert_eq!(Store::open(&dir).expect("a torn tail opens").samples(0, i64::MAX).len(), 1);

        fs::write(dir.join(RAW_FILE), format!("{{\"t\":\n{good}\n")).expect("a corrupt file is planted");
        assert!(Store::open(&dir).is_err());
        fs::remove_dir_all(dir).expect("the scratch store is removed");
    }

    #[test]
    fn an_incident_is_updated_in_place() {
        let dir = scratch("incident");
        let mut store = Store::open(&dir).expect("the store opens");
        store.record_incident(Incident { start_ms: 5, end_ms: None, cause: Cause::Unreachable }, 10).expect("an incident opens");
        store.record_incident(Incident { start_ms: 5, end_ms: Some(9), cause: Cause::Unreachable }, 10).expect("an incident closes");
        let reopened = Store::open(&dir).expect("the store reopens");
        assert_eq!(reopened.incidents(), vec![Incident { start_ms: 5, end_ms: Some(9), cause: Cause::Unreachable }]);
        assert!(reopened.open_incidents().is_empty());
        fs::remove_dir_all(dir).expect("the scratch store is removed");
    }
}
