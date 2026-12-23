use super::sizes::{BADGE_RADIUS, CAPTION, CHOSEN_ALPHA, STATUS_DOT};
use crate::{
    components::route::{Progress as RouteProgress, ROUTE_H, Stop, StopState},
    gpu::{
        node::{self, BOLD, Node, SEMIBOLD, div, moving, text},
        panel::PulseKind,
        widget::tinted,
    },
    math::color,
    theme::{
        ACCENT, ACCENT_TINT_ALPHA, CARD_ALPHA, CARD_BORDER_ALPHA, CRITICAL, CRUST, GREEN,
        NOTIFICATION_ALPHA, OVERLAY0, OVERLAY2, SUBTEXT1, SURFACE1, TEXT, TRACK_ALPHA, YELLOW,
    },
    ui::{FIGURE_SIZE, PANEL_RADIUS, SMALL_SIZE, TITLE_SIZE},
};

/// The light a step's card takes from its corner, in its state's color.
const STEP_WASH_ALPHA: u8 = 0x5c;
/// A reached step's bar, full but calmer than one filling.
const DONE_BAR_ALPHA: u8 = 0x8c;
/// What is under way on a step's bar, behind what is done.
const RUNNING_BAR_ALPHA: u8 = 0x66;

/// How far a step has come, as a thin bar along its card's foot.
fn route_bar(progress: RouteProgress, state: StopState, tint: u32) -> Node {
    const BAR_H: f32 = 5.0;
    const NOTCH_GAP: f32 = 3.0;
    /// The share of the bar a step with no way to say how far lights.
    const UNKNOWN_SHARE: f32 = 0.3;
    let track = tinted(SURFACE1, TRACK_ALPHA);
    let part = |share: f32, fill: [f32; 4]| {
        div()
            .absolute()
            .left(0.0)
            .top(0.0)
            .h_full()
            .springy(share.clamp(0.0, 1.0))
            .bg(fill, BAR_H / 2.0)
    };
    let bar = div()
        .w_full()
        .h(BAR_H)
        .flex_none()
        .bg(track, BAR_H / 2.0)
        .clip();
    match (state, progress) {
        (StopState::Reached, _) => bar.child(part(1.0, tinted(GREEN, DONE_BAR_ALPHA))),
        (StopState::NotYet | StopState::Skipped, _) | (_, RouteProgress::Empty) => bar,
        (_, RouteProgress::Share { done, running }) => bar
            .child(part(done + running, tinted(tint, RUNNING_BAR_ALPHA)))
            .child(part(done, tinted(tint, 0xff))),
        (_, RouteProgress::Unknown) => bar.child(
            node::pulse(
                PulseKind::Slide(UNKNOWN_SHARE),
                tinted(tint, 0xff),
                BAR_H / 2.0,
            )
            .absolute()
            .inset(0.0),
        ),
        (_, RouteProgress::Notches { done, total }) => div()
            .w_full()
            .h(BAR_H)
            .flex_none()
            .flex()
            .gap(NOTCH_GAP)
            .children((0..total).map(|notch| {
                let fill = if notch < done {
                    tinted(tint, 0xff)
                } else if notch == done && state == StopState::Failed {
                    tinted(CRITICAL, 0xff)
                } else if notch == done {
                    tinted(tint, RUNNING_BAR_ALPHA)
                } else {
                    track
                };
                div().flex_1().h_full().bg(fill, BAR_H / 2.0)
            })),
    }
}

