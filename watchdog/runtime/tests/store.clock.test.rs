use std::fs;

use super::tests::{Outcome, reading, scratch};
use super::{MINUTE_FILE, RAW_FILE, Store, read, rewrite};
use crate::clock_reader::now_ms;
use crate::history_types::{DAY_MS, HOUR_MS, MINUTE_MS, SECOND_MS};
use crate::incident_types::{Cause, Incident};
use crate::sample_types::{Sample, series};

const START: i64 = 1_000 * DAY_MS;
const YEAR: i64 = 365 * DAY_MS;

fn hours(store: &mut Store, from: i64, count: i64) -> Outcome {
    for hour in 0..count {
        store.append(Sample::up(from + hour * HOUR_MS, &reading()))?;
    }
    Ok(())
}

fn times(store: &Store) -> Vec<i64> {
    store.samples(0, i64::MAX).iter().map(|row| row.t).collect()
}

#[test]
fn rows_behind_a_bucket_that_lies_ahead_of_the_clock_stay() -> Outcome {
    let dir = scratch("ahead");
    drop(Store::open(&dir)?);
    let now = now_ms()?;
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
    let mut in_order = rows;
    in_order.reverse();
    assert_eq!(store.samples(0, now), in_order);
    fs::remove_dir_all(dir)?;
    Ok(())
}

#[test]
fn a_clock_a_year_ahead_that_returns_removes_nothing_and_folding_goes_on() -> Outcome {
    let dir = scratch("jump");
    let mut store = Store::open(&dir)?;
    hours(&mut store, START, 6)?;
    let ended = Incident {
        start_ms: START,
        end_ms: Some(START + SECOND_MS),
        cause: Cause::Unreachable,
    };
    store.record_incident(ended, START + SECOND_MS)?;
    store.append(Sample::up(START + YEAR, &reading()))?;
    let restart = Incident {
        start_ms: START + YEAR,
        end_ms: Some(START + YEAR),
        cause: Cause::Restart,
    };
    store.record_incident(restart, START + YEAR)?;
    hours(&mut store, START + 6 * HOUR_MS, 1)?;
    let mut expected: Vec<i64> = (0..7).map(|hour| START + hour * HOUR_MS).collect();
    expected.push(START + YEAR);
    assert_eq!(times(&store), expected);
    assert_eq!(store.incidents(), vec![restart, ended]);
    drop(store);

    let mut store = Store::open(&dir)?;
    assert_eq!(times(&store), expected);
    hours(&mut store, START + 7 * HOUR_MS, 41)?;
    let (raw, minute, _) = store.rows();
    assert!(
        raw < 30 && minute > 18,
        "{raw} raw and {minute} minute rows"
    );
    assert_eq!(raw + minute, 49);
    fs::remove_dir_all(dir)?;
    Ok(())
}

#[test]
fn a_clock_a_year_ahead_that_holds_an_hour_is_taken_and_the_old_rows_go() -> Outcome {
    let dir = scratch("held");
    let mut store = Store::open(&dir)?;
    hours(&mut store, START, 3)?;
    let ahead = START + YEAR;
    store.append(Sample::up(ahead, &reading()))?;
    store.append(Sample::up(ahead + HOUR_MS - 1, &reading()))?;
    assert_eq!(times(&store).len(), 5);
    store.append(Sample::up(ahead + HOUR_MS, &reading()))?;
    assert_eq!(
        times(&store),
        vec![ahead, ahead + HOUR_MS - 1, ahead + HOUR_MS]
    );
    fs::remove_dir_all(dir)?;
    Ok(())
}

#[test]
fn one_sample_from_the_epoch_removes_no_other_and_leaves_with_the_next_fold() -> Outcome {
    let dir = scratch("epoch");
    let mut store = Store::open(&dir)?;
    hours(&mut store, START, 3)?;
    store.append(Sample::up(0, &reading()))?;
    assert_eq!(times(&store).len(), 4);
    hours(&mut store, START + 3 * HOUR_MS, 1)?;
    let expected: Vec<i64> = (0..4).map(|hour| START + hour * HOUR_MS).collect();
    assert_eq!(times(&store), expected);
    fs::remove_dir_all(dir)?;
    Ok(())
}
