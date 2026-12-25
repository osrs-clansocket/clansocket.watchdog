use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::Path;

use serde::Serialize;
use serde::de::DeserializeOwned;

pub const TEMP_SUFFIX: &str = "tmp";
const NEWLINE: char = '\n';

pub fn read_lines<T: DeserializeOwned>(path: &Path) -> io::Result<Vec<T>> {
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
            Err(err) => {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    format!("{}:{}: {err}", path.display(), i + 1),
                ));
            }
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

pub fn append_line<T: Serialize>(path: &Path, value: &T) -> io::Result<()> {
    let bytes = line(value)?;
    let mut file = OpenOptions::new().create(true).append(true).open(path)?;
    file.write_all(&bytes)?;
    file.sync_data()
}

pub fn rewrite<T: Serialize>(path: &Path, values: &[T]) -> io::Result<()> {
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
#[path = "../tests/line.test.rs"]
mod tests;
