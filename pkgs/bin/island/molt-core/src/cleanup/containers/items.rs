use crate::cleanup::{CleanupGroup, CleanupItem};

/// What a named volume no container uses is listed as, so cleaning removes only those shown.
pub(super) const UNUSED_VOLUME: &str = "Unused local volume";

pub(super) fn item(label: String, detail: String, size: i64) -> CleanupItem {
    CleanupItem {
        label,
        detail,
        bytes: u64::try_from(size).ok(),
        path: None,
    }
}

pub(super) fn short_id(id: &str) -> &str {
    let id = id.strip_prefix("sha256:").unwrap_or(id);
    id.get(..12).unwrap_or(id)
}

pub(super) fn shown_volumes(group: &CleanupGroup) -> Vec<&str> {
    group
        .items
        .iter()
        .filter(|item| item.detail == UNUSED_VOLUME)
        .map(|item| item.label.as_str())
        .collect()
}

pub(super) fn sort(items: &mut [CleanupItem]) {
    items.sort_by(|left, right| {
        right
            .bytes
            .cmp(&left.bytes)
            .then_with(|| left.label.cmp(&right.label))
    });
}
