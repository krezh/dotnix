use super::*;

const XRGB: u32 = u32::from_le_bytes(*b"XR24");
const ARGB: u32 = u32::from_le_bytes(*b"AR24");
const ABGR: u32 = u32::from_le_bytes(*b"AB24");

#[test]
fn picks_the_best_format_the_encoder_takes() {
    let mut constraints = Constraints::default();
    constraints.formats = vec![(ABGR, vec![0]), (ARGB, vec![1]), (XRGB, vec![2])];
    assert_eq!(constraints.format(), Some(&(XRGB, vec![2])));

    constraints.formats = vec![(ABGR, vec![0]), (ARGB, vec![1])];
    assert_eq!(constraints.format(), Some(&(ARGB, vec![1])));

    constraints.formats = vec![(ABGR, vec![0])];
    assert_eq!(constraints.format(), None);
}

#[test]
fn constraints_after_done_replace_the_old_set() {
    let mut constraints = Constraints::default();
    constraints.update().width = Some(1920);
    constraints.update().formats.push((XRGB, vec![0]));
    constraints.done = true;

    constraints.update().width = Some(1280);
    assert_eq!(constraints.width, Some(1280));
    assert!(constraints.formats.is_empty());
    assert!(!constraints.done);

    constraints.update().height = Some(720);
    assert_eq!(constraints.width, Some(1280));
    assert_eq!(constraints.height, Some(720));
}
