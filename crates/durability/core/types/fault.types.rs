use std::error::Error;
use std::path::{Path, PathBuf};
use std::{fmt, io};

const FOLDERLESS: &str = "no folder";
const JOINED: &str = "a line break inside one line";
const LINKED: &str = "a link stands in the place of the file";
const REPLACED: &str = "another program replaced the file while it was claimed";

#[derive(Debug)]
pub enum Fault {
    Folderless {
        path: PathBuf,
    },
    Joined {
        path: PathBuf,
    },
    Linked {
        path: PathBuf,
    },
    Replaced {
        path: PathBuf,
    },
    Broken {
        path: PathBuf,
        line: usize,
        cause: String,
    },
    Untimely {
        cause: String,
    },
    Failed {
        path: PathBuf,
        error: io::Error,
    },
    Left {
        path: PathBuf,
        error: io::Error,
        partial: PathBuf,
        kept: io::Error,
    },
}

impl Fault {
    pub(crate) fn at(path: &Path) -> impl Fn(io::Error) -> Self {
        move |error| Self::Failed {
            path: path.to_path_buf(),
            error,
        }
    }
}

impl fmt::Display for Fault {
    fn fmt(&self, form: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Folderless { path } => write!(form, "{}: {FOLDERLESS}", path.display()),
            Self::Joined { path } => write!(form, "{}: {JOINED}", path.display()),
            Self::Linked { path } => write!(form, "{}: {LINKED}", path.display()),
            Self::Replaced { path } => write!(form, "{}: {REPLACED}", path.display()),
            Self::Broken { path, line, cause } => {
                write!(form, "{}:{line}: {cause}", path.display())
            }
            Self::Untimely { cause } => write!(form, "the clock gives no time: {cause}"),
            Self::Failed { path, error } => write!(form, "{}: {error}", path.display()),
            Self::Left {
                path,
                error,
                partial,
                kept,
            } => write!(
                form,
                "{}: {error}; {}: {kept}",
                path.display(),
                partial.display()
            ),
        }
    }
}

impl Error for Fault {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Failed { error, .. } | Self::Left { error, .. } => Some(error),
            Self::Folderless { .. }
            | Self::Joined { .. }
            | Self::Linked { .. }
            | Self::Replaced { .. }
            | Self::Untimely { .. }
            | Self::Broken { .. } => None,
        }
    }
}

impl From<Fault> for io::Error {
    fn from(fault: Fault) -> Self {
        let kind = match &fault {
            Fault::Failed { error, .. } | Fault::Left { error, .. } => error.kind(),
            Fault::Folderless { .. } | Fault::Joined { .. } | Fault::Linked { .. } => {
                io::ErrorKind::InvalidInput
            }
            Fault::Replaced { .. } => io::ErrorKind::ResourceBusy,
            Fault::Untimely { .. } | Fault::Broken { .. } => io::ErrorKind::InvalidData,
        };
        Self::new(kind, fault)
    }
}
