use std::fs::{File, OpenOptions};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::Path;

use crate::readers::line::BREAK;
use crate::resolvers::lock::{CLAIMS, reaches};
use crate::types::fault::Fault;
use crate::writers::file::{OWNER, flushed, restricted};

pub(crate) const BLOCK: usize = 4096;

fn claimed(path: &Path) -> io::Result<Option<File>> {
    for _ in 0..CLAIMS {
        let mut options = OpenOptions::new();
        restricted(&mut options, OWNER);
        let file = options
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(path)?;
        file.lock()?;
        if reaches(path, &file)? {
            return Ok(Some(file));
        }
    }
    Ok(None)
}

fn after_break(file: &mut File, length: u64) -> io::Result<u64> {
    let mut block = [0; BLOCK];
    let most = u64::try_from(BLOCK).map_err(io::Error::other)?;
    let mut end = length;
    while end > 0 {
        let start = end.saturating_sub(most);
        let size = usize::try_from(end - start).map_err(io::Error::other)?;
        let part = &mut block[..size];
        file.seek(SeekFrom::Start(start))?;
        file.read_exact(part)?;
        if let Some(at) = part.iter().rposition(|byte| *byte == BREAK) {
            return Ok(start + u64::try_from(at).map_err(io::Error::other)? + 1);
        }
        end = start;
    }
    Ok(0)
}

fn settled(file: &mut File, whole: impl Fn(&str) -> bool) -> io::Result<u64> {
    let length = file.metadata()?.len();
    let start = after_break(file, length)?;
    if start == length {
        return Ok(length);
    }
    let mut end = Vec::new();
    file.seek(SeekFrom::Start(start))?;
    file.read_to_end(&mut end)?;
    if str::from_utf8(&end).is_ok_and(whole) {
        file.write_all(&[BREAK])?;
        return Ok(length + 1);
    }
    file.set_len(start)?;
    Ok(start)
}

fn written(file: &mut File, start: u64, line: &str) -> io::Result<()> {
    let mut bytes = line.as_bytes().to_vec();
    bytes.push(BREAK);
    file.seek(SeekFrom::Start(start))?;
    file.write_all(&bytes)?;
    file.sync_data()
}

fn added(path: &Path, file: &mut File, line: &str, whole: impl Fn(&str) -> bool) -> io::Result<()> {
    let start = settled(file, whole)?;
    if start == 0 {
        flushed(path)?;
    }
    written(file, start, line).inspect_err(|_| {
        let _ = file.set_len(start);
    })
}

pub fn append(path: &Path, line: &str, whole: impl Fn(&str) -> bool) -> Result<(), Fault> {
    if line.as_bytes().contains(&BREAK) {
        return Err(Fault::Joined {
            path: path.to_path_buf(),
        });
    }
    let Some(mut file) = claimed(path).map_err(Fault::at(path))? else {
        return Err(Fault::Replaced {
            path: path.to_path_buf(),
        });
    };
    added(path, &mut file, line, whole).map_err(Fault::at(path))
}
