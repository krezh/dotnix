use std::time::Duration;

use super::Playing;

#[test]
fn what_is_written_is_read_back() {
    let playing = Playing {
        seed: u64::MAX,
        since: Duration::new(86_400, 123_456_789),
    };
    assert_eq!(Playing::read(&playing.written()), Some(playing));
    assert_eq!(Playing::read(""), None);
    assert_eq!(Playing::read("7"), None);
}
