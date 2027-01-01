use super::{buttons::button_node, marks::mark, sizes::CAPTION, surface::control};
use crate::{
    components::{
        badge::Mark,
        card::Title,
        item::{HEADLINE_H, LEAD_GAP},
    },
    gpu::{
        node::{Node, SEMIBOLD, div, glyph, moving, text},
        widget::tinted,
    },
    panel::{Button, Handler, HeaderLead, SharedString},
    theme::{ACCENT_TINT_ALPHA, OVERLAY1, OVERLAY2, SUBTEXT1, SURFACE1, TEXT},
    ui::{CONTROL_RADIUS, HEADER_H, HEADING_SIZE, SMALL_SIZE, TITLE_SIZE},
};

/// The light under the step under way.
const OPEN_SIZE: f32 = 24.0;
const TITLE_GLYPH: f32 = 16.0;
/// From a title to the few words after it, and how much lower they are set.
const DETAIL_GAP: f32 = 8.0;
const DETAIL_DROP: f32 = 3.0;

pub(super) fn card_title(title: Title) -> Node {
    let open = title.open.map(|handler| {
        control(None, CONTROL_RADIUS)
            .flex_none()
            .size(OPEN_SIZE)
            .text_size(TITLE_SIZE)
            .color(SUBTEXT1)
            .lit(TEXT)
            .child(text("›"))
            .on_click(handler)
    });
    let centred = title.glyph.is_some() || open.is_some();
    div()
        .flex()
        .when(centred, Node::items_center)
        .when(!centred, |line| line.items_baseline().justify_between())
        .gap(if centred { 8.0 } else { 12.0 })
        .children(
            title
                .glyph
                .map(|(path, tint)| glyph(path, TITLE_GLYPH, tint)),
        )
        .child(
            div()
                .when(centred, |words| words.flex_1().min_w(0.0).truncate())
                .text_size(TITLE_SIZE)
                .weight(SEMIBOLD)
                .child(moving(title.text)),
        )
        .when(!title.detail.is_empty(), |line| {
            line.child(
                div()
                    .min_w(0.0)
                    .truncate()
                    .text_size(CAPTION)
                    .color(OVERLAY2)
                    .child(moving(title.detail)),
            )
        })
        .children(open)
}

/// What a row of views starts with: the way back, then what it is about.
pub(super) fn led(back: Option<Handler>, lead: Option<HeaderLead>) -> Option<Node> {
    let back = back.map(|handler| {
        control(None, CONTROL_RADIUS)
            .size(HEADER_H)
            .flex_none()
            .text_size(HEADING_SIZE)
            .color(SUBTEXT1)
            .lit(TEXT)
            .tip_name("Back")
            .child(text("‹"))
            .on_click(handler)
    });
    match (back, lead.map(header_lead)) {
        (Some(back), Some(lead)) => Some(
            div()
                .min_w(0.0)
                .flex()
                .items_center()
                .gap(8.0)
                .child(back)
                .child(lead),
        ),
        (back, lead) => back.or(lead),
    }
}

