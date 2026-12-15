use std::time::{Duration, UNIX_EPOCH};

use super::parse_retry_after;

#[test]
fn parses_retry_after_seconds_and_invalid_values() {
    let now = UNIX_EPOCH + Duration::from_secs(1_700_000_000);

    assert_eq!(parse_retry_after("7", now), Some(Duration::from_secs(7)));
    assert_eq!(parse_retry_after(" 7 ", now), Some(Duration::from_secs(7)));
    assert_eq!(parse_retry_after("invalid", now), None);
    assert_eq!(parse_retry_after("", now), None);
}

#[test]
fn parses_retry_after_http_dates_relative_to_now() {
    let now = UNIX_EPOCH + Duration::from_secs(1_700_000_000);
    let future = httpdate::fmt_http_date(now + Duration::from_secs(12));
    let past = httpdate::fmt_http_date(now - Duration::from_secs(5));

    assert_eq!(
        parse_retry_after(&future, now),
        Some(Duration::from_secs(12))
    );
    assert_eq!(parse_retry_after(&past, now), Some(Duration::ZERO));
}
