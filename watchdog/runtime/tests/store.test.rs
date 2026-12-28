use super::*;
use std::error::Error;

use crate::history_types::SECOND_MS;
use crate::incident_rule::Tracker;
use crate::incident_types::Cause;
use crate::sample_types::Reading;

type Outcome = Result<(), Box<dyn Error>>;

fn scratch(name: &str) -> PathBuf {
    let dir =
        std::env::temp_dir().join(format!("clansocket.watchdog-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    dir
}

fn reading() -> Reading {
    Reading {
        latency_ms: 2.0,
        plugins: 3.0,
        streams: 1.0,
        ..Reading::default()
    }
}

#[test]
fn a_store_records_its_form_and_a_later_form_is_refused_by_name() -> Outcome {
    let dir = scratch("form");
    drop(Store::open(&dir)?);
    assert_eq!(
        fs::read_to_string(dir.join(FORM_FILE))?,
        format!("{STORE_FORM}\n")
    );
    drop(Store::open(&dir)?);
    fs::write(dir.join(FORM_FILE), format!("{}\n", STORE_FORM + 1))?;
    let refused = Store::open(&dir).err().ok_or("a later form opened")?;
    assert!(
        refused
            .to_string()
            .contains(&format!("form {}", STORE_FORM + 1)),
        "{refused}"
    );
    fs::remove_dir_all(dir)?;
    Ok(())
}

#[test]
fn an_incident_whose_write_fails_leaves_memory_as_the_disk_holds_it() -> Outcome {
    use std::os::unix::fs::PermissionsExt;
    let dir = scratch("unwritten");
    let mut store = Store::open(&dir)?;
    let opened = Incident {
        start_ms: 10 * SECOND_MS,
        end_ms: None,
        cause: Cause::Unreachable,
    };
    store.record_incident(opened, 10 * SECOND_MS)?;
    fs::set_permissions(&dir, fs::Permissions::from_mode(0o500))?;
    let closed = Incident {
        end_ms: Some(20 * SECOND_MS),
        ..opened
    };
    let refused = store.record_incident(closed, 20 * SECOND_MS);
    fs::set_permissions(&dir, fs::Permissions::from_mode(0o700))?;
    assert!(refused.is_err(), "the write into a closed folder succeeded");
    assert_eq!(store.open_incidents(), vec![opened]);
    drop(store);
    assert_eq!(Store::open(&dir)?.open_incidents(), vec![opened]);
    fs::remove_dir_all(dir)?;
    Ok(())
}

#[test]
fn rows_a_stop_left_behind_a_fold_are_dropped_at_the_open_and_folded_once() -> Outcome {
    let dir = scratch("refold");
    drop(Store::open(&dir)?);
    let folded: Vec<Sample> = (0..6)
        .map(|i| Sample::up(i * 10 * SECOND_MS, &reading()))
        .collect();
    let bucket = series(&folded, 0, MINUTE_MS);
    rewrite(&dir.join(MINUTE_FILE), &bucket)?;
    let late = Sample::up(RAW_KEEP_MS + COMPACT_SLACK_MS + 2 * MINUTE_MS, &reading());
    let mut left = folded.clone();
    left.push(late);
    rewrite(&dir.join(RAW_FILE), &left)?;
    let mut store = Store::open(&dir)?;
    assert_eq!(store.rows(), (1, 1, 0));
    let on_disk: Vec<Sample> = read(&dir.join(RAW_FILE))?;
    assert_eq!(on_disk, vec![late]);
    store.append(Sample::up(
        RAW_KEEP_MS + COMPACT_SLACK_MS + 3 * MINUTE_MS,
        &reading(),
    ))?;
    let minute: Vec<Sample> = read(&dir.join(MINUTE_FILE))?;
    assert_eq!(minute.first().map(|row| row.n), Some(6));
    fs::remove_dir_all(dir)?;
    Ok(())
}

#[test]
fn rows_behind_a_bucket_that_lies_ahead_of_the_clock_stay() -> Outcome {
    let dir = scratch("ahead");
    drop(Store::open(&dir)?);
    let now = present_ms();
    let ahead = series(&[Sample::up(now + 2 * DAY_MS, &reading())], 0, MINUTE_MS);
    rewrite(&dir.join(MINUTE_FILE), &ahead)?;
    let rows: Vec<Sample> = (0..3)
        .map(|i| Sample::up(now - i * 10 * SECOND_MS, &reading()))
        .collect();
    rewrite(&dir.join(RAW_FILE), &rows)?;
    let store = Store::open(&dir)?;
    assert_eq!(store.rows(), (3, 1, 0));
    let on_disk: Vec<Sample> = read(&dir.join(RAW_FILE))?;
    assert_eq!(on_disk, rows);
    fs::remove_dir_all(dir)?;
    Ok(())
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
    let step = 180 * MINUTE_MS;
    let end = 91 * DAY_MS;
    let mut t = 0;
    while t <= end {
        store.append(Sample::up(t, &reading()))?;
        t += step;
    }

    let (raw, minute, ten) = store.rows();
    let per = |span: i64, bucket: i64| usize::try_from((span + COMPACT_SLACK_MS) / bucket + 2);
    assert!(raw <= per(RAW_KEEP_MS, step)?, "raw holds {raw} rows");
    assert!(
        minute <= per(MINUTE_KEEP_MS - RAW_KEEP_MS, step)?,
        "minute holds {minute} rows"
    );
    assert!(
        ten <= per(HISTORY_KEEP_MS - MINUTE_KEEP_MS, step)?,
        "ten-minute holds {ten} rows"
    );

    let oldest = store
        .samples(0, i64::MAX)
        .first()
        .map(|s| s.t)
        .ok_or("no samples remain")?;
    assert!(
        oldest >= end - HISTORY_KEEP_MS - COMPACT_SLACK_MS,
        "the oldest sample is {oldest}"
    );

    let total: u32 = store
        .samples(end - DAY_MS * 30, end)
        .iter()
        .map(|s| s.n)
        .sum();
    assert!(total > 0);
    fs::remove_dir_all(dir)?;
    Ok(())
}

#[test]
#[ignore = "watchdog-bench"]
fn fill_a_full_store() -> Outcome {
    let dir = PathBuf::from(std::env::var("CLANSOCKET_WATCHDOG_BENCH_STORE")?);
    fs::create_dir_all(&dir)?;
    let clock = i64::try_from(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)?
            .as_millis(),
    )?;
    let now = clock - clock.rem_euclid(TEN_MINUTES_MS);
    let tier = |from: i64, to: i64, step: i64| -> Vec<Sample> {
        (0..(to - from + step - 1) / step)
            .map(|i| Sample::up(from + i * step, &reading()))
            .collect()
    };
    rewrite(
        &dir.join(TEN_MINUTE_FILE),
        &tier(now - HISTORY_KEEP_MS, now - MINUTE_KEEP_MS, TEN_MINUTES_MS),
    )?;
    rewrite(
        &dir.join(MINUTE_FILE),
        &tier(now - MINUTE_KEEP_MS, now - RAW_KEEP_MS, MINUTE_MS),
    )?;
    rewrite(
        &dir.join(RAW_FILE),
        &tier(now - RAW_KEEP_MS, now, 10 * SECOND_MS),
    )?;
    let (raw, minute, ten) = Store::open(&dir)?.rows();
    assert_eq!((raw, minute, ten), (8_640, 8_640, 11_952));
    Ok(())
}

#[test]
fn a_leftover_of_a_stopped_write_is_removed_on_open_and_a_file_beside_it_stays() -> Outcome {
    let dir = scratch("leftover");
    fs::create_dir_all(&dir)?;
    let leftover = dir.join(format!(".{RAW_FILE}.7.{}.partial", u32::MAX));
    let beside = dir.join("note.txt");
    fs::write(&leftover, b"half")?;
    fs::write(&beside, b"kept")?;
    Store::open(&dir)?;
    assert!(!leftover.exists());
    assert!(beside.exists());
    fs::remove_dir_all(dir)?;
    Ok(())
}

#[test]
fn a_torn_last_line_is_dropped_and_a_torn_middle_line_fails_by_its_number() -> Outcome {
    let dir = scratch("torn");
    fs::create_dir_all(&dir)?;
    let good = serde_json::to_string(&Sample::down(1))?;
    fs::write(dir.join(RAW_FILE), format!("{good}\n{{\"t\":"))?;
    assert_eq!(Store::open(&dir)?.samples(0, i64::MAX).len(), 1);

    fs::write(dir.join(RAW_FILE), format!("{{\"t\":\n{good}\n"))?;
    let refused = Store::open(&dir).err().ok_or("a torn middle line opened")?;
    assert!(
        refused.to_string().contains(&format!("{RAW_FILE}:1")),
        "{refused}"
    );
    fs::remove_dir_all(dir)?;
    Ok(())
}

#[test]
fn a_torn_tail_is_cut_by_the_next_sample_and_a_whole_one_without_its_break_stays() -> Outcome {
    let dir = scratch("torn-append");
    fs::create_dir_all(&dir)?;
    let good = serde_json::to_string(&Sample::down(1))?;
    for (tail, held) in [("\n{\"t\":", 1), ("", 1)] {
        fs::write(dir.join(RAW_FILE), format!("{good}{tail}"))?;
        let mut store = Store::open(&dir)?;
        assert_eq!(store.samples(0, i64::MAX).len(), held);
        store.append(Sample::down(2))?;
        drop(store);
        assert_eq!(Store::open(&dir)?.samples(0, i64::MAX).len(), held + 1);
    }
    fs::remove_dir_all(dir)?;
    Ok(())
}

#[test]
fn an_incident_is_updated_in_place() -> Outcome {
    let dir = scratch("incident");
    let mut store = Store::open(&dir)?;
    store.record_incident(
        Incident {
            start_ms: 5,
            end_ms: None,
            cause: Cause::Unreachable,
        },
        10,
    )?;
    store.record_incident(
        Incident {
            start_ms: 5,
            end_ms: Some(9),
            cause: Cause::Unreachable,
        },
        10,
    )?;
    let reopened = Store::open(&dir)?;
    assert_eq!(
        reopened.incidents(),
        vec![Incident {
            start_ms: 5,
            end_ms: Some(9),
            cause: Cause::Unreachable
        }]
    );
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
    let restarted = Reading {
        started_at_ms: 7_000,
        ..reading()
    };
    for incident in tracker.observe(8_000, &Ok(restarted)).changes {
        reopened.record_incident(incident, 8_000)?;
    }
    reopened.record_start(7_000)?;
    drop(reopened);

    let last = Store::open(&dir)?;
    assert_eq!(
        last.incidents(),
        vec![Incident {
            start_ms: 7_000,
            end_ms: Some(7_000),
            cause: Cause::Restart
        }]
    );
    assert_eq!(last.started_at(), Some(7_000));
    fs::remove_dir_all(dir)?;
    Ok(())
}
