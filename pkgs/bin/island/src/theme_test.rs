use super::{ACCENTS, BASE, TEXT, from_oklch, mix, oklch};

#[test]
fn colors_come_back_from_oklch_as_they_went() {
    for rgb in ACCENTS.into_iter().chain([BASE, TEXT, 0x000000, 0xffffff]) {
        let back = from_oklch(oklch(rgb));
        for shift in [16, 8, 0] {
            let (a, b) = ((rgb >> shift) & 0xff, (back >> shift) & 0xff);
            assert!(a.abs_diff(b) <= 1, "{rgb:06x} came back as {back:06x}");
        }
    }
}

#[test]
fn mixing_runs_from_one_color_to_the_other() {
    assert_eq!(mix(0x000000, 0xffffff, 0.0), 0x000000);
    assert_eq!(mix(0x000000, 0xffffff, 1.0), 0xffffff);
    assert_eq!(mix(0x000000, 0xff0000, 0.5), 0x800000);
}
