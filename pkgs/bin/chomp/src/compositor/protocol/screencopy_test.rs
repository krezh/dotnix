use super::{CaptureState, checked_shm_layout, matches_active};

#[test]
fn frame_and_sync_events_reject_stale_and_missing_proxies() {
    assert!(matches_active(Some(&7u32), &7u32));
    assert!(!matches_active(Some(&7u32), &6u32));
    assert!(!matches_active::<u32>(None, &7u32));
}

#[test]
fn screencopy_waits_for_the_version_specific_end_of_the_offer() {
    let mut state = CaptureState::default();
    assert!(!state.offer_finished(1));
    state.width = Some(640);
    assert!(state.offer_finished(1));
    assert!(state.offer_finished(2));
    assert!(!state.offer_finished(3));
    state.buffer_done = true;
    assert!(state.offer_finished(3));

    let rejected = CaptureState {
        failed: true,
        ..CaptureState::default()
    };
    assert!(rejected.offer_finished(3));
}

#[test]
fn capture_state_distinguishes_ready_failed_and_timed_out() {
    let mut state = CaptureState::default();
    assert!(!state.is_complete());
    assert!(state.to_result().is_err());

    state.ready = true;
    assert!(state.is_complete());
    assert!(state.to_result().is_ok());

    state.failed = true;
    assert!(state.is_complete());
    assert!(state.to_result().is_err());
}

#[test]
fn checked_shm_layout_rejects_overflow_and_invalid_geometry() {
    let valid = checked_shm_layout(1920, 1080, 1920 * 4).unwrap();
    assert_eq!(valid.width, 1920);
    assert_eq!(valid.height, 1080);
    assert_eq!(valid.stride, 7680);
    assert_eq!(valid.pool_size, 1920 * 1080 * 4);

    assert!(checked_shm_layout(0, 10, 40).is_err());
    assert!(checked_shm_layout(10, 0, 40).is_err());
    assert!(checked_shm_layout(10, 10, 39).is_err());
    assert!(checked_shm_layout(u32::MAX, 1, 4).is_err());
    assert!(checked_shm_layout(100_000, 100_000, 400_000).is_err());
    assert!(checked_shm_layout(1, (i32::MAX as u32) + 1, 4).is_err());
}
