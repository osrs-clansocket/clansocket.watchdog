use std::collections::HashMap;
use std::net::{IpAddr, Ipv6Addr};
use std::time::{Duration, Instant};

const PRUNE_INTERVAL: Duration = Duration::from_secs(30);
const NETWORK_MASK: u128 = !0 << 64;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Limit {
    pub burst: f64,
    pub refill: f64,
    pub idle: Duration,
    pub keys: usize,
}

pub const CALLERS: Limit = Limit {
    burst: 30.0,
    refill: 1.0,
    idle: Duration::from_secs(540),
    keys: 16_384,
};

struct Bucket {
    tokens: f64,
    last: Instant,
}

impl Bucket {
    const fn full(limit: &Limit, now: Instant) -> Self {
        Self {
            tokens: limit.burst,
            last: now,
        }
    }

    fn allow(&mut self, limit: &Limit, now: Instant) -> bool {
        let waited = now.duration_since(self.last).as_secs_f64();
        self.tokens = waited.mul_add(limit.refill, self.tokens).min(limit.burst);
        self.last = now;
        if self.tokens < 1.0 {
            return false;
        }
        self.tokens -= 1.0;
        true
    }
}

pub struct Limiter {
    limit: Limit,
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
    pub fn new(limit: Limit, now: Instant) -> Self {
        Self {
            limit,
            buckets: HashMap::new(),
            others: Bucket::full(&limit, now),
            pruned: now,
        }
    }

    pub fn prune(&mut self, now: Instant) {
        if now.duration_since(self.pruned) < PRUNE_INTERVAL {
            return;
        }
        self.pruned = now;
        let idle = self.limit.idle;
        self.buckets
            .retain(|_, bucket| now.duration_since(bucket.last) < idle);
    }

    pub fn allow(&mut self, ip: IpAddr, now: Instant) -> bool {
        let caller = network(ip);
        let limit = self.limit;
        if self.buckets.len() >= limit.keys && !self.buckets.contains_key(&caller) {
            return self.others.allow(&limit, now);
        }
        self.buckets
            .entry(caller)
            .or_insert_with(|| Bucket::full(&limit, now))
            .allow(&limit, now)
    }
}

#[cfg(test)]
#[path = "../tests/address.test.rs"]
mod tests;
