#[cfg(unix)]
use std::fs;
use std::fs::{File, TryLockError};
use std::io;
#[cfg(unix)]
use std::os::unix::fs::MetadataExt;
use std::path::Path;

use crate::readers::file::present;
use crate::types::fault::Fault;

pub(crate) const CLAIMS: usize = 3;

#[derive(Debug)]
pub enum Holder {
    Live,
    Departed(Option<File>),
}

pub fn holder(lock: &Path) -> Result<Holder, Fault> {
    let Some(file) = present(File::open(lock)).map_err(Fault::at(lock))? else {
        return Ok(Holder::Departed(None));
    };
    match file.try_lock() {
        Ok(()) => Ok(Holder::Departed(Some(file))),
        Err(TryLockError::WouldBlock) => Ok(Holder::Live),
        Err(TryLockError::Error(error)) => Err(Fault::at(lock)(error)),
    }
}

#[cfg(unix)]
pub(crate) fn reaches(path: &Path, file: &File) -> io::Result<bool> {
    let held = file.metadata()?;
    let named = present(fs::metadata(path))?;
    Ok(named.is_some_and(|named| (named.dev(), named.ino()) == (held.dev(), held.ino())))
}

#[cfg(not(unix))]
pub(crate) fn reaches(path: &Path, _locked: &File) -> io::Result<bool> {
    let Some(named) = present(File::open(path))? else {
        return Ok(false);
    };
    match named.try_lock() {
        Ok(()) => Ok(false),
        Err(TryLockError::WouldBlock) => Ok(true),
        Err(TryLockError::Error(error)) => Err(error),
    }
}

#[cfg(test)]
mod tests {
    use std::fs::{self, File};

    use super::{Holder, holder, reaches};
    use crate::tests::folder::{Folder, done};

    #[test]
    fn a_lock_read_as_departed_stays_claimed_until_its_reader_ends() {
        let folder = Folder::made("holder");
        let lock = folder.path("lock");
        done(fs::write(&lock, ""));
        let first = done(holder(&lock));
        let meanwhile = done(holder(&lock));
        let held = matches!(first, Holder::Departed(Some(_)));
        let blocked = matches!(meanwhile, Holder::Live);
        drop(first);
        let after = matches!(done(holder(&lock)), Holder::Departed(Some(_)));
        let missing = matches!(done(holder(&folder.path("none"))), Holder::Departed(None));
        assert_eq!((held, blocked, after, missing), (true, true, true, true));
    }

    #[test]
    fn a_name_reaches_its_file_until_it_is_removed_or_holds_another() {
        let folder = Folder::made("reaches");
        let path = folder.path("record");
        let file = done(File::create(&path));
        assert!(done(reaches(&path, &file)));
        let other = folder.path("other");
        done(fs::write(&other, ""));
        done(fs::rename(&other, &path));
        assert!(!done(reaches(&path, &file)));
        done(fs::remove_file(&path));
        assert!(!done(reaches(&path, &file)));
    }
}
