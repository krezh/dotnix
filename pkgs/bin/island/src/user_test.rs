#![forbid(unsafe_code)]

use super::{current_cstr, lookup_with_initial, name_in_buffer};

#[test]
fn nss_name_is_bounded_and_keeps_non_utf8_bytes_for_pam() {
    let buffer = b"prefix\0a\xff\0rest";
    let at = |i| buffer.as_ptr().wrapping_add(i).cast();
    assert_eq!(name_in_buffer(buffer, at(7)).unwrap().to_bytes(), b"a\xff");
    assert!(name_in_buffer(buffer, at(10)).is_none());
    assert!(name_in_buffer(buffer, at(buffer.len())).is_none());
    assert!(name_in_buffer(buffer, std::ptr::null()).is_none());
    assert!(name_in_buffer(buffer, c"outside".as_ptr()).is_none());
}

#[test]
fn a_tiny_buffer_still_resolves_the_superuser() {
    let name = lookup_with_initial(0, 1).expect("no name for uid 0");
    assert!(!name.is_empty());
    assert_eq!(Some(name), lookup_with_initial(0, 4096));
}

#[test]
fn getpwuid_r_retries_erange_and_matches_full_buffer() {
    let uid = rustix::process::getuid().as_raw();
    let small = lookup_with_initial(uid, 1);
    let large = lookup_with_initial(uid, 4096);
    assert_eq!(small, large);
    assert_eq!(small, current_cstr());
}

#[test]
fn getpwuid_r_returns_none_for_missing_uid() {
    assert!(lookup_with_initial(u32::MAX - 1, 64).is_none());
}
