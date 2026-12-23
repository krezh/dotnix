use super::*;

#[test]
fn a_wrong_field_is_red_whether_or_not_it_is_typed_in() {
    assert_eq!(edges(false, false), (0.0, 0.0));
    assert!(edges(true, false).0 > 0.0 && edges(true, false).1 == 0.0);
    for focused in [false, true] {
        let (lit, red) = edges(focused, true);
        assert!(lit == 0.0 && red > 0.0);
    }
}
