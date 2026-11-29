use molt_core::build::Target;

use super::{Screen, View};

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
fn opens_on_home_after_closing() {
    let mut view = on(Screen::Build(Target::NixOs), false);
    view.opened(None);
    assert_eq!(view.screen, Screen::Home);
}
