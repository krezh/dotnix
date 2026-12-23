use super::*;

#[test]
fn an_answer_that_does_not_read_is_no_step_back() {
    assert_eq!(
        step(r#"{"status":"behind","ahead_by":0}"#),
        Ok(StepState::Reached)
    );
    assert_eq!(
        step(r#"{"status":"diverged","ahead_by":3}"#),
        Ok(StepState::Pending { ahead_by: 3 })
    );
    assert!(step("<html>").is_err());
}

#[test]
fn parses_various_pr_reference_formats() {
    assert_eq!(
        parse_pr_ref("573942").unwrap(),
        ("NixOS".to_owned(), "nixpkgs".to_owned(), 573942)
    );
    assert_eq!(
        parse_pr_ref("#573942").unwrap(),
        ("NixOS".to_owned(), "nixpkgs".to_owned(), 573942)
    );
    assert_eq!(
        parse_pr_ref("nixpkgs#573942").unwrap(),
        ("NixOS".to_owned(), "nixpkgs".to_owned(), 573942)
    );
    assert_eq!(
        parse_pr_ref("nix-community/home-manager#123").unwrap(),
        ("nix-community".to_owned(), "home-manager".to_owned(), 123)
    );
    assert_eq!(
        parse_pr_ref("https://github.com/NixOS/nixpkgs/pull/573942").unwrap(),
        ("NixOS".to_owned(), "nixpkgs".to_owned(), 573942)
    );
    assert_eq!(
        parse_pr_ref("https://github.com/NixOS/nixpkgs/pull/573942/files").unwrap(),
        ("NixOS".to_owned(), "nixpkgs".to_owned(), 573942)
    );
    assert!(parse_pr_ref("").is_err());
    assert!(parse_pr_ref("not-a-pr").is_err());
}
