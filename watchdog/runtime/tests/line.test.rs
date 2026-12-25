use std::error::Error;
use std::fs;
use std::path::PathBuf;

use crate::sample_types::Sample;
use crate::store_writer::{RAW_FILE, Store};

type Outcome = Result<(), Box<dyn Error>>;

fn scratch(name: &str) -> PathBuf {
    let dir =
        std::env::temp_dir().join(format!("clansocket.watchdog-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    dir
}

#[test]
fn a_torn_last_line_is_dropped_and_a_torn_middle_line_fails() -> Outcome {
    let dir = scratch("torn");
    fs::create_dir_all(&dir)?;
    let good = serde_json::to_string(&Sample::down(1))?;
    fs::write(dir.join(RAW_FILE), format!("{good}\n{{\"t\":"))?;
    assert_eq!(Store::open(&dir)?.samples(0, i64::MAX).len(), 1);

    fs::write(dir.join(RAW_FILE), format!("{{\"t\":\n{good}\n"))?;
    assert!(Store::open(&dir).is_err());
    fs::remove_dir_all(dir)?;
    Ok(())
}

#[test]
fn a_torn_tail_is_cut_on_open_so_an_append_and_a_second_open_hold() -> Outcome {
    let dir = scratch("torn-append");
    fs::create_dir_all(&dir)?;
    let good = serde_json::to_string(&Sample::down(1))?;
    fs::write(dir.join(RAW_FILE), format!("{good}\n{{\"t\":"))?;
    let mut store = Store::open(&dir)?;
    store.append(Sample::down(2))?;
    drop(store);
    let reopened = Store::open(&dir)?;
    assert_eq!(reopened.samples(0, i64::MAX).len(), 2);

    fs::write(dir.join(RAW_FILE), &good)?;
    let mut store = Store::open(&dir)?;
    store.append(Sample::down(3))?;
    drop(store);
    assert_eq!(Store::open(&dir)?.samples(0, i64::MAX).len(), 2);
    fs::remove_dir_all(dir)?;
    Ok(())
}
