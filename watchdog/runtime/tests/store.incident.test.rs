use std::fs;
use std::os::unix::fs::PermissionsExt;

use super::tests::{Outcome, reading, scratch};
use super::{COMPACT_SLACK_MS, MINUTE_FILE, RAW_KEEP_MS, Store};
use crate::history_types::{MINUTE_MS, SECOND_MS};
use crate::incident_rule::Tracker;
use crate::incident_types::{Cause, Incident};
use crate::sample_types::{Reading, Sample};

#[test]
fn an_incident_whose_write_fails_leaves_memory_as_the_disk_holds_it() -> Outcome {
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
    assert_eq!(Store::open(&dir)?.open_incidents(), vec![opened]);
    store.append(Sample::up(30 * SECOND_MS, &reading()))?;
    assert_eq!(store.incidents(), vec![closed]);
    drop(store);
    assert_eq!(Store::open(&dir)?.incidents(), vec![closed]);
    fs::remove_dir_all(dir)?;
    Ok(())
}

#[test]
fn a_fold_whose_write_fails_keeps_every_sample_and_folds_each_once_later() -> Outcome {
    let dir = scratch("unwritten-fold");
    let mut store = Store::open(&dir)?;
    for i in 0..6 {
        store.append(Sample::up(i * 10 * SECOND_MS, &reading()))?;
    }
    store.append(Sample::up(RAW_KEEP_MS / 2, &reading()))?;
    let taken = |store: &Store| -> u32 { store.samples(0, i64::MAX).iter().map(|s| s.n).sum() };
    let late = RAW_KEEP_MS + COMPACT_SLACK_MS + 2 * MINUTE_MS;
    fs::create_dir(dir.join(MINUTE_FILE))?;
    assert!(store.append(Sample::up(late, &reading())).is_err());
    assert_eq!(store.rows(), (8, 0, 0));
    assert_eq!(taken(&store), 8);

    fs::remove_dir(dir.join(MINUTE_FILE))?;
    store.append(Sample::up(late + SECOND_MS, &reading()))?;
    assert_eq!(store.rows(), (3, 1, 0));
    assert_eq!(taken(&store), 9);
    assert_eq!(taken(&Store::open(&dir)?), 9);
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
