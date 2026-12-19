//! A widget kept over a fullscreen window as its droplet: what it says, so a change opens it again,
//! and the widget folded to its glyph to rest.

use std::{
    collections::hash_map::DefaultHasher,
    hash::{Hash, Hasher},
};

use crate::bar_widget::{BarWidget, Part};

pub const C1_SLIDE: f32 = 14.0;
pub const C1_FADE_END: f32 = 0.55;

/// What `widget` says: what it names, else its words, marks and colors.
pub fn said(widget: &BarWidget) -> u64 {
    if let Some(says) = widget.says {
        return says;
    }
    let mut hasher = DefaultHasher::new();
    widget.color.hash(&mut hasher);
    for part in &widget.parts {
        part_said(part, &mut hasher);
    }
    hasher.finish()
}

fn part_said(part: &Part, hasher: &mut DefaultHasher) {
    match part {
        Part::Glyph(path, color) => (path, color).hash(hasher),
        Part::Busy(busy) => busy.hash(hasher),
        Part::Text { text, .. } | Part::Count(text) | Part::Plain(text) => text.hash(hasher),
        Part::Marquee { text, .. } => text.hash(hasher),
        Part::Fixed(part) => part_said(part, hasher),
        Part::Cluster { color, parts } => {
            color.hash(hasher);
            for part in parts {
                part_said(part, hasher);
            }
        }
        Part::Badged { part, badge } => {
            part_said(part, hasher);
            badge.hash(hasher);
        }
        _ => {}
    }
}

/// Only what `widget` rests as, else its leading mark, and the moving border while it is busy.
pub fn to_glyph(widget: &mut BarWidget) {
    if !widget.rest.is_empty() {
        let busy = widget
            .parts
            .drain(..)
            .filter(|part| matches!(part, Part::Busy(_)));
        let parts: Vec<Part> = std::mem::take(&mut widget.rest)
            .into_iter()
            .chain(busy)
            .collect();
        widget.parts = parts;
        return;
    }
    let mut lead = false;
    widget.parts.retain(|part| match part {
        Part::Busy(_) => true,
        _ if lead => false,
        _ => {
            lead = true;
            true
        }
    });
}

#[cfg(test)]
#[path = "fold_test.rs"]
mod tests;
