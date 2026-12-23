//! The calendar's card on the dashboard: what is coming up over the next few days.

use super::{
    agenda::{self, Listing},
    runtime::Clock,
    state::State,
    view::{PANEL, View, event_view},
    words,
};
use crate::{
    components::{
        card::{Size, Title},
        empty::PANEL_H,
    },
    features::{PanelCx, Surface},
    panel::{Block, EmptyView, on},
    theme::{MAUVE, SUBTEXT0},
    time,
};

pub fn cards(state: &State, p: &PanelCx<'_>) -> Vec<Block> {
    let calendar = &state.calendar;
    if !calendar.enabled || !calendar.dashboard || calendar.calendars.is_empty() {
        return Vec::new();
    }
    let now = time::now();
    let today = View::today();
    let mut left = calendar.dashboard_events as usize;
    let mut blocks = Vec::new();
    for day in today.iter_days().take(calendar.dashboard_days as usize) {
        if left == 0 {
            break;
        }
        let coming: Vec<_> = calendar
            .on(day)
            .filter(|event| event.ends() > now && !event.declined())
            .take(left)
            .collect();
        if coming.is_empty() {
            continue;
        }
        left -= coming.len();
        let label =
            words::near(day, today).map_or_else(|| day.format("%A").to_string(), str::to_owned);
        blocks.push(Block::caption(label, SUBTEXT0));
        for event in coming {
            let view = event_view(day, &event.key);
            let open = on(move |ui| ui.open_named(PANEL, Some(&view), false));
            blocks.push(agenda::row(
                event,
                calendar,
                &Listing::new(Some(day), now),
                open,
                None,
                p,
            ));
        }
    }
    if blocks.is_empty() {
        blocks.push(Block::Empty(
            EmptyView::new(
                p.glyph("calendar-free"),
                "Nothing coming up",
                "Your next events show here.",
            )
            .high(PANEL_H),
        ));
    }
    if calendar
        .events
        .iter()
        .any(|event| event.starts() <= now && now < event.ends())
    {
        p.redraw_in(std::time::Duration::from_secs(60));
    }
    let title = Title::with_detail("Upcoming", "")
        .glyph(p.glyph("tab-calendar"), MAUVE)
        .opens(on(|ui| ui.open(Clock::panel_handle())));
    vec![Block::Card(Some(title), Size::Medium, blocks)]
}
