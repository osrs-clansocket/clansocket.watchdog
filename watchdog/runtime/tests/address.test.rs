use super::*;

#[test]
fn an_address_is_limited_after_its_burst() {
    let mut limiter = Limiter::default();
    let ip = IpAddr::from([127, 0, 0, 1]);
    let now = Instant::now();
    let allowed = (0..40).filter(|_| limiter.allow(ip, now)).count();
    assert_eq!(allowed, 30);
}
