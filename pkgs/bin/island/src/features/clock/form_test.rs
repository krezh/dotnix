use super::*;
use crate::features::clock::state::Setting;

fn form(login: Option<SignedIn>) -> Form {
    let own = Own {
        link: "https://example.com/a.ics".to_owned(),
        every: Some(3_600),
        login,
    };
    let source = Source {
        key: "added:1".to_owned(),
        name: "Work".to_owned(),
        color: Setting::free("blue"),
        host: String::new(),
        about: None,
        own: Some(own.clone()),
        shown: Setting::free(true),
        synced: None,
        error: None,
        events: 0,
        reminders: Setting::default(),
    };
    Form::of(&source, &own)
}

fn user() -> Option<SignedIn> {
    Some(SignedIn::Password("ada".to_owned()))
}

#[test]
fn starts_from_what_the_calendar_is() {
    let changes = form(user()).changes();
    assert_eq!(
        (changes.name.as_str(), changes.every),
        ("Work", Some(3_600))
    );
    assert!(matches!(changes.sign_in, SignIn::Password(name, None) if name == "ada"));
}

#[test]
fn a_secret_typed_is_sent_on_one_line() {
    let mut form = form(user());
    form.paste(Field::Secret, "pass\nword");
    assert!(matches!(
        form.changes().sign_in,
        SignIn::Password(_, Some(secret)) if secret.as_str() == "password"
    ));
}

#[test]
fn another_way_to_sign_in_starts_without_a_secret() {
    let mut form = form(user());
    assert!(form.keeps());
    form.paste(Field::Secret, "password");
    form.sign_in(How::Token);
    assert!(!form.keeps());
    assert!(form.secret.as_str().is_empty());
    assert!(matches!(form.changes().sign_in, SignIn::Token(None)));
    form.sign_in(How::None);
    assert_eq!(form.asks, How::Token);
    assert_eq!(form.fields(), [Field::EditName, Field::EditLink]);
}

#[test]
fn waits_for_a_link_and_for_the_last_check() {
    let mut form = form(None);
    let mut check = Check::default();
    assert!(form.ready(&check));
    let number = check.start();
    assert!(!form.ready(&check));
    check.stop();
    assert!(!check.answered(number));
    form.link.clear();
    assert!(!form.ready(&check));
}
