use super::options;

#[test]
fn options_after_the_separator_are_literal_text() {
    let args = ["--json", "send", "--", "--help", "--json", "--"];
    let (words, json, help) = options(args.into_iter().map(String::from).collect());
    assert!(json);
    assert!(!help);
    assert_eq!(words, ["send", "--help", "--json", "--"]);
}
