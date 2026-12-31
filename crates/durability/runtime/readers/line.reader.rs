use std::fmt::Display;
use std::fs::File;
use std::io::{self, Read};
use std::path::Path;

use crate::readers::file::present;
use crate::types::fault::Fault;

pub(crate) const BREAK: u8 = b'\n';

#[derive(Debug, PartialEq, Eq)]
pub struct Record<T> {
    pub lines: Vec<T>,
    pub torn: Option<Vec<u8>>,
}

fn held(path: &Path) -> io::Result<Vec<u8>> {
    let Some(mut file) = present(File::open(path))? else {
        return Ok(Vec::new());
    };
    file.lock_shared()?;
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes)?;
    Ok(bytes)
}

fn parsed<T, E: Display>(bytes: &[u8], parse: impl Fn(&str) -> Result<T, E>) -> Result<T, String> {
    let text = str::from_utf8(bytes).map_err(|error| error.to_string())?;
    parse(text).map_err(|error| error.to_string())
}

pub fn read<T, E: Display>(
    path: &Path,
    parse: impl Fn(&str) -> Result<T, E>,
) -> Result<Record<T>, Fault> {
    let bytes = held(path).map_err(Fault::at(path))?;
    let last = bytes.iter().rposition(|byte| *byte == BREAK);
    let (whole, end) = match last {
        Some(at) => (bytes.get(..at), bytes.get(at + 1..).unwrap_or_default()),
        None => (None, bytes.as_slice()),
    };
    let mut lines = Vec::new();
    let rows = whole
        .into_iter()
        .flat_map(|whole| whole.split(|byte| *byte == BREAK));
    for (at, row) in rows.enumerate() {
        let value = parsed(row, &parse).map_err(|cause| Fault::Broken {
            path: path.to_path_buf(),
            line: at + 1,
            cause,
        })?;
        lines.push(value);
    }
    if end.is_empty() {
        return Ok(Record { lines, torn: None });
    }
    match parsed(end, &parse) {
        Ok(value) => {
            lines.push(value);
            Ok(Record { lines, torn: None })
        }
        Err(_) => Ok(Record {
            lines,
            torn: Some(end.to_vec()),
        }),
    }
}
