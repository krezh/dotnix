use super::SecretString;

#[test]
fn text_survives_growing_and_cloning() {
    let mut secret = SecretString::default();
    let long = "pässword".repeat(40);
    for letter in long.chars() {
        secret.push_str(letter.encode_utf8(&mut [0; 4]));
    }
    assert_eq!(secret.as_str(), long);
    assert_eq!(secret.clone().as_str(), long);
}

#[test]
fn truncating_keeps_the_start_and_ignores_a_longer_length() {
    let mut secret = SecretString::from("hunter2");
    secret.truncate(99);
    assert_eq!(secret.as_str(), "hunter2");
    secret.truncate(4);
    assert_eq!(secret.as_str(), "hunt");
    secret.truncate(0);
    assert!(secret.is_empty());
}

#[test]
fn debug_shows_nothing_of_the_text() {
    assert_eq!(
        format!("{:?}", SecretString::from("hunter2")),
        "SecretString(..)"
    );
}
