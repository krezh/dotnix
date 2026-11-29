use super::verdict;
use crate::features::session::Action;

fn inhibitor(
    what: &str,
    who: &str,
    why: &str,
    mode: &str,
) -> (String, String, String, String, u32, u32) {
    (what.into(), who.into(), why.into(), mode.into(), 1000, 42)
}

#[test]
fn allowed_and_asked_for_go_ahead() {
    assert_eq!(verdict(Action::Reboot, "yes", &[]), Ok(()));
    assert_eq!(verdict(Action::Shutdown, "challenge", &[]), Ok(()));
}

#[test]
fn a_refusal_says_why() {
    assert_eq!(
        verdict(Action::Shutdown, "no", &[]),
        Err("Shut down is not allowed for you on this machine".to_owned())
    );
    assert_eq!(
        verdict(Action::Hibernate, "na", &[]),
        Err("Hibernate is not available on this machine".to_owned())
    );
}

#[test]
fn an_inhibitor_is_named_when_it_blocks_this_action() {
    let inhibitors = [
        inhibitor("shutdown:sleep", "Steam", "Updating games", "block"),
        inhibitor("sleep", "Firefox", "Playing video", "block"),
        inhibitor("shutdown", "NetworkManager", "", "delay"),
    ];
    assert_eq!(
        verdict(Action::Reboot, "inhibitor-blocked", &inhibitors),
        Err("Reboot is blocked by Steam (Updating games)".to_owned())
    );
    assert_eq!(
        verdict(Action::Suspend, "inhibited", &inhibitors),
        Err("Suspend is blocked by Steam (Updating games), Firefox (Playing video)".to_owned())
    );
    assert_eq!(
        verdict(Action::Shutdown, "challenge-inhibitor-blocked", &[]),
        Err("Shut down is blocked by another program".to_owned())
    );
}
