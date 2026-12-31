use std::fmt::Display;
use std::fs::{self, File};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use crate::readers::file::present;
use crate::resolvers::lock::{CLAIMS, Holder, holder, reaches};

const BASE: &str = "durability";
const RIGHTS: u32 = 0o777;
static MADE: AtomicU64 = AtomicU64::new(0);

pub(crate) fn done<T, E: Display>(result: Result<T, E>) -> T {
    result.unwrap_or_else(|error| panic!("{error}"))
}

pub(crate) struct Folder {
    root: PathBuf,
    _claim: File,
}

fn swept(base: &Path) {
    for entry in done(fs::read_dir(base)) {
        let path = done(entry).path();
        if let Holder::Departed(Some(_claim)) = done(holder(&path)) {
            done(present(fs::remove_dir_all(&path)));
        }
    }
}

fn claimed(base: &Path, label: &str) -> Option<Folder> {
    let sequence = MADE.fetch_add(1, Ordering::Relaxed);
    let owner = std::process::id();
    let root = base.join(format!("{label}-{sequence}-{owner}"));
    done(fs::create_dir(&root));
    let claim = done(present(File::open(&root)))?;
    done(claim.lock());
    done(reaches(&root, &claim)).then_some(Folder {
        root,
        _claim: claim,
    })
}

impl Folder {
    pub(crate) fn made(label: &str) -> Self {
        let program = done(std::env::current_exe());
        let base = program.with_file_name(BASE);
        done(fs::create_dir_all(&base));
        swept(&base);
        (0..CLAIMS)
            .find_map(|_| claimed(&base, label))
            .unwrap_or_else(|| panic!("{}: no folder was claimed", base.display()))
    }

    pub(crate) fn root(&self) -> &Path {
        &self.root
    }

    pub(crate) fn path(&self, name: &str) -> PathBuf {
        self.root.join(name)
    }

    pub(crate) fn count(&self) -> usize {
        done(fs::read_dir(&self.root)).count()
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

pub(crate) fn rights(path: &Path) -> u32 {
    done(fs::metadata(path)).permissions().mode() & RIGHTS
}

pub(crate) fn set_rights(path: &Path, mode: u32) {
    done(fs::set_permissions(path, fs::Permissions::from_mode(mode)));
}
