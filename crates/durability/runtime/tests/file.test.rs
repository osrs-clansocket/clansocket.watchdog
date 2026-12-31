use std::fs::{self, File};
use std::os::unix::fs::symlink;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;

use crate::tests::folder::{Folder, done, rights, set_rights};
use crate::types::fault::Fault;
use crate::writers::file::{Rights, is_partial, replace, sweep};

const NAME: &str = "record";
const WRITERS: usize = 8;
const WRITES: usize = 40;
const LENGTH: usize = 20_000;

fn text_of(writer: usize) -> String {
    writer.to_string().repeat(LENGTH)
}

fn is_whole(text: &str) -> bool {
    text.len() == LENGTH && text.bytes().all(|byte| Some(byte) == text.bytes().next())
}

#[test]
fn a_write_replaces_the_file_whole_keeps_its_rights_and_leaves_nothing_beside_it() {
    let folder = Folder::made("kept");
    let target = folder.path(NAME);
    done(fs::write(&target, "old"));
    set_rights(&target, 0o750);
    done(replace(&target, "new", Rights::Kept));
    assert_eq!(done(fs::read_to_string(&target)), "new");
    assert_eq!(rights(&target), 0o750);
    assert_eq!(folder.count(), 1);
}

#[test]
fn a_closed_write_leaves_the_file_to_its_owner_whether_it_is_new_or_stood_open() {
    let folder = Folder::made("closed");
    let fresh = folder.path(NAME);
    done(replace(&fresh, "new", Rights::Closed));
    let open = folder.path("open");
    done(fs::write(&open, "old"));
    set_rights(&open, 0o664);
    done(replace(&open, "new", Rights::Closed));
    assert_eq!((rights(&fresh), rights(&open)), (0o600, 0o600));
    assert_eq!(done(fs::read_to_string(&open)), "new");
}

#[test]
fn a_failed_write_leaves_the_former_state_and_names_its_target() {
    let folder = Folder::made("failed");
    let target = folder.path(NAME);
    done(fs::create_dir_all(&target));
    let failed = replace(&target, "new", Rights::Kept);
    assert!(matches!(failed, Err(Fault::Failed { ref path, .. }) if *path == target));
    assert!(target.is_dir());
    assert_eq!(folder.count(), 1);
    let nameless = replace(Path::new("/"), "new", Rights::Kept);
    assert!(matches!(nameless, Err(Fault::Folderless { .. })));
}

#[test]
fn a_link_in_the_place_of_the_file_is_refused_and_it_and_the_file_it_reaches_stay() {
    let folder = Folder::made("linked");
    let reached = folder.path(NAME);
    let link = folder.path("link");
    done(fs::write(&reached, "old"));
    done(symlink(&reached, &link));
    let refused = replace(&link, "new", Rights::Kept);
    assert!(matches!(refused, Err(Fault::Linked { ref path }) if *path == link));
    assert_eq!(done(fs::read_link(&link)), reached);
    assert_eq!(done(fs::read_to_string(&reached)), "old");
    assert_eq!(folder.count(), 2);
}

#[test]
fn writers_of_one_file_in_one_process_never_show_a_reader_a_part_of_a_text() {
    let folder = Folder::made("contended");
    let target = folder.path(NAME);
    done(replace(&target, &text_of(0), Rights::Kept));
    let ended = AtomicBool::new(false);
    let broken = thread::scope(|scope| {
        let reader = scope.spawn(|| {
            let mut broken = 0;
            while !ended.load(Ordering::Acquire) {
                broken += usize::from(!is_whole(&done(fs::read_to_string(&target))));
            }
            broken
        });
        let writers: Vec<_> = (0..WRITERS)
            .map(|writer| {
                let target = &target;
                scope.spawn(move || {
                    for _ in 0..WRITES {
                        done(replace(target, &text_of(writer), Rights::Kept));
                    }
                })
            })
            .collect();
        let joined = writers.into_iter().all(|writer| writer.join().is_ok());
        ended.store(true, Ordering::Release);
        assert!(joined);
        reader.join().unwrap_or(usize::MAX)
    });
    assert_eq!(broken, 0);
    assert!(is_whole(&done(fs::read_to_string(&target))));
    assert_eq!(folder.count(), 1);
}

#[test]
fn a_leftover_is_swept_and_one_whose_writer_lives_stays_in_both_forms_of_its_name() {
    let folder = Folder::made("sweep");
    let former = format!(".{NAME}.{}.partial", u32::MAX);
    let present = format!(".{NAME}.7.{}.partial", u32::MAX);
    let live = format!(".{NAME}.8.{}.partial", u32::MAX);
    for name in [&former, &present, &live] {
        assert!(is_partial(name));
        done(fs::write(folder.path(name), "old"));
    }
    assert!(!is_partial(NAME));
    done(fs::write(folder.path(NAME), "kept"));
    let writer = done(File::open(folder.path(&live)));
    done(writer.lock());
    let named = [
        former.clone(),
        present.clone(),
        live.clone(),
        NAME.to_string(),
    ];
    let removed = done(sweep(folder.root(), &named));
    drop(writer);
    assert_eq!(removed, [former, present]);
    assert!(folder.path(&live).exists());
    assert!(folder.path(NAME).exists());
}
