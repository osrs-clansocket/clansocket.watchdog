use crate::history_types::{DAY_MS, HOUR_MS};

pub const JUMP_MS: i64 = DAY_MS;
pub const HOLD_MS: i64 = HOUR_MS;

#[derive(Debug, Default)]
struct Ahead {
    since: i64,
    last: i64,
}

#[derive(Debug, Default)]
pub struct Clock {
    trusted: Option<i64>,
    ahead: Option<Ahead>,
}

impl Clock {
    pub fn after(newest: Option<i64>) -> Self {
        Self {
            trusted: newest,
            ahead: None,
        }
    }

    pub fn is_settled(&self) -> bool {
        self.ahead.is_none()
    }

    pub fn settles(&mut self, now: i64) -> bool {
        let trusted = self.trusted.unwrap_or(now);
        if now <= trusted + JUMP_MS {
            self.trusted = Some(trusted.max(now));
            self.ahead = None;
            return true;
        }
        let since = match &self.ahead {
            Some(ahead) if (ahead.last..=ahead.last + JUMP_MS).contains(&now) => ahead.since,
            _ => now,
        };
        if now - since >= HOLD_MS {
            self.trusted = Some(now);
            self.ahead = None;
            return true;
        }
        self.ahead = Some(Ahead { since, last: now });
        false
    }
}

#[cfg(test)]
#[path = "../tests/clock.test.rs"]
mod tests;
