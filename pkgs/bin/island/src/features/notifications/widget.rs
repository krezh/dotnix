use super::{Cards, Notifications, State};
use crate::{
    bar::ICON_GAP,
    bar_widget::{BarWidget, Emphasis, Frame, Part},
    features::{Surface, WidgetCx},
    theme::{ACCENT, CRITICAL},
    tooltip::{AgendaRow, Tooltip},
    units::plural,
};

fn missed_tip(state: &State, heading: String) -> Tooltip {
    if state.private || state.locked || state.missed.is_empty() {
        return Tooltip::text(heading);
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
    let more = groups.len().saturating_sub(5);
    let mut rows: Vec<_> = groups
        .into_iter()
        .take(5)
        .map(|(app, (count, critical))| {
            AgendaRow::new(
                count.to_string(),
                app.to_owned(),
                if critical { CRITICAL } else { ACCENT },
            )
        })
        .collect();
    if more > 0 {
        rows.push(AgendaRow::new(
            "+",
            plural(more, "more app", "more apps"),
            crate::theme::OVERLAY2,
        ));
    }
    Tooltip::Details {
        heading: heading.into(),
        rows,
    }
}

impl Notifications {
    pub(super) fn widget_view(&self, state: &State, w: &WidgetCx<'_>) -> Option<BarWidget> {
        let missed = state.missed.len();
        let tip = match (missed, state.dnd) {
            (0, false) => "No missed notifications".to_owned(),
            (0, true) => "Do not disturb is on".to_owned(),
            (missed, dnd) => format!(
                "{}{}",
                plural(missed, "missed notification", "missed notifications"),
                if dnd { " · do not disturb" } else { "" }
            ),
        };
        let widget = w
            .base()
            .gap(ICON_GAP)
            .tooltip(missed_tip(state, tip))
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
        Some(if missed > 0 { widget.droplet() } else { widget })
    }
}

#[cfg(test)]
#[path = "widget_test.rs"]
mod tests;
