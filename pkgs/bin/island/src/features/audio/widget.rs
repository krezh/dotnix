//! The bar's volume gauge: click for the panel, right-click to mute, scroll to change.

use super::{
    Audio, glyphs,
    request::Request,
    state::{AudioState, Target},
};
use crate::{
    bar_widget::{BarWidget, Gauge, notches},
    components::segments,
    features::{Surface, WidgetCx},
    theme::{BLUE, CRITICAL, MAUVE, OVERLAY2, TEXT},
    tooltip::{Row, Tooltip},
};
use std::path::Path;

/// One scroll notch or `up`/`down` step.
pub const STEP: f32 = 0.05;

fn tip<'a>(state: &AudioState, glyph: impl Fn(&str) -> Option<&'a Path>) -> Tooltip {
    let tip = Tooltip::named("Sound");
    if !state.connected {
        return tip
            .glyph(glyph("volume-muted"), CRITICAL)
            .pill("No sound server", CRITICAL);
    }
    let rows = [
        (Target::Output, "Output", BLUE),
        (Target::Input, "Input", MAUVE),
    ]
    .into_iter()
    .filter_map(|(target, label, color)| {
        let device = state.default_device(target)?;
        let row = Row::new(label, color, device.description.clone());
        Some(if device.muted {
            row.figure("Muted", OVERLAY2)
        } else {
            row.figure(
                format!("{}%", (device.volume * 100.0).round() as i32),
                color,
            )
        })
    });
    tip.glyph(glyph("tab-audio"), BLUE).rows(rows)
}

impl Audio {
    fn scroll(&self, delta: f32) {
        let steps = notches(&self.scrolled, delta);
        if steps != 0 {
            self.send(Request::Step(Target::Output, steps as f32 * STEP));
        }
    }
}

/// Shows whether there is a default output at all.
pub fn present(state: &AudioState) -> bool {
    !state.connected || state.default_device(Target::Output).is_some()
}

pub fn widget(state: &AudioState, w: &mut WidgetCx<'_>) -> Option<BarWidget> {
    let channel = state.channel(Target::Output);
    let gauge = if state.connected {
        state.default_device(Target::Output)?;
        Gauge {
            glyph: w.glyph(glyphs::speaker(channel.volume, channel.muted)),
            glyph_color: if channel.muted { OVERLAY2 } else { TEXT },
            busy: false,
            level: (!channel.muted).then_some(channel.volume),
            level_color: segments::color(channel.volume),
        }
    } else {
        Gauge {
            glyph: w.glyph(glyphs::speaker(0.0, true)),
            glyph_color: CRITICAL,
            busy: false,
            level: None,
            level_color: OVERLAY2,
        }
    };
    let widget = w
        .gauge(gauge)
        .on_click(w.toggle(Audio::panel_handle()))
        .on_right(w.call(|audio: &Audio| audio.send(Request::ToggleMute(Target::Output))))
        .on_scroll(w.on_scroll(Audio::scroll));
    Some(widget.tooltip(tip(state, |key| w.glyph(key))))
}

#[cfg(test)]
#[path = "widget_test.rs"]
mod tests;
