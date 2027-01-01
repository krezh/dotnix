use std::path::Path;

use super::{Cards, Notifications, State};
use crate::{
    bar::ICON_GAP,
    bar_widget::{BarWidget, Emphasis, Frame, Part},
    features::{Surface, WidgetCx},
    theme::{CRITICAL, OVERLAY2, YELLOW, app_color},
    tooltip::{Row, Tooltip},
    units::plural,
};

/// The most apps named; the rest are counted.
const APPS: usize = 5;

/// How many each app left, critical ones first, unless who sent them is hidden.
fn apps(state: &State) -> Vec<Row> {
    if state.private || state.locked {
        return Vec::new();
    }
    let mut apps = std::collections::BTreeMap::new();
    for notification in state.missed.iter() {
        let app = if notification.app.is_empty() {
            "Unknown"
        } else {
            notification.app.as_str()
        };
        let (count, critical) = apps.entry(app).or_insert((0usize, false));
        *count += 1;
        *critical |= notification.critical;
    }
    let mut groups: Vec<_> = apps.into_iter().collect();
    groups.sort_by_key(|(_, (count, critical))| std::cmp::Reverse((*critical, *count)));
    let more = groups.len().saturating_sub(APPS);
    let named = groups
        .into_iter()
        .take(APPS)
        .map(|(app, (count, critical))| {
            let row = Row::new(app.to_owned(), app_color(app), format!("{count} missed"));
            if critical {
                row.pill("Critical", CRITICAL)
            } else {
                row
            }
        });
    let others =
        (more > 0).then(|| Row::new("Others", OVERLAY2, plural(more, "more app", "more apps")));
    named.chain(others).collect()
}

fn tip(state: &State, glyph: Option<&Path>) -> Tooltip {
    let missed = state.missed.len();
    let (pill, color) = match (missed, state.dnd) {
        (_, true) => ("Do not disturb".to_owned(), OVERLAY2),
        (0, false) => ("None missed".to_owned(), OVERLAY2),
        (missed, false) => (format!("{missed} missed"), YELLOW),
    };
    Tooltip::named("Notifications")
        .glyph(glyph, color)
        .pill(pill, color)
        .rows(apps(state))
}

impl Notifications {
    pub(super) fn widget_view(&self, state: &State, w: &WidgetCx<'_>) -> Option<BarWidget> {
        let widget = w
            .base()
            .gap(ICON_GAP)
            .tooltip(tip(state, w.glyph("tab-notifications")))
            .on_click(w.toggle(Self::panel_handle()));
        let widget = match w.local::<Cards>().map(|cards| &cards.lines) {
            Some(lines) => {
                let many = lines.many();
                let count = (many > 0.0).then(|| {
                    Part::Widget(
                        BarWidget::new(Frame::Row)
                            .color(lines.color())
                            .opacity(many)
                            .share(many)
                            .part(Part::text(lines.count.to_string(), Emphasis::Label)),
                    )
                });
                widget
                    .part(Part::Drawing(lines.drawing()))
                    .parts(count)
                    .rim(CRITICAL, lines.rim())
            }
            None => widget,
        };
        Some(if state.missed.is_empty() {
            widget
        } else {
            widget.droplet()
        })
    }
}

#[cfg(test)]
#[path = "widget_test.rs"]
mod tests;