/// One step's card: its badge, name, warnings and time, what it is doing, and its bar.
fn route_card(number: usize, stop: Stop) -> Node {
    const BADGE: f32 = 22.0;
    const BADGE_SIZE: f32 = 11.0;
    const PAD_X: f32 = 14.0;
    const PAD_TOP: f32 = 11.0;
    const PAD_BOTTOM: f32 = 12.0;
    const LINE_GAP: f32 = 6.0;
    const NAME_GAP: f32 = 9.0;
    const WARN_H: f32 = 16.0;
    /// How far the step under way rises over the others.
    const LIFT: f32 = 2.0;
    const RUNNING_GROW: f32 = 1.5;
    let Stop {
        label,
        state,
        time,
        left,
        detail,
        progress,
        warnings,
        tip,
        on_click,
        selected,
    } = stop;
    let (tint, words, figure) = match state {
        StopState::Reached => (GREEN, GREEN, GREEN),
        StopState::Pending => (ACCENT, TEXT, TEXT),
        StopState::Failed => (CRITICAL, CRITICAL, CRITICAL),
        StopState::NotYet | StopState::Skipped => (OVERLAY0, OVERLAY2, OVERLAY0),
    };
    let quiet = matches!(state, StopState::NotYet | StopState::Skipped);
    let pending = state == StopState::Pending;
    let badge = div()
        .size(BADGE)
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .text_size(BADGE_SIZE)
        .weight(BOLD);
    let badge = match state {
        StopState::Reached | StopState::Failed => badge
            .bg(tinted(tint, 0xff), BADGE_RADIUS)
            .color(CRUST)
            .child(text(if state == StopState::Reached {
                "✓"
            } else {
                "✕"
            })),
        StopState::Pending => badge
            .bg(tinted(ACCENT, ACCENT_TINT_ALPHA), BADGE_RADIUS)
            .child(node::pulse(PulseKind::Glow, color(ACCENT), STATUS_DOT / 2.0).size(STATUS_DOT)),
        StopState::NotYet | StopState::Skipped => badge
            .outline(tinted(OVERLAY0, CARD_BORDER_ALPHA), BADGE_RADIUS)
            .color(OVERLAY0)
            .child(text(number.to_string())),
    };
    let warning = warnings.map(|(count, on_click)| {
        div()
            .flex_none()
            .h(WARN_H)
            .px(5.0)
            .flex()
            .items_center()
            .bg(tinted(YELLOW, CHOSEN_ALPHA), BADGE_RADIUS)
            .text_size(BADGE_SIZE)
            .weight(SEMIBOLD)
            .color(YELLOW)
            .child(text(format!("⚠ {count}")))
            .when_some(on_click, |chip, handler| {
                chip.hover(BADGE_RADIUS).on_click(handler)
            })
    });
    let line = if left.is_empty() {
        detail
    } else {
        format!("{left} · {detail}").into()
    };
    let fill = if quiet {
        tinted(SURFACE1, CARD_ALPHA)
    } else {
        tinted(SURFACE1, NOTIFICATION_ALPHA)
    };
    let detail_color = if pending { SUBTEXT1 } else { OVERLAY2 };
    let border = if selected {
        tinted(ACCENT, 0xff)
    } else if quiet {
        tinted(SURFACE1, NOTIFICATION_ALPHA)
    } else {
        tinted(SURFACE1, CARD_BORDER_ALPHA)
    };
    div()
        .flex_1()
        .grow(if pending { RUNNING_GROW } else { 1.0 })
        .min_w(0.0)
        .h(ROUTE_H)
        .col()
        .gap(LINE_GAP)
        .px(PAD_X)
        .pt(PAD_TOP)
        .pb(PAD_BOTTOM)
        .when(pending, |card| {
            card.mt(-LIFT).beams_round(true, PANEL_RADIUS)
        })
        .when(!quiet, |card| card.casts(PANEL_RADIUS))
        .bg(fill, PANEL_RADIUS)
        .when(!quiet, |card| {
            card.wash(tinted(tint, STEP_WASH_ALPHA), PANEL_RADIUS)
        })
        .outline(border, PANEL_RADIUS)
        .when_some(tip, Node::tip)
        .when_some(on_click, |card, handler| {
            card.hover(PANEL_RADIUS).on_click(handler)
        })
        .child(
            div()
                .flex()
                .items_center()
                .gap(NAME_GAP)
                .child(badge)
                .child(
                    div()
                        .flex_none()
                        .text_size(SMALL_SIZE)
                        .weight(SEMIBOLD)
                        .color(words)
                        .child(text(label)),
                )
                .children(warning)
                .child(
                    div()
                        .ml_auto()
                        .flex_none()
                        .line(BADGE)
                        .text_size(FIGURE_SIZE)
                        .weight(SEMIBOLD)
                        .color(figure)
                        .child(moving(time)),
                ),
        )
        .child(
            div()
                .min_w(0.0)
                .text_size(CAPTION)
                .color(detail_color)
                .truncate()
                .child(moving(line)),
        )
        .child(route_bar(progress, state, tint))
}

/// Steps as raised cards across, joined by chevrons that turn green past a reached step.
pub(super) fn route(stops: Vec<Stop>) -> Node {
    const CHEVRON_W: f32 = 18.0;
    let mut row = div().w_full().flex().items_center();
    let mut reached = false;
    for (index, stop) in stops.into_iter().enumerate() {
        if index > 0 {
            row = row.child(
                div()
                    .w(CHEVRON_W)
                    .flex_none()
                    .flex()
                    .justify_center()
                    .text_size(TITLE_SIZE)
                    .color(if reached { GREEN } else { OVERLAY0 })
                    .child(text("›")),
            );
        }
        reached = stop.state == StopState::Reached;
        row = row.child(route_card(index + 1, stop));
    }
    row
}
