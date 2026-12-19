use std::time::Duration;

use super::{Taking, discard_stale};

#[test]
fn only_pending_targets_of_the_old_size_are_discarded() {
    let mut target = Some((800, 600));
    discard_stale(&mut target, (800, 600), |size| *size);
    assert_eq!(target, Some((800, 600)));
    discard_stale(&mut target, (1920, 1080), |size| *size);
    assert!(target.is_none());
}

#[test]
fn a_failed_gpu_copy_retries_in_memory_without_the_stale_timestamp() {
    let mut taking = Taking {
        at: Some(Duration::from_secs(3)),
        ..Taking::default()
    };
    taking.failed(true);
    assert!(taking.unshared);
    assert!(!taking.over);
    assert!(taking.at.is_none());
    taking.failed(false);
    assert!(taking.over);
    assert!(taking.shot().is_none());
}
