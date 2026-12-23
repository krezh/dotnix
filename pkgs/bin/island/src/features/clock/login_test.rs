use std::{env, process};

use super::*;

#[test]
fn encodes_a_name_and_password() {
    assert_eq!(
        basic("Aladdin", "open sesame"),
        "Basic QWxhZGRpbjpvcGVuIHNlc2FtZQ=="
    );
}

#[test]
fn reads_the_token_without_its_line_end() {
    let path = env::temp_dir().join(format!("island-login-{}", process::id()));
    fs::write(&path, "abc\n").unwrap();
    let login = Login::Bearer {
        token_file: path.clone(),
    };
    assert_eq!(login.header().unwrap(), "Bearer abc");
    fs::write(&path, "\n").unwrap();
    assert!(login.header().is_err());
    fs::remove_file(&path).unwrap();
    assert!(login.header().unwrap_err().starts_with("cannot read "));
}

#[test]
fn one_typed_in_the_panel_is_kept_and_read_back() {
    let password = Login::kept(Some("ada".to_owned()), Some("secret".to_owned())).unwrap();
    assert_eq!(password.header().unwrap(), basic("ada", "secret"));
    assert_eq!(password.to_keep(), (Some("ada"), Some("secret")));
    let token = Login::kept(None, Some("secret".to_owned())).unwrap();
    assert_eq!(token.header().unwrap(), "Bearer secret");
    assert_eq!(token.to_keep(), (None, Some("secret")));
    assert_eq!(Login::kept(Some("ada".to_owned()), None), None);
    assert!(!format!("{password:?} {token:?}").contains("secret"));
}
