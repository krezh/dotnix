use molt_core::build::Target;

use super::{Reviewed, Screen, View};
use crate::features::Local;

fn on(screen: Screen, minimized: bool) -> View {
    View {
        screen,
        minimized,
        ..View::default()
    }
}

#[test]
fn opens_on_what_is_underway() {
    let mut view = on(Screen::Search, false);
    view.opened(Some(Target::NixOs));
    assert_eq!(view.screen, Screen::Build(Target::NixOs));
}

#[test]
fn opens_where_it_was_minimized() {
    let mut view = on(Screen::Build(Target::HomeManager), true);
    view.opened(None);
    assert_eq!(view.screen, Screen::Build(Target::HomeManager));
    assert!(!view.minimized);
}

#[test]
fn a_saved_builds_notes_lie_past_it_and_history() {
    assert_eq!(Screen::History.depth(), 1);
    assert_eq!(Screen::Saved.depth(), 2);
    assert_eq!(Screen::Notes(Reviewed::Saved).depth(), 3);
    assert_eq!(Screen::Diff(Reviewed::Build(Target::NixOs), 0).depth(), 2);
    assert_eq!(Reviewed::Saved.screen(), Screen::Saved);
    assert_eq!(Screen::History.card(), Some("molt-home-card-History"));
}

#[test]
fn the_history_view_opens_on_history() {
    let mut view = on(Screen::Home, false);
    view.show("history");
    assert_eq!(view.screen, Screen::History);
    view.show("elsewhere");
    assert_eq!(view.screen, Screen::History);
}

#[test]
fn opens_on_home_after_closing() {
    let mut view = on(Screen::Build(Target::NixOs), false);
    view.opened(None);
    assert_eq!(view.screen, Screen::Home);
}
