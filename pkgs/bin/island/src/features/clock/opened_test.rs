use super::*;

#[test]
fn finds_each_address_without_what_ends_its_sentence() {
    let text = "Notes: https://example.com/notes.\nMap (http://example.com/map) and https";
    let found = links::find(text);
    let addresses: Vec<&str> = found.iter().map(|(_, link)| link.as_str()).collect();
    assert_eq!(
        addresses,
        ["https://example.com/notes", "http://example.com/map"]
    );
    assert!(
        found
            .iter()
            .all(|(range, link)| text[range.clone()] == **link)
    );
}

#[test]
fn every_part_of_linked_words_has_one_style() {
    let words = "See https://example.com now".to_owned();
    let found = links::find(&words);
    let Block::Text(text) = linked(words, found, SUBTEXT1) else {
        unreachable!()
    };
    let ranges: Vec<Range<usize>> = text.spans.iter().map(|(range, _)| range.clone()).collect();
    assert_eq!(ranges, [0..4, 4..23, 23..27]);
    assert!(text.spans[1].1.link && text.spans[1].1.color.is_none());
}
