use std::fs;
use std::os::unix::fs::PermissionsExt;

use super::Store;
use super::tests::{Outcome, reading, scratch};
use crate::history_types::SECOND_MS;
use crate::incident_rule::Tracker;
use crate::incident_types::{Cause, Incident};
use crate::sample_types::Reading;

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
    drop(store);
    assert_eq!(Store::open(&dir)?.open_incidents(), vec![opened]);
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
