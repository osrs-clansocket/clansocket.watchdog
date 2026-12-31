use std::collections::BTreeMap;
use std::ffi::OsString;
use std::io::ErrorKind;
use std::path::Path;
use std::{env, fs};

use crate::grammars::setting;
use crate::types::fault::Fault;
use crate::types::setting::{Setting, Settings};

pub fn read(rows: &[Setting]) -> Result<Settings, Vec<Fault>> {
    setting::read(
        rows,
        |name| env::var_os(name),
        |path| fs::read_to_string(path),
    )
}

fn beside(file: &Path) -> Result<BTreeMap<String, String>, Fault> {
    let name = file.display().to_string();
    match fs::read_to_string(file) {
        Ok(text) => setting::lines(&text).map_err(|line| Fault::Malformed { file: name, line }),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(BTreeMap::new()),
        Err(error) => Err(Fault::Unread {
            name,
            cause: error.kind().to_string(),
        }),
    }
}

pub fn read_with(rows: &[Setting], file: &Path) -> Result<Settings, Vec<Fault>> {
    let held = beside(file).map_err(|fault| vec![fault])?;
    let named = |name: &str| held.get(name).map(OsString::from);
    let set = |name: &str| env::var_os(name).filter(|word| !word.is_empty());
    setting::read(
        rows,
        |name| set(name).or_else(|| named(name)),
        |path| fs::read_to_string(path),
    )
}
