use std::io;
use std::path::Path;

use durability::{Rights, append_line, read_lines, replace};
use serde::Serialize;
use serde::de::DeserializeOwned;

use crate::sample_types::Sample;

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

pub fn append_folded(path: &Path, tier: &mut Vec<Sample>, folded: Vec<Sample>) -> io::Result<()> {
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
