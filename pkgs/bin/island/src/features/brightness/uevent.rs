//! The kernel's device events brightness hears: a backlight's level changing, wherever the change
//! came from, and monitors being plugged in or out.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Uevent {
    Backlight,
    Hotplug,
}

/// A message is `action@devpath` and then `KEY=value` fields, each ending in a NUL.
pub(super) fn parse(message: &[u8]) -> Option<Uevent> {
    let (mut action, mut subsystem, mut hotplug) = (None, None, false);
    for field in message.split(|&byte| byte == 0) {
        if let Some(value) = field.strip_prefix(b"ACTION=") {
            action = Some(value);
        } else if let Some(value) = field.strip_prefix(b"SUBSYSTEM=") {
            subsystem = Some(value);
        } else if field == b"HOTPLUG=1" {
            hotplug = true;
        }
    }
    match (action?, subsystem?) {
        (b"change", b"backlight") => Some(Uevent::Backlight),
        (b"change", b"drm") if hotplug => Some(Uevent::Hotplug),
        _ => None,
    }
}

#[cfg(test)]
#[path = "uevent_test.rs"]
mod tests;
