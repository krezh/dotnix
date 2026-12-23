use super::{Cards, Notifications, State};
use crate::{
    bar::ICON_GAP,
    bar_widget::{BarWidget, Emphasis, Frame, Part},
    features::{Surface, WidgetCx},
    theme::CRITICAL,
    units::plural,
};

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
            .tip(tip)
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
