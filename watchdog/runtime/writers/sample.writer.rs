use std::io;
use std::path::Path;

use durability::{Rights, append_line, read_lines, replace};
use serde::Serialize;
use serde::de::DeserializeOwned;

use crate::history_types::HOUR_MS;
use crate::sample_types::{Sample, series};

pub const COMPACT_SLACK_MS: i64 = HOUR_MS;

pub fn read<T: DeserializeOwned>(path: &Path) -> io::Result<Vec<T>> {
    Ok(read_lines(path, |line| serde_json::from_str(line))?.lines)
}

pub fn rewrite<T: Serialize>(path: &Path, values: &[T]) -> io::Result<()> {
    let mut text = String::new();
    for value in values {
        text.push_str(&serde_json::to_string(value).map_err(io::Error::other)?);
        text.push('\n');
    }
    replace(path, &text, Rights::Kept)?;
    Ok(())
}

pub fn timed(path: &Path) -> io::Result<Vec<Sample>> {
    let mut rows: Vec<Sample> = read(path)?;
    rows.sort_by_key(|row| row.t);
    Ok(rows)
}

pub fn unfolded(
    path: &Path,
    coarser: &[Sample],
    bucket_ms: i64,
    now: i64,
) -> io::Result<Vec<Sample>> {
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

pub fn add(path: &Path, sample: &Sample) -> io::Result<()> {
    let line = serde_json::to_string(sample).map_err(io::Error::other)?;
    append_line(path, &line, |held| {
        serde_json::from_str::<Sample>(held).is_ok()
    })?;
    Ok(())
}

pub fn fold_older(
    tier: &[Sample],
    coarser: &[Sample],
    cutoff: i64,
    bucket_ms: i64,
) -> Option<(Vec<Sample>, Vec<Sample>)> {
    if tier
        .first()
        .is_none_or(|s| s.t >= cutoff - COMPACT_SLACK_MS)
    {
        return None;
    }
    let edge = cutoff - cutoff.rem_euclid(bucket_ms);
    let (older, kept) = tier.split_at(tier.partition_point(|s| s.t < edge));
    Some((kept.to_vec(), folded(coarser, series(older, 0, bucket_ms))))
}

fn folded(tier: &[Sample], moved: Vec<Sample>) -> Vec<Sample> {
    let mut next = tier.to_vec();
    for sample in moved {
        let at = next.partition_point(|row| row.t < sample.t);
        match next.get_mut(at) {
            Some(held) if held.t == sample.t => held.merge(&sample),
            _ => next.insert(at, sample),
        }
    }
    next
}
