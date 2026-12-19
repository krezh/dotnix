use std::time::{Duration, Instant};

use super::{
    checksum, compute_deadline, echo, is_reply, query, remaining_budget, socket_timeout,
};

#[test]
fn an_echo_request_carries_its_sequence_and_a_valid_checksum() {
    let packet = echo(513);
    assert_eq!(packet[0], 8);
    assert_eq!(&packet[6..8], &[2, 1]);
    assert_eq!(checksum(&packet), 0);
}

#[test]
fn only_a_reply_to_the_same_sequence_counts() {
    let mut reply = echo(7);
    reply[0] = 0;
    assert!(is_reply(&reply, 7));
    assert!(!is_reply(&reply, 8));
    assert!(!is_reply(&echo(7), 7));
}

#[test]
fn a_query_names_each_label_and_asks_for_one_a_record() {
    let packet = query(0x1234, "example.com");
    assert_eq!(&packet[..2], &[0x12, 0x34]);
    assert_eq!(&packet[12..20], b"\x07example");
    assert_eq!(&packet[20..24], b"\x03com");
    assert_eq!(&packet[24..], &[0, 0, 1, 0, 1]);
}

#[test]
fn socket_timeout_rounds_sub_microsecond_and_rejects_zero_or_overflow() {
    assert!(socket_timeout(Duration::ZERO).is_none());
    let sub_us = socket_timeout(Duration::from_nanos(1)).unwrap();
    assert_eq!(sub_us, Duration::from_micros(1));
    let carry = socket_timeout(Duration::from_nanos(999_999_999)).unwrap();
    assert_eq!(carry, Duration::from_secs(1));
    let exact = socket_timeout(Duration::from_micros(2_500_000)).unwrap();
    assert_eq!(exact, Duration::from_millis(2_500));
    let max = Duration::new(libc::time_t::MAX as u64, 999_999_000);
    assert_eq!(socket_timeout(max), Some(max));
    assert!(socket_timeout(max + Duration::from_nanos(1)).is_none());
    assert!(socket_timeout(Duration::from_secs(u64::MAX)).is_none());

    let started = Instant::now();
    assert!(compute_deadline(started, Duration::ZERO).is_none());
    assert!(compute_deadline(started, Duration::from_secs(libc::time_t::MAX as u64)).is_none());
    let deadline = compute_deadline(started, Duration::from_millis(100)).unwrap();
    assert_eq!(
        remaining_budget(deadline, started + Duration::from_millis(40)),
        Some(Duration::from_millis(60))
    );
    assert_eq!(remaining_budget(deadline, deadline), None);
    assert_eq!(
        remaining_budget(deadline, deadline + Duration::from_millis(1)),
        None
    );
}
