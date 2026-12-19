use super::layout;

#[test]
fn layout_rejects_zero_and_overflowing_extents() {
    assert_eq!(layout((0, 10)), None);
    assert_eq!(layout((10, 0)), None);
    assert_eq!(layout((u32::MAX, 1)), None);
    assert_eq!(layout((1 << 20, 1 << 12)), None);
    assert_eq!(layout((100, 50)), Some((100, 50, 400, 20_000)));
}
