use std::path::Path;

use super::{said, to_glyph};
use crate::bar_widget::{BarWidget, Emphasis, Frame, Part};

fn alert(free: &str, busy: bool) -> BarWidget {
    BarWidget::new(Frame::Control)
        .part(Part::glyph(Path::new("disk.svg"), 1))
        .part(Part::text(free.to_owned(), Emphasis::Label))
        .part(Part::Busy(busy))
}

#[test]
fn folding_keeps_the_glyph_and_the_moving_border() {
    let mut widget = alert("3.1 GB", true);
    to_glyph(&mut widget);
    assert_eq!(widget.parts.len(), 2);
    assert!(matches!(widget.parts[0], Part::Glyph(..)));
    assert!(matches!(widget.parts[1], Part::Busy(true)));
}

#[test]
fn folding_shows_what_it_rests_as_in_place_of_its_parts() {
    let mut widget = alert("3.1 GB", true).rests_as(Part::plain("ring"));
    to_glyph(&mut widget);
    assert_eq!(widget.parts.len(), 2);
    assert!(matches!(&widget.parts[0], Part::Plain(text) if &**text == "ring"));
    assert!(matches!(widget.parts[1], Part::Busy(true)));
}

#[test]
fn what_it_says_changes_with_its_words_not_otherwise() {
    assert_eq!(said(&alert("3.1 GB", false)), said(&alert("3.1 GB", false)));
    assert_ne!(said(&alert("3.1 GB", false)), said(&alert("1.2 GB", false)));
    assert_ne!(said(&alert("3.1 GB", false)), said(&alert("3.1 GB", true)));
}

#[test]
fn what_it_names_stands_for_what_it_says() {
    assert_eq!(
        said(&alert("3.1 GB", false).says(4)),
        said(&alert("1.2 GB", true).says(4))
    );
    assert_ne!(
        said(&alert("3.1 GB", false).says(4)),
        said(&alert("3.1 GB", false).says(5))
    );
}
