use super::*;

const START: i64 = 1_000 * DAY_MS;
const YEAR: i64 = 365 * DAY_MS;

#[test]
fn a_clock_that_runs_on_is_settled_and_one_a_year_ahead_is_not_until_it_held_an_hour() {
    let mut clock = Clock::after(Some(START));
    assert!(clock.settles(START + HOUR_MS));
    assert!(clock.settles(START + HOUR_MS + JUMP_MS));
    let ahead = START + YEAR;
    assert!(!clock.settles(ahead));
    assert!(!clock.is_settled());
    assert!(!clock.settles(ahead + HOLD_MS - 1));
    assert!(clock.settles(ahead + HOLD_MS));
    assert!(clock.is_settled());
}

#[test]
fn a_clock_that_returns_is_settled_at_once_and_the_next_jump_starts_its_own_hour() {
    let mut clock = Clock::after(Some(START));
    assert!(!clock.settles(START + YEAR));
    assert!(clock.settles(START + HOUR_MS));
    assert!(!clock.settles(START + YEAR + HOLD_MS));
    assert!(!clock.settles(START + 2 * YEAR));
    assert!(!clock.settles(START + 2 * YEAR + HOLD_MS - 1));
    assert!(!clock.settles(START + YEAR));
}

#[test]
fn a_store_with_no_row_trusts_its_first_time_and_an_early_one_moves_no_trust_back() {
    let mut clock = Clock::after(None);
    assert!(clock.settles(START));
    assert!(clock.settles(0));
    assert!(clock.settles(START + HOUR_MS));
}
