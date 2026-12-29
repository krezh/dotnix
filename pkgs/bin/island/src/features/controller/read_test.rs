use std::path::Path;

use super::is_hidraw_path;

#[test]
fn matches_hidraw_device_paths() {
    assert!(is_hidraw_path(Path::new("/dev/hidraw0")));
    assert!(is_hidraw_path(Path::new("/dev/hidraw13")));
    assert!(!is_hidraw_path(Path::new("/dev/input/event0")));
    assert!(!is_hidraw_path(Path::new("/tmp/hidraw13")));
}
