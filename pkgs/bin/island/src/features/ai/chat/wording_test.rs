use super::{prompt, questions};

#[test]
fn each_suggestion_is_a_numbered_line() {
    let lines = prompt(&["a page".to_owned(), "a song".to_owned()]);
    assert_eq!(lines, "1. a page\n2. a song\n");
}

#[test]
fn the_questions_come_from_the_structured_output() {
    let answer = r#"{"is_error":false,"structured_output":{"questions":[" What changed? ","Who made it?"]}}"#;
    assert_eq!(
        questions(answer, 2).unwrap(),
        ["What changed?", "Who made it?"]
    );
    let agy_answer = r#"{"conversation_id":"c1","status":"SUCCESS","structured_output":{"questions":["What broke?"]}}"#;
    assert_eq!(questions(agy_answer, 1).unwrap(), ["What broke?"]);
    assert!(questions(answer, 3).is_err());
    assert!(questions(r#"{"is_error":true}"#, 1).is_err());
    assert!(questions(r#"{"status":"ERROR","error":"failed"}"#, 1).is_err());
    assert!(questions("not json", 1).is_err());
}
