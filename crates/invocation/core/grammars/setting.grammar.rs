use std::collections::BTreeMap;
use std::ffi::OsString;
use std::io;

use crate::types::fault::Fault;
use crate::types::setting::{Secret, Setting, Settings};

const FILE: &str = "_FILE";
const BREAKS: [char; 2] = ['\r', '\n'];
const COMMENT: char = '#';
const ENDING: &str = " #";
const EXPORTED: &str = "export ";
const QUOTES: [char; 2] = ['"', '\''];

fn word(raw: &str) -> Option<&str> {
    let raw = raw.trim();
    if let Some(rest) = raw.strip_prefix(QUOTES) {
        let quote = raw.chars().next()?;
        let (word, end) = rest.split_once(quote)?;
        let end = end.trim();
        return (end.is_empty() || end.starts_with(COMMENT)).then_some(word);
    }
    if raw.starts_with(COMMENT) {
        return Some("");
    }
    Some(
        raw.split_once(ENDING)
            .map_or(raw, |(word, _)| word.trim_end()),
    )
}

pub(crate) fn lines(text: &str) -> Result<BTreeMap<String, String>, usize> {
    let mut held = BTreeMap::new();
    for (at, line) in text.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() || line.starts_with(COMMENT) {
            continue;
        }
        let line = line.strip_prefix(EXPORTED).unwrap_or(line);
        let (name, raw) = line.split_once('=').ok_or(at + 1)?;
        let word = word(raw).ok_or(at + 1)?;
        held.insert(name.trim().to_string(), word.to_string());
    }
    Ok(held)
}

fn given(look: &impl Fn(&str) -> Option<OsString>, name: &str) -> Result<Option<String>, Fault> {
    look(name)
        .filter(|held| !held.is_empty())
        .map(OsString::into_string)
        .transpose()
        .map_err(|_| Fault::Encoded(name.to_string()))
}

fn secret(
    name: &'static str,
    look: &impl Fn(&str) -> Option<OsString>,
    open: &impl Fn(&str) -> io::Result<String>,
) -> Result<Option<Secret>, Fault> {
    let file = format!("{name}{FILE}");
    match (given(look, name)?, given(look, &file)?) {
        (Some(_), Some(_)) => Err(Fault::Doubled { name, file }),
        (Some(text), None) => Ok(Some(Secret::of(text))),
        (None, Some(path)) => {
            let text = open(&path).map_err(|error| Fault::Unread {
                name: file,
                cause: error.kind().to_string(),
            })?;
            let text = text.trim_end_matches(BREAKS);
            Ok((!text.is_empty()).then(|| Secret::of(text.to_string())))
        }
        (None, None) => Ok(None),
    }
}

pub fn read(
    rows: &[Setting],
    look: impl Fn(&str) -> Option<OsString>,
    open: impl Fn(&str) -> io::Result<String>,
) -> Result<Settings, Vec<Fault>> {
    let mut settings = Settings::default();
    let mut faults = Vec::new();
    for row in rows {
        let held = if row.secret {
            secret(row.name, &look, &open)
                .map(|found| found.map(|secret| settings.hide(row.name, secret)))
        } else {
            given(&look, row.name).map(|found| found.map(|text| settings.hold(row.name, text)))
        };
        match held {
            Ok(None) if row.required => faults.push(Fault::Unset(row.name.to_string())),
            Ok(_) => {}
            Err(fault) => faults.push(fault),
        }
    }
    if faults.is_empty() {
        Ok(settings)
    } else {
        Err(faults)
    }
}
