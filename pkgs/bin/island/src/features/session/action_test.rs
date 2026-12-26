use super::Action;

#[test]
fn every_session_command_selects_its_own_action() {
    for action in Action::ALL {
        let form = action.form();
        assert_eq!(Action::parse(form.word), Some(action));
        assert!(!form.about.is_empty());
    }
}

#[test]
fn only_actions_that_end_the_session_close_apps() {
    for action in Action::ALL {
        assert_eq!(
            action.ends_session(),
            matches!(action, Action::Logout | Action::Reboot | Action::Shutdown)
        );
    }
}
