use std::time::Duration;

pub(super) const TIP_DELAY: Duration = Duration::from_millis(500);
pub(super) const LEAVE_GRACE: Duration = Duration::from_millis(500);
pub(super) const DEFAULT_FRAME_TIME: Duration = Duration::from_micros(16_667);
pub(super) const SHADOW_BELOW: f32 = 55.0;
/// Mouse buttons as Linux numbers them.
pub(super) const LEFT: u32 = 0x110;
pub(super) const RIGHT: u32 = 0x111;
/// How often what is under a still pointer is looked at again, rather than at every frame.
pub(super) const RETIP_EVERY: Duration = Duration::from_millis(100);
