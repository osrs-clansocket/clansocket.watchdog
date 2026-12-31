use std::error::Error;
use std::fmt;

const JOINER: &str = ", ";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Fault {
    Unknown(String),
    Stray(String),
    Twice(String),
    Valueless {
        flag: String,
        admits: String,
    },
    Refused {
        flag: String,
        found: String,
        admits: String,
    },
    Missing(String),
    Lacking(String),
    NoneOf(Vec<String>),
    Several(Vec<String>),
    Encoded(String),
    Unset(String),
    Doubled {
        name: &'static str,
        file: String,
    },
    Unread {
        name: String,
        cause: String,
    },
    Malformed {
        file: String,
        line: usize,
    },
}

fn listed(flags: &[String]) -> String {
    let named: Vec<String> = flags.iter().map(|flag| format!("--{flag}")).collect();
    named.join(JOINER)
}

impl fmt::Display for Fault {
    fn fmt(&self, form: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unknown(flag) => write!(form, "{flag}: no flag of this command"),
            Self::Stray(word) => write!(form, "{word}: no word of this command"),
            Self::Twice(flag) => write!(form, "--{flag}: given twice"),
            Self::Valueless { flag, admits } => {
                write!(form, "--{flag}: no value, and it takes {admits}")
            }
            Self::Refused {
                flag,
                found,
                admits,
            } => write!(form, "--{flag}: found \"{found}\", and it takes {admits}"),
            Self::Missing(flag) => write!(form, "--{flag}: required and missing"),
            Self::Lacking(operand) => write!(form, "<{operand}>: required and missing"),
            Self::NoneOf(flags) => write!(form, "one of {} is required", listed(flags)),
            Self::Several(flags) => write!(form, "only one of {} is allowed", listed(flags)),
            Self::Encoded(name) => write!(form, "{name}: not readable as text"),
            Self::Unset(name) => write!(form, "{name}: required and not set"),
            Self::Doubled { name, file } => write!(form, "{name} and {file}: only one may be set"),
            Self::Unread { name, cause } => {
                write!(form, "{name}: the file it names is not readable: {cause}")
            }
            Self::Malformed { file, line } => {
                write!(form, "{file}: line {line} is no NAME=value")
            }
        }
    }
}

impl Error for Fault {}
