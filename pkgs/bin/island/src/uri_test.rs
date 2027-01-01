use std::path::PathBuf;

use super::{local_path, of_path};

#[test]
fn escapes_are_read() {
    assert_eq!(
        local_path("file:///home/me/My%20Music/caf%C3%A9.jpg"),
        Some(PathBuf::from("/home/me/My Music/café.jpg"))
    );
}

#[test]
fn localhost_is_left_out() {
    assert_eq!(
        local_path("file://localhost/tmp/a.png"),
        Some(PathBuf::from("/tmp/a.png"))
    );
}

#[test]
fn anything_else_is_no_path() {
    assert_eq!(local_path("https://example.com/a.png"), None);
    assert_eq!(local_path("/tmp/a.png"), None);
    assert_eq!(local_path("file:///tmp/%zz"), None);
}

#[test]
fn a_path_comes_back_from_its_uri() {
    let path = PathBuf::from("/home/me/50% off, #1 café.iso");
    let uri = of_path(&path);
    assert_eq!(uri, "file:///home/me/50%25%20off%2C%20%231%20caf%C3%A9.iso");
    assert_eq!(local_path(&uri), Some(path));
}
