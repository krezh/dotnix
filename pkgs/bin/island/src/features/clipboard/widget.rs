use super::runtime::Clipboard;
use crate::{
    bar_widget::BarWidget,
    features::{Surface, WidgetCx},
    theme::TEXT,
};

fn summary(state: &super::state::State) -> String {
    let mut tip = if state.error.is_some() {
        "Clipboard · History unavailable".to_owned()
    } else {
        format!(
            "Clipboard · {}",
            crate::units::plural(state.entries.len(), "item", "items")
        )
    };
    let pinned = state.entries.iter().filter(|entry| entry.pinned).count();
    if pinned > 0 && state.error.is_none() {
        tip.push_str(&format!(" · {pinned} pinned"));
    }
    tip
}

pub(super) fn widget(state: &super::state::State, w: &mut WidgetCx<'_>) -> Option<BarWidget> {
    Some(
        w.base()
            .tip(summary(state))
            .glyph(w.glyph("clipboard"), TEXT)
            .on_click(w.toggle(Clipboard::panel_handle())),
    )
}

#[cfg(test)]
#[path = "widget_test.rs"]
mod tests;