fn header_lead(lead: HeaderLead) -> Node {
    let glyph_tint = match &lead.mark {
        Some(Mark::Glyph(_, tint)) => Some(*tint),
        Some(Mark::Pulsing(inner) | Mark::Marked(inner, ..)) => match inner.as_ref() {
            Mark::Glyph(_, tint) => Some(*tint),
            _ => None,
        },
        _ => None,
    };
    let holder = lead.mark.map(|shown| {
        let holder = div()
            .size(lead.size)
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .when_some(glyph_tint, |holder, tint| {
                holder.bg(tinted(tint, ACCENT_TINT_ALPHA), CONTROL_RADIUS)
            })
            .child(mark(
                &shown,
                lead.size,
                if glyph_tint.is_some() { 0.55 } else { 1.0 },
                "header",
            ));
        let holder = match lead.on_click {
            Some(handler) => holder.on_click(handler),
            None => holder,
        };
        match lead.on_point {
            Some(handler) => holder.on_point(handler),
            None => holder,
        }
    });
    let over = !lead.overline.is_empty() || !lead.after.is_empty();
    // Larger, the title and what is over it keep to lines no taller together than the mark.
    let large = lead.title_size.is_some();
    let gap = if large { LEAD_GAP } else { 10.0 };
    div()
        .min_w(0.0)
        .flex()
        .items_center()
        .gap(gap)
        .children(holder)
        .child(
            div()
                .min_w(0.0)
                // Short of room, the words after the title give way first.
                .when(!lead.detail.is_empty(), Node::flex_none)
                .col()
                .children(over.then(|| {
                    div()
                        .flex()
                        .text_size(SMALL_SIZE)
                        .when(large, |line| line.line(HEADLINE_H))
                        .color(OVERLAY2)
                        .child(div().min_w(0.0).truncate().child(text(lead.overline)))
                        .children(lead.after.into_iter().map(|(words, tint)| {
                            div().flex_none().color(tint).child(moving(words).nowrap())
                        }))
                }))
                .child(
                    div()
                        .truncate()
                        .weight(SEMIBOLD)
                        .when_some(lead.title_size, |title, size| {
                            title.text_size(size).leading(1.3)
                        })
                        .when_some(lead.title_color, Node::color)
                        .child(moving(lead.title)),
                ),
        )
        .when(!lead.detail.is_empty(), |row| {
            row.child(
                div()
                    .min_w(0.0)
                    .ml(DETAIL_GAP - gap)
                    // Smaller, it stands on the title's baseline.
                    .pt(DETAIL_DROP)
                    .truncate()
                    .text_size(SMALL_SIZE)
                    .color(OVERLAY2)
                    .child(moving(lead.detail)),
            )
        })
}

fn close_button() -> Node {
    control(None, CONTROL_RADIUS)
        .size(HEADER_H)
        .color(SUBTEXT1)
        .lit(TEXT)
        .child(text("✕"))
        .on_click(crate::panel::on(|ui| ui.collapse()))
}

pub(super) fn path_header(path: Vec<SharedString>) -> Node {
    let last = path.len().saturating_sub(1);
    let mut steps = Vec::new();
    for (index, step) in path.into_iter().enumerate() {
        let here = index == last;
        steps.push(
            div()
                .flex_none()
                .nowrap()
                .when(!here, |step| step.color(OVERLAY1))
                .child(moving(step)),
        );
        if !here {
            steps.push(div().flex_none().color(SURFACE1).child(text("›")));
        }
    }
    let leading = div()
        .min_w(0.0)
        .flex()
        .items_center()
        .gap(8.0)
        .text_size(HEADING_SIZE)
        .weight(SEMIBOLD)
        .children(steps);
    header_row(leading, false, None, Vec::new())
}

fn header_row(leading: Node, centred: bool, lead: Option<Node>, buttons: Vec<Button>) -> Node {
    header_row_with(leading, centred, lead, None, buttons, None)
}

pub(super) fn header_row_with(
    leading: Node,
    centred: bool,
    lead: Option<Node>,
    pick: Option<Node>,
    buttons: Vec<Button>,
    icons: Option<Node>,
) -> Node {
    let end = div()
        .flex()
        .when(centred, |end| end.flex_1().no_shrink().justify_end())
        .when(!centred, Node::flex_none)
        .items_center()
        .gap(6.0)
        .children(pick)
        .children(buttons.into_iter().map(button_node))
        .children(icons)
        .child(close_button());
    div()
        .min_h(HEADER_H)
        .flex_none()
        .flex()
        .items_center()
        .justify_between()
        .gap(16.0)
        .when(centred, |row| {
            row.child(
                div()
                    .flex_1()
                    .min_w(0.0)
                    .flex()
                    .items_center()
                    .children(lead),
            )
        })
        .child(leading)
        .child(end)
}
