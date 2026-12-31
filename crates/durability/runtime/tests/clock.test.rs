use std::time::{Duration, UNIX_EPOCH};

use crate::converters::clock::{read_stamp, stamped};
use crate::readers::clock::{present_ms, since};
use crate::types::fault::Fault;

const YEAR_2020_MS: u64 = 1_577_836_800_000;

#[test]
fn a_time_is_its_milliseconds_since_the_epoch_and_one_ahead_of_it_is_a_fault() {
    assert!(matches!(since(UNIX_EPOCH), Ok(0)));
    let later = UNIX_EPOCH + Duration::from_millis(1_500);
    assert!(matches!(since(later), Ok(1_500)));
    let ahead = UNIX_EPOCH - Duration::from_secs(1);
    let fault = since(ahead);
    assert!(matches!(fault, Err(Fault::Untimely { .. })), "{fault:?}");
    assert!(present_ms().is_ok_and(|now| now > YEAR_2020_MS));
}

#[test]
fn a_time_is_written_by_the_calendar_and_read_back() {
    let cases = [
        (0, "1970-01-01T00:00:00.000Z"),
        (951_782_399_999, "2000-02-28T23:59:59.999Z"),
        (951_782_400_000, "2000-02-29T00:00:00.000Z"),
        (1_462_015_105_796, "2016-04-30T11:18:25.796Z"),
        (1_609_459_199_000, "2020-12-31T23:59:59.000Z"),
        (1_709_251_199_999, "2024-02-29T23:59:59.999Z"),
        (1_709_251_200_000, "2024-03-01T00:00:00.000Z"),
        (4_107_542_400_000, "2100-03-01T00:00:00.000Z"),
    ];
    for (at_ms, text) in cases {
        assert_eq!(stamped(at_ms), text);
        assert_eq!(read_stamp(text), Some(at_ms));
    }
}

#[test]
fn a_fraction_of_any_length_reads_and_a_text_of_another_form_does_not() {
    let read =
        ["Z", ".7Z", ".70Z", ".7009Z"].map(|end| read_stamp(&format!("2000-03-01T12:34:56{end}")));
    let whole = Some(951_914_096_000);
    let part = Some(951_914_096_700);
    assert_eq!(read, [whole, part, part, part]);
    for text in [
        "",
        "2000-03-01T12:34:56",
        "2000-03-01 12:34:56Z",
        "2000-13-01T00:00:00Z",
        "2000-03-00T00:00:00Z",
        "2000-03-01T24:00:00Z",
        "2000-03-01T12:34:56.é5Z",
        "2000-03-01T12:34Z",
        "1969-12-31T23:59:59Z",
        "99999999999999999-01-01T00:00:00Z",
    ] {
        assert_eq!(read_stamp(text), None, "{text}");
    }
}
