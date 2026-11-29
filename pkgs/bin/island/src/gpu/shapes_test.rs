use super::Shapes;

#[test]
fn finds_by_words_and_style() {
    let mut shapes = Shapes::new(16);
    shapes.insert("hello", 1_u32, 'a');
    shapes.insert("hello", 2_u32, 'b');
    assert_eq!(shapes.get("hello", 1), Some('a'));
    assert_eq!(shapes.get("hello", 2), Some('b'));
    assert_eq!(shapes.get("hello", 3), None);
    assert_eq!(shapes.get("other", 1), None);
}

#[test]
fn keeps_what_was_used_lately_when_full() {
    let mut shapes = Shapes::new(4);
    for word in ["a", "b", "c", "d"] {
        shapes.insert(word, 0_u8, word.to_owned());
    }
    for _ in 0..4 {
        assert!(shapes.get("a", 0).is_some());
    }
    shapes.insert("e", 0, "e".to_owned());
    assert_eq!(shapes.get("a", 0).as_deref(), Some("a"));
    assert_eq!(shapes.get("e", 0).as_deref(), Some("e"));
    assert_eq!(shapes.get("b", 0), None);
    assert!(shapes.len() <= 4);
}
