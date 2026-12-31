use std::fs;
use std::num::ParseIntError;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;

use crate::readers::line::{Record, read};
use crate::tests::folder::{Folder, done, rights, set_rights};
use crate::types::fault::Fault;
use crate::writers::line::{BLOCK, append};

const NAME: &str = "record";
const WRITERS: u64 = 8;
const LINES: u64 = 100;

fn number(line: &str) -> Result<u64, ParseIntError> {
    line.parse()
}

fn is_number(line: &str) -> bool {
    number(line).is_ok()
}

fn added(path: &Path, value: u64) {
    done(append(path, &value.to_string(), is_number));
}

fn record(path: &Path) -> Record<u64> {
    done(read(path, number))
}

#[test]
fn a_record_reads_back_what_was_added_and_a_new_one_is_its_owners_alone() {
    let folder = Folder::made("added");
    let path = folder.path(NAME);
    assert_eq!(record(&path).lines, [0_u64; 0]);
    for value in [1, 2, 3] {
        added(&path, value);
    }
    assert_eq!(record(&path).lines, [1, 2, 3]);
    assert_eq!(rights(&path), 0o600);
    set_rights(&path, 0o640);
    added(&path, 4);
    assert_eq!(rights(&path), 0o640);
}

#[test]
fn a_broken_end_is_reported_by_a_reading_that_changes_nothing_and_cut_by_the_next_addition() {
    let folder = Folder::made("torn");
    let path = folder.path(NAME);
    let longer = "x".repeat(BLOCK * 3 + 1);
    let cut_letter = [b'2', 0xc3];
    for end in [b"2x".as_slice(), longer.as_bytes(), cut_letter.as_slice()] {
        let mut held = b"1\n".to_vec();
        held.extend_from_slice(end);
        done(fs::write(&path, &held));
        let found = record(&path);
        assert_eq!(found.lines, [1]);
        assert_eq!(found.torn.as_deref(), Some(end));
        assert_eq!(done(fs::read(&path)), held);
        added(&path, 3);
        assert_eq!(done(fs::read(&path)), b"1\n3\n");
    }
    done(fs::write(&path, "x"));
    added(&path, 5);
    assert_eq!(done(fs::read(&path)), b"5\n");
}

#[test]
fn a_whole_last_line_without_its_break_stays_and_takes_the_next_one_behind_it() {
    let folder = Folder::made("unbroken");
    let path = folder.path(NAME);
    done(fs::write(&path, "1\n2"));
    assert_eq!(
        record(&path),
        Record {
            lines: vec![1, 2],
            torn: None
        }
    );
    added(&path, 3);
    assert_eq!(done(fs::read(&path)), b"1\n2\n3\n");
}

#[test]
fn every_part_of_a_line_whose_form_has_an_end_is_reported_as_torn_and_cut() {
    let folder = Folder::made("prefix");
    let path = folder.path(NAME);
    let whole = |line: &str| line.starts_with('{') && line.ends_with('}');
    let parsed = |line: &str| whole(line).then(|| line.to_string()).ok_or("no end");
    let line = r#"{"t":123}"#;
    for length in 1..line.len() {
        let part = &line[..length];
        done(fs::write(&path, format!("{line}\n{part}")));
        let found = done(read(&path, parsed));
        assert_eq!(found.lines, [line]);
        assert_eq!(found.torn.as_deref(), Some(part.as_bytes()));
        done(append(&path, line, whole));
        assert_eq!(done(fs::read_to_string(&path)), format!("{line}\n{line}\n"));
    }
}

#[test]
fn a_broken_line_before_the_end_is_named_by_its_number() {
    let folder = Folder::made("broken");
    let path = folder.path(NAME);
    done(fs::write(&path, "1\nx\n3\n"));
    let found = read(&path, number);
    assert!(matches!(found, Err(Fault::Broken { line: 2, .. })));
}

#[test]
fn a_line_that_holds_a_break_is_refused_and_adds_nothing() {
    let folder = Folder::made("joined");
    let path = folder.path(NAME);
    added(&path, 1);
    let refused = append(&path, "2\n3", is_number);
    assert!(matches!(refused, Err(Fault::Joined { .. })));
    assert_eq!(record(&path).lines, [1]);
}

#[test]
fn a_folder_in_the_place_of_a_record_is_a_fault_that_names_it() {
    let folder = Folder::made("refused");
    let path = folder.path(NAME);
    done(fs::create_dir_all(&path));
    let refused = append(&path, "1", is_number);
    assert!(matches!(refused, Err(Fault::Failed { path: ref named, .. }) if *named == path));
}

#[test]
fn lines_of_several_writers_never_mix_and_a_reader_beside_them_finds_no_broken_one() {
    let folder = Folder::made("shared");
    let path = folder.path(NAME);
    let ended = AtomicBool::new(false);
    let torn = thread::scope(|scope| {
        let reader = scope.spawn(|| {
            let mut torn = 0;
            while !ended.load(Ordering::Acquire) {
                torn += usize::from(record(&path).torn.is_some());
            }
            torn
        });
        let writers: Vec<_> = (0..WRITERS)
            .map(|writer| {
                let path = &path;
                scope.spawn(move || {
                    for line in 0..LINES {
                        added(path, writer * LINES + line);
                    }
                })
            })
            .collect();
        let joined = writers.into_iter().all(|writer| writer.join().is_ok());
        ended.store(true, Ordering::Release);
        assert!(joined);
        reader.join().unwrap_or(usize::MAX)
    });
    let mut lines = record(&path).lines;
    lines.sort_unstable();
    let expected: Vec<u64> = (0..WRITERS * LINES).collect();
    assert_eq!(torn, 0);
    assert_eq!(lines, expected);
}
