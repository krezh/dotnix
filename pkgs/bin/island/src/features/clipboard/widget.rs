use std::path::Path;

use super::{runtime::Clipboard, state::State};
use crate::{
    bar_widget::BarWidget,
    features::{Surface, WidgetCx},
    theme::{CRITICAL, SKY, TEXT, YELLOW},
    tooltip::{Row, Tooltip},
    units::plural,
};

fn tip(state: &State, glyph: Option<&Path>) -> Tooltip {
    if state.error.is_some() {
        return Tooltip::named("Clipboard")
            .glyph(glyph, CRITICAL)
            .pill("History unavailable", CRITICAL);
    }
    let row = Row::new(
        "Clipboard",
        SKY,
        plural(state.entries.len(), "item", "items"),
    );
    let pinned = state.entries.iter().filter(|entry| entry.pinned).count();
    let row = if pinned > 0 {
        row.figure(format!("{pinned} pinned"), YELLOW)
    } else {
        row
    };
    Tooltip::fact(row).glyph(glyph, SKY)
}

pub(super) fn widget(state: &State, w: &mut WidgetCx<'_>) -> Option<BarWidget> {
    let glyph = w.glyph("clipboard");
    Some(
        w.base()
            .tooltip(tip(state, glyph))
            .glyph(glyph, TEXT)
            .on_click(w.toggle(Clipboard::panel_handle())),
    )
}

#[cfg(test)]
#[path = "widget_test.rs"]
mod tests;
