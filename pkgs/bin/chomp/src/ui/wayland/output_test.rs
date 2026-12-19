use crate::replay::{ReplayStatus, ServiceState};

#[test]
fn overlay_pool_fits_a_padded_slot_and_rejects_invalid_wayland_sizes() {
    use super::rendering::frame_layout;
    let (stride, bytes) = frame_layout(641, 481).unwrap();
    assert_eq!(stride, 641 * 4);
    assert_eq!(bytes, (stride as usize * 481).next_multiple_of(64));
    for size in [
        (0, 1),
        (1, -1),
        (-1, 1),
        (1, 0),
        (i32::MAX, 1),
        (1, i32::MAX),
        (1, i32::MAX / 4),
    ] {
        assert!(frame_layout(size.0, size.1).is_err());
    }
}

#[test]
fn replay_status_truthfully_reflects_save_readiness() {
    let mut status = ReplayStatus {
        state: ServiceState::Buffering,
        target: Some("game".to_string()),
        target_app: None,
        target_title: None,
        duration_seconds: 30,
        buffered_millis: 12500,
        buffered_bytes: 1024 * 1024 * 50,
        message: None,
    };
    assert!(status.can_save());

    // Retaining after exit retains savability while buffered frames remain
    status.state = ServiceState::RetainingAfterExit;
    assert!(status.can_save());

    // Empty buffer cannot be saved
    status.buffered_millis = 0;
    assert!(!status.can_save());

    // Waiting for target has no frames to save
    status.state = ServiceState::WaitingForTarget;
    assert!(!status.can_save());

    // Suspended or Failed cannot save
    status.state = ServiceState::Suspended;
    assert!(!status.can_save());
    status.state = ServiceState::Failed;
    assert!(!status.can_save());
}
