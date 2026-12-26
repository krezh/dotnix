use super::{statvfs_bytes, unescaped};

#[test]
fn mount_paths_are_unescaped() {
    assert_eq!(
        unescaped(r"/run/media/me/My\040Drive"),
        "/run/media/me/My Drive"
    );
    assert_eq!(unescaped(r"/a\011b\012c\134d"), "/a\tb\nc\\d");
    assert_eq!(unescaped(r"/plain\0x"), r"/plain\0x");
}

#[test]
fn statvfs_bytes_rejects_overflowing_products() {
    assert_eq!(statvfs_bytes(4096, 100, 25), Some((75 * 4096, 100 * 4096)));
    assert_eq!(statvfs_bytes(4096, u64::MAX, 0), None);
    assert_eq!(statvfs_bytes(4096, 10, u64::MAX), None);
}
