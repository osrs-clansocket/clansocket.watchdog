use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
#[cfg(unix)]
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use crate::readers::file::present;
use crate::resolvers::lock::{CLAIMS, Holder, holder, reaches};
use crate::types::fault::Fault;

const TEMPORARY: &str = "partial";
const HIDDEN: char = '.';
const SEPARATOR: char = '/';
const HERE: &str = ".";
const USUAL: u32 = 0o666;
pub(crate) const OWNER: u32 = 0o600;
static WRITES: AtomicU64 = AtomicU64::new(0);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rights {
    Kept,
    Closed,
}

fn temporary(target: &Path) -> Result<PathBuf, Fault> {
    let (Some(folder), Some(name)) = (target.parent(), target.file_name()) else {
        return Err(Fault::Folderless {
            path: target.to_path_buf(),
        });
    };
    let name = name.to_string_lossy();
    let sequence = WRITES.fetch_add(1, Ordering::Relaxed);
    let owner = std::process::id();
    Ok(folder.join(format!(
        "{HIDDEN}{name}{HIDDEN}{sequence}{HIDDEN}{owner}{HIDDEN}{TEMPORARY}"
    )))
}

pub(crate) fn is_partial(relative: &str) -> bool {
    relative
        .rsplit(SEPARATOR)
        .next()
        .and_then(|name| name.strip_prefix(HIDDEN))
        .and_then(|name| name.strip_suffix(TEMPORARY))
        .and_then(|name| name.strip_suffix(HIDDEN))
        .and_then(|name| name.rsplit_once(HIDDEN))
        .is_some_and(|(_, owner)| owner.parse::<u32>().is_ok())
}

pub(crate) fn flushed(path: &Path) -> io::Result<()> {
    if cfg!(windows) {
        return Ok(());
    }
    let folder = path
        .parent()
        .filter(|folder| !folder.as_os_str().is_empty())
        .unwrap_or(Path::new(HERE));
    File::open(folder)?.sync_all()
}

#[cfg(unix)]
pub(crate) fn restricted(options: &mut OpenOptions, mode: u32) {
    options.mode(mode);
}

#[cfg(not(unix))]
pub(crate) fn restricted(_: &mut OpenOptions, _: u32) {}

fn created(partial: &Path, rights: Rights) -> io::Result<File> {
    let mode = match rights {
        Rights::Kept => USUAL,
        Rights::Closed => OWNER,
    };
    let mut options = OpenOptions::new();
    restricted(&mut options, mode);
    options.write(true).create_new(true).open(partial)
}

fn claimed((partial, file): (&Path, &File), target: &Path, rights: Rights) -> io::Result<bool> {
    file.lock()?;
    if rights == Rights::Kept
        && let Some(metadata) = present(fs::metadata(target))?
    {
        file.set_permissions(metadata.permissions())?;
    }
    reaches(partial, file)
}

fn abandoned(target: &Path, partial: PathBuf, error: io::Error) -> Fault {
    let path = target.to_path_buf();
    match present(fs::remove_file(&partial)) {
        Ok(_) => Fault::Failed { path, error },
        Err(kept) => Fault::Left {
            path,
            error,
            partial,
            kept,
        },
    }
}

fn opened(target: &Path, rights: Rights) -> Result<(PathBuf, File), Fault> {
    for _ in 0..CLAIMS {
        let partial = temporary(target)?;
        let former = present(fs::symlink_metadata(&partial)).map_err(Fault::at(target))?;
        if former.is_some() {
            continue;
        }
        let file = created(&partial, rights).map_err(Fault::at(target))?;
        match claimed((&partial, &file), target, rights) {
            Ok(true) => return Ok((partial, file)),
            Ok(false) => {}
            Err(error) => return Err(abandoned(target, partial, error)),
        }
    }
    Err(Fault::Replaced {
        path: target.to_path_buf(),
    })
}

fn filled((partial, mut file): (&Path, &File), target: &Path, text: &str) -> io::Result<()> {
    file.write_all(text.as_bytes())?;
    file.sync_all()?;
    fs::rename(partial, target)?;
    flushed(target)
}

pub fn replace(target: &Path, text: &str, rights: Rights) -> Result<(), Fault> {
    let held = present(fs::symlink_metadata(target)).map_err(Fault::at(target))?;
    if held.is_some_and(|held| held.is_symlink()) {
        return Err(Fault::Linked {
            path: target.to_path_buf(),
        });
    }
    let (partial, file) = opened(target, rights)?;
    match filled((&partial, &file), target, text) {
        Ok(()) => Ok(()),
        Err(error) => Err(abandoned(target, partial, error)),
    }
}

pub fn sweep(root: &Path, files: &[String]) -> Result<Vec<String>, Fault> {
    let mut removed = Vec::new();
    for relative in files.iter().filter(|relative| is_partial(relative)) {
        let path = root.join(relative);
        let Holder::Departed(_claim) = holder(&path)? else {
            continue;
        };
        if present(fs::remove_file(&path))
            .map_err(Fault::at(&path))?
            .is_some()
        {
            removed.push(relative.clone());
        }
    }
    Ok(removed)
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::os::unix::fs::PermissionsExt;

    use super::{OWNER, Rights, opened};
    use crate::tests::folder::{Folder, done};

    #[test]
    fn a_temporary_holds_the_rights_of_its_target_before_it_holds_any_text() {
        let folder = Folder::made("rights");
        let target = folder.path("record");
        done(fs::write(&target, "old"));
        done(fs::set_permissions(
            &target,
            fs::Permissions::from_mode(OWNER),
        ));
        let (_, file) = done(opened(&target, Rights::Kept));
        let read = done(file.metadata());
        assert_eq!((read.permissions().mode() & 0o777, read.len()), (OWNER, 0));
    }
}
