use std::collections::HashMap;
use std::net::IpAddr;
use std::time::{Duration, Instant};

const BURST: f64 = 30.0;
const REFILL_PER_SECOND: f64 = 1.0;
const LIMITER_IDLE: Duration = Duration::from_secs(600);

#[derive(Default)]
pub struct Limiter {
    buckets: HashMap<IpAddr, (f64, Instant)>,
}

impl Limiter {
    pub fn allow(&mut self, ip: IpAddr, now: Instant) -> bool {
        self.buckets
            .retain(|_, (_, last)| now.duration_since(*last) < LIMITER_IDLE);
        let (tokens, last) = self.buckets.entry(ip).or_insert((BURST, now));
        *tokens =
            (*tokens + now.duration_since(*last).as_secs_f64() * REFILL_PER_SECOND).min(BURST);
        *last = now;
        if *tokens < 1.0 {
            return false;
        }
        *tokens -= 1.0;
        true
    }
}

#[cfg(test)]
#[path = "../tests/address.test.rs"]
mod tests;
