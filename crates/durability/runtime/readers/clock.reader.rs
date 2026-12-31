use std::time::{SystemTime, UNIX_EPOCH};

use crate::types::fault::Fault;

pub(crate) fn since(at: SystemTime) -> Result<u64, Fault> {
    let untimely = |cause: String| Fault::Untimely { cause };
    let since = at.duration_since(UNIX_EPOCH);
    let since = since.map_err(|error| untimely(error.to_string()))?;
    u64::try_from(since.as_millis()).map_err(|error| untimely(error.to_string()))
}

pub fn present_ms() -> Result<u64, Fault> {
    since(SystemTime::now())
}
