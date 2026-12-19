#![forbid(unsafe_code)]

use super::{Password, ROOM, SecretBytes, SecretPage, page_size};

#[test]
fn a_character_goes_whole_however_long() {
    let mut password = Password::new().unwrap();
    password.push("a");
    password.push("å");
    password.push("🔒");
    password.pop();
    assert_eq!(password.bytes(), "aå".as_bytes());
    assert!(
        password.page.as_slice()[password.length..]
            .iter()
            .all(|&byte| byte == 0)
    );
    password.pop();
    assert_eq!(password.bytes(), b"a");
    assert!(
        password.page.as_slice()[password.length..]
            .iter()
            .all(|&byte| byte == 0)
    );
    password.pop();
    password.pop();
    assert!(password.is_empty());
    assert!(password.page.as_slice().iter().all(|&byte| byte == 0));
}

#[test]
fn clearing_leaves_nothing_behind() {
    let mut password = Password::new().unwrap();
    password.push("hunter2");
    password.clear();
    assert!(password.is_empty());
    assert!(password.page.as_slice().iter().all(|byte| *byte == 0));
}

#[test]
fn it_never_outgrows_its_room() {
    let mut password = Password::new().unwrap();
    assert!(!password.push(&"x".repeat(ROOM)));
    assert!(password.is_empty());
    assert!(password.push(&"x".repeat(ROOM - 1)));
    assert!(!password.push("x"));
}

fn vma_flags(addr: usize) -> Option<String> {
    let smaps = std::fs::read_to_string("/proc/self/smaps").ok()?;
    let mut matched = false;
    for line in smaps.lines() {
        if let Some((range, _)) = line.split_once(' ')
            && let Some((start, end)) = range.split_once('-')
            && let (Ok(start), Ok(end)) = (
                usize::from_str_radix(start, 16),
                usize::from_str_radix(end, 16),
            )
        {
            matched = addr >= start && addr < end;
            continue;
        }
        if matched && let Some(flags) = line.strip_prefix("VmFlags:") {
            return Some(flags.trim().to_owned());
        }
    }
    None
}

#[test]
fn passwords_occupy_distinct_aligned_pages() {
    let page = page_size();
    let mut first = Password::new().unwrap();
    let mut second = Password::new().unwrap();
    first.push("alpha");
    second.push("beta");

    let first_addr = first.page.as_slice().as_ptr() as usize;
    let second_addr = second.page.as_slice().as_ptr() as usize;
    assert_eq!(first_addr % page, 0);
    assert_eq!(second_addr % page, 0);
    assert!(first.page.mapping.len() >= ROOM);
    assert_eq!(first.page.mapping.len() % page, 0);
    assert_ne!(first_addr / page, second_addr / page);

    if let Some(flags) = vma_flags(first_addr) {
        assert!(flags.split_whitespace().any(|flag| flag == "dd"));
        assert!(
            flags
                .split_whitespace()
                .any(|flag| matches!(flag, "wf" | "dc"))
        );
        if first.page.locked {
            assert!(flags.split_whitespace().any(|flag| flag == "lo"));
        }
    }

    drop(second);

    assert_eq!(first.bytes(), b"alpha");
    if first.page.locked
        && let Some(flags) = vma_flags(first_addr)
    {
        assert!(flags.split_whitespace().any(|flag| flag == "lo"));
    }
}

#[test]
fn secret_page_returns_error_on_mmap_failure_and_bad_capacity() {
    assert!(SecretPage::new(isize::MAX as usize).is_err());
    assert!(SecretPage::new(0).is_err());
    assert!(SecretPage::new(usize::MAX).is_err());

    let bytes = SecretBytes::from_slice(b"key-material").unwrap();
    assert_eq!(bytes.as_bytes(), b"key-material");
}
