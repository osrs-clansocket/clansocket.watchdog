use std::collections::HashMap;
use std::net::{IpAddr, Ipv6Addr};
use std::time::{Duration, Instant};

const BURST: f64 = 30.0;
const REFILL_PER_SECOND: f64 = 1.0;
const LIMITER_IDLE: Duration = Duration::from_secs(540);
const PRUNE_INTERVAL: Duration = Duration::from_secs(30);
const LIMITER_KEYS: usize = 16_384;
const NETWORK_MASK: u128 = !0 << 64;

struct Bucket {
    tokens: f64,
    last: Instant,
}

impl Bucket {
    const fn full(now: Instant) -> Self {
        Self {
            tokens: BURST,
            last: now,
        }
    }

    fn allow(&mut self, now: Instant) -> bool {
        let waited = now.duration_since(self.last).as_secs_f64();
        self.tokens = waited.mul_add(REFILL_PER_SECOND, self.tokens).min(BURST);
        self.last = now;
        if self.tokens < 1.0 {
            return false;
        }
        self.tokens -= 1.0;
        true
    }
}

pub struct Limiter {
    buckets: HashMap<IpAddr, Bucket>,
    others: Bucket,
    pruned: Instant,
}

fn network(ip: IpAddr) -> IpAddr {
    match ip.to_canonical() {
        IpAddr::V6(address) => IpAddr::V6(Ipv6Addr::from_bits(address.to_bits() & NETWORK_MASK)),
        address @ IpAddr::V4(_) => address,
    }
}

impl Limiter {
    pub fn new(now: Instant) -> Self {
        Self {
            buckets: HashMap::new(),
            others: Bucket::full(now),
            pruned: now,
        }
    }

    pub fn prune(&mut self, now: Instant) {
        if now.duration_since(self.pruned) < PRUNE_INTERVAL {
            return;
        }
        self.pruned = now;
        self.buckets
            .retain(|_, bucket| now.duration_since(bucket.last) < LIMITER_IDLE);
    }

    pub fn allow(&mut self, ip: IpAddr, now: Instant) -> bool {
        let caller = network(ip);
        if self.buckets.len() >= LIMITER_KEYS && !self.buckets.contains_key(&caller) {
            return self.others.allow(now);
        }
        self.buckets
            .entry(caller)
            .or_insert_with(|| Bucket::full(now))
            .allow(now)
    }
}

#[cfg(test)]
#[path = "../tests/address.test.rs"]
mod tests;
