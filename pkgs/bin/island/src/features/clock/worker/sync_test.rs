use super::{RETRY_FILE, backoff};

#[test]
fn retries_double_until_the_backoff_limit() {
    assert_eq!(backoff(RETRY_FILE, 1), RETRY_FILE);
    assert_eq!(backoff(RETRY_FILE, 2), RETRY_FILE * 2);
    assert_eq!(backoff(RETRY_FILE, u32::MAX), RETRY_FILE * 1024);
}
