use super::*;
use std::error::Error;

use crate::history_types::SECOND_MS;
use crate::incident_rule::Tracker;
use crate::incident_types::Cause;
use crate::sample_types::Reading;

type Outcome = Result<(), Box<dyn Error>>;

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("clansocket.watchdog-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    dir
}

fn reading() -> Reading {
    Reading { latency_ms: 2.0, plugins: 3.0, streams: 1.0, ..Reading::default() }
}

#[test]
fn the_series_survives_a_restart() -> Outcome {
    let dir = scratch("restart");
    let mut store = Store::open(&dir)?;
    for i in 0..5 {
        store.append(Sample::up(i * 10 * SECOND_MS, &reading()))?;
    }
    drop(store);

    let reopened = Store::open(&dir)?;
    assert_eq!(reopened.samples(0, i64::MAX).len(), 5);
    fs::remove_dir_all(dir)?;
    Ok(())
}

#[test]
fn tiers_stay_within_their_bounds_over_ninety_days() -> Outcome {
    let dir = scratch("tiers");
    let mut store = Store::open(&dir)?;
    let step = 30 * MINUTE_MS;
    let end = 91 * DAY_MS;
    let mut t = 0;
    while t <= end {
        store.append(Sample::up(t, &reading()))?;
        t += step;
    }

    let (raw, minute, ten) = store.rows();
    let per = |span: i64, bucket: i64| usize::try_from((span + COMPACT_SLACK_MS) / bucket + 2);
    assert!(raw <= per(RAW_KEEP_MS, step)?, "raw holds {raw} rows");
    assert!(minute <= per(MINUTE_KEEP_MS - RAW_KEEP_MS, step)?, "minute holds {minute} rows");
    assert!(ten <= per(HISTORY_KEEP_MS - MINUTE_KEEP_MS, TEN_MINUTES_MS)?, "ten-minute holds {ten} rows");

    let oldest = store.samples(0, i64::MAX).first().map(|s| s.t).ok_or("no samples remain")?;
    assert!(oldest >= end - HISTORY_KEEP_MS - COMPACT_SLACK_MS, "the oldest sample is {oldest}");

    let total: u32 = store.samples(end - DAY_MS * 30, end).iter().map(|s| s.n).sum();
    assert!(total > 0);
    fs::remove_dir_all(dir)?;
    Ok(())
}

#[test]
#[ignore = "writes a full 90-day store for the memory and query bench"]
fn fill_a_full_store() -> Outcome {
    let dir = PathBuf::from(std::env::var("CLANSOCKET_WATCHDOG_BENCH_STORE")?);
    fs::create_dir_all(&dir)?;
    let now = i64::try_from(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)?.as_millis())?;
    let tier = |from: i64, to: i64, step: i64| -> Vec<Sample> { (0..(to - from + step - 1) / step).map(|i| Sample::up(from + i * step, &reading())).collect() };
    rewrite(&dir.join(TEN_MINUTE_FILE), &tier(now - HISTORY_KEEP_MS, now - MINUTE_KEEP_MS, TEN_MINUTES_MS))?;
    rewrite(&dir.join(MINUTE_FILE), &tier(now - MINUTE_KEEP_MS, now - RAW_KEEP_MS, MINUTE_MS))?;
    rewrite(&dir.join(RAW_FILE), &tier(now - RAW_KEEP_MS, now, 10 * SECOND_MS))?;
    let (raw, minute, ten) = Store::open(&dir)?.rows();
    assert_eq!((raw, minute, ten), (8_640, 8_640, 11_952));
    Ok(())
}

#[test]
fn a_leftover_temp_file_is_removed_on_open() -> Outcome {
    let dir = scratch("temp");
    fs::create_dir_all(&dir)?;
    fs::write(dir.join("raw.tmp"), b"half")?;
    Store::open(&dir)?;
    assert!(!dir.join("raw.tmp").exists());
    fs::remove_dir_all(dir)?;
    Ok(())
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

#[test]
fn an_incident_is_updated_in_place() -> Outcome {
    let dir = scratch("incident");
    let mut store = Store::open(&dir)?;
    store.record_incident(Incident { start_ms: 5, end_ms: None, cause: Cause::Unreachable }, 10)?;
    store.record_incident(Incident { start_ms: 5, end_ms: Some(9), cause: Cause::Unreachable }, 10)?;
    let reopened = Store::open(&dir)?;
    assert_eq!(reopened.incidents(), vec![Incident { start_ms: 5, end_ms: Some(9), cause: Cause::Unreachable }]);
    assert_eq!(reopened.open_incidents(), Vec::<Incident>::new());
    fs::remove_dir_all(dir)?;
    Ok(())
}

#[test]
fn a_relay_restart_while_the_watchdog_was_down_is_listed_after_both_restart() -> Outcome {
    let dir = scratch("start");
    let mut store = Store::open(&dir)?;
    assert_eq!(store.started_at(), None);
    store.record_start(1_000)?;
    store.record_start(1_000)?;
    drop(store);

    let mut reopened = Store::open(&dir)?;
    assert_eq!(reopened.started_at(), Some(1_000));
    let mut tracker = Tracker::resume(reopened.open_incidents(), reopened.started_at());
    let restarted = Reading { started_at_ms: 7_000, ..reading() };
    for incident in tracker.observe(8_000, &Ok(restarted)).changes {
        reopened.record_incident(incident, 8_000)?;
    }
    reopened.record_start(7_000)?;
    drop(reopened);

    let last = Store::open(&dir)?;
    assert_eq!(last.incidents(), vec![Incident { start_ms: 7_000, end_ms: Some(7_000), cause: Cause::Restart }]);
    assert_eq!(last.started_at(), Some(7_000));
    fs::remove_dir_all(dir)?;
    Ok(())
}
