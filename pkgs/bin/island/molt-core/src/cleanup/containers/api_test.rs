use super::*;

#[test]
fn volume_names_are_one_path_segment() {
    assert_eq!(path_segment("my_vol-1.2"), "my_vol-1.2");
    assert_eq!(path_segment("a/b c"), "a%2Fb%20c");
}
