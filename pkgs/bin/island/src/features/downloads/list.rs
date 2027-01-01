//! The panel's rows in motion: a new one drifts in, one taken off slides out, and one that ends
//! grows shorter as its bar folds away.

use std::time::Instant;

use super::state::Download;
use crate::{
    components::{
        rows::{self, Kept, Kind, Place, Rows},
        stack,
    },
    spring::Spring,
    stage::SHAPE_SPRING,
    ui::INSET,
};

/// The panel's own width, less its inset.
pub const WIDTH: f32 = 520.0 - 2.0 * INSET;
/// A row that only says how it ended, and how much taller one with a bar is.
const SHORT: f32 = 56.0;
const BAR_ROOM: f32 = 16.0;

pub enum Held {}

impl Kind for Held {
    type Body = Download;
    type Key = u64;
    /// How much of its bar shows, 0 or 1.
    type Place = f32;
    type Extra = Spring;

    const WIDTH: f32 = WIDTH;

    /// About six.
    const MAX_VISIBLE_H: f32 = 440.0;

    fn key(download: &Download) -> u64 {
        download.id
    }

    fn enter(open: &f32, _: bool, _: Instant) -> Spring {
        Spring::new(*open, SHAPE_SPRING, 0.002)
    }

    fn kept(row: &mut rows::Row<Self>, place: &Place<Self>, kept: Kept) {
        if kept.animate {
            row.extra.retarget(place.extra, SHAPE_SPRING);
        } else {
            row.extra.reset(place.extra);
        }
    }

    fn assign(_: &mut rows::Row<Self>, _: f32) {}

    fn advance(open: &mut Spring, _: f32, dt: f32, now: Instant) {
        open.advance(dt, now);
    }

    fn settled(open: &Spring) -> bool {
        open.is_settled()
    }
}

/// How tall a row is drawn with this much of its bar showing.
pub fn height(open: f32) -> f32 {
    SHORT + BAR_ROOM * open
}

pub fn layout(rows: &mut Rows<Held>, downloads: &[Download], animate: bool) {
    let mut y = 0.0;
    let placed = downloads
        .iter()
        .map(|download| {
            let open = if download.is_under_way() { 1.0 } else { 0.0 };
            let height = height(open);
            let place = Place {
                body: download.clone(),
                y,
                height,
                room: height + stack::GAP,
                extra: open,
            };
            y += height + stack::GAP;
            place
        })
        .collect();
    rows.layout(placed, (y - stack::GAP).max(0.0), animate, Instant::now());
}

#[cfg(test)]
#[path = "list_test.rs"]
mod tests;
