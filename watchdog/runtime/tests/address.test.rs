use super::*;

const TEN_MINUTES: Duration = Duration::from_secs(600);

fn numbered(number: u32) -> IpAddr {
    IpAddr::from(number.to_be_bytes())
}

#[test]
fn an_address_is_limited_after_its_burst() {
    let now = Instant::now();
    let mut limiter = Limiter::new(CALLERS, now);
    let ip = IpAddr::from([127, 0, 0, 1]);
    let allowed = (0..40).filter(|_| limiter.allow(ip, now)).count();
    assert_eq!(allowed, 30);
}

#[test]
fn an_idle_address_leaves_with_no_further_request() {
    let start = Instant::now();
    let mut limiter = Limiter::new(CALLERS, start);
    assert!(limiter.allow(numbered(1), start));
    let mut now = start;
    while now + PRUNE_INTERVAL < start + TEN_MINUTES {
        now += PRUNE_INTERVAL;
        limiter.prune(now);
    }
    assert!(limiter.buckets.is_empty(), "held past {TEN_MINUTES:?}");
}

#[test]
fn a_caller_that_returns_keeps_its_spent_bucket() {
    let start = Instant::now();
    let mut limiter = Limiter::new(CALLERS, start);
    for _ in 0..30 {
        assert!(limiter.allow(numbered(1), start));
    }
    limiter.prune(start + PRUNE_INTERVAL);
    assert!(!limiter.allow(numbered(1), start));
}

#[test]
fn a_full_store_holds_its_count_and_one_share_for_the_others() {
    let now = Instant::now();
    let mut limiter = Limiter::new(CALLERS, now);
    for number in 0..=u32::try_from(CALLERS.keys).unwrap_or(u32::MAX) {
        assert!(limiter.allow(numbered(number), now));
    }
    assert_eq!(limiter.buckets.len(), CALLERS.keys);
    let further = (1..=40_u32)
        .filter(|step| limiter.allow(numbered(u32::MAX - step), now))
        .count();
    assert_eq!(further, 29);
    assert!(limiter.allow(numbered(0), now));
}

#[test]
fn a_limit_given_as_data_sets_the_burst_the_refill_and_the_key_cap() {
    let start = Instant::now();
    let small = Limit {
        burst: 2.0,
        refill: 0.5,
        idle: Duration::from_secs(60),
        keys: 1,
    };
    let mut limiter = Limiter::new(small, start);
    let allowed = (0..5).filter(|_| limiter.allow(numbered(1), start)).count();
    assert_eq!(allowed, 2);
    assert!(!limiter.allow(numbered(1), start + Duration::from_secs(1)));
    assert!(limiter.allow(numbered(1), start + Duration::from_secs(3)));
    assert!(limiter.allow(numbered(2), start));
    assert!(limiter.allow(numbered(3), start));
    assert!(!limiter.allow(numbered(4), start));
    assert_eq!(limiter.buckets.len(), 1);
}

#[test]
fn one_network_of_ipv6_counts_as_one_caller() {
    let now = Instant::now();
    let mut limiter = Limiter::new(CALLERS, now);
    let near = |last: u16| IpAddr::from([0x2001, 0xdb8, 0, 1, 0, 0, 0, last]);
    let allowed = (0..40)
        .filter(|last| limiter.allow(near(*last), now))
        .count();
    assert_eq!(allowed, 30);
    assert!(limiter.allow(IpAddr::from([0x2001, 0xdb8, 0, 2, 0, 0, 0, 1]), now));
}
