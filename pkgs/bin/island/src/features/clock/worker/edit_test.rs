use super::{Fault, Held, Login, SignIn, sign_in_with};

#[test]
fn an_edit_can_keep_a_password_but_cannot_reuse_it_as_a_token() {
    let kept = Login::Password {
        username: "user".into(),
        password: Held::new("example"),
    };
    assert_eq!(
        sign_in_with(SignIn::Password("user".into(), None), Some(&kept)),
        Ok(Some(kept.clone()))
    );
    assert!(matches!(
        sign_in_with(SignIn::Token(None), Some(&kept)),
        Err((Fault::Secret, _))
    ));
    assert!(matches!(
        sign_in_with(SignIn::Password(String::new(), None), Some(&kept)),
        Err((Fault::Username, _))
    ));
}
