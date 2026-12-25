//! Notifications as the panel shows them: each a raised frame holding an item, its text and its
//! actions, laid out as pop-ups, the missed list, or earlier ones by day.

use std::{
    path::PathBuf,
    time::{Duration, Instant, SystemTime},
};

use chrono::Local;

use super::{
    Cards, Event, Notifications,
    earlier_list::{EarlierList, Entry as EarlierEntry},
    missed_list::{Body, MissedList},
    notification::{DEFAULT_ACTION, Notification, Reason, Signal},
    toasts::Card as Toast,
};
use crate::{
    components::measure::Measure,
    components::{
        card::{self, Glow, Layer, Look as FrameLook},
        empty::PANEL_W,
        item::{self, Item, Lead, Tint, Trail, TrailButton},
        pieces,
        stack::{self, Card as StackCard, Empty, Peeks, Scroll, Stack},
        text,
    },
    features::PanelCx,
    markdown,
    panel::SharedString,
    panel::{
        self, Block, ButtonRow, Countdown, EmptyView, FrameView, Handler, IconButton, Mark, Text,
        TextStyle, Tone,
    },
    theme::{CRITICAL, PEACH, SAPPHIRE, SUBTEXT0, SUBTEXT1, app_color},
    ui::CONTROL_H,
    units,
};

/// A pop-up's width.
pub const MIN_W: f32 = pieces::WIDEST;
/// The panel's lists, filling a panel 760 wide.
pub const LIST_W: f32 = PANEL_W;
/// The most lines of what a card says, in the panel's lists and pop-ups alike.
pub const LIST_LINES: usize = 5;
const ICON: f32 = 36.0;
pub const BODY_LINES: usize = LIST_LINES;

#[derive(Clone, Copy)]
pub enum Kind {
    Toast(u64),
    Missed(u32),
    /// Session and id.
    Earlier(i64, u32),
}

impl Kind {
    fn element_id(self, part: &str) -> SharedString {
        match self {
            Kind::Toast(id) => format!("toast-{id}-{part}").into(),
            Kind::Missed(id) => format!("missed-{id}-{part}").into(),
            Kind::Earlier(session, id) => format!("earlier-{session}-{id}-{part}").into(),
        }
    }
}

pub struct Look {
    /// What another feature lends to lead it, in place of the app's icon.
    pub lead: Option<Mark>,
    /// At the lead's corner, the mark of where it came from.
    pub corner: Option<PathBuf>,
    pub hidden: bool,
    pub activate: Handler,
    pub dismiss: Handler,
    pub invoke: Vec<(String, Handler)>,
    pub countdown: Option<Countdown>,
}

/// The mark the feature `notification` names lends, if any.
pub(super) fn lead(notification: &Notification, p: &PanelCx<'_>) -> Option<Mark> {
    let lent = notification.lead.as_ref()?;
    p.lead(&lent.feature, lent.mood.as_deref())
}

/// The glyph a feature marks what it posts with, by its name.
pub(super) fn source_glyph(feature: &str, p: &PanelCx<'_>) -> Option<PathBuf> {
    p.glyph(&format!("notice-{feature}"))
}

/// The mark of the source it came through, for one that names it.
pub(super) fn corner(notification: &Notification, p: &PanelCx<'_>) -> Option<PathBuf> {
    let posted = notification.posted.as_ref().filter(|posted| posted.via)?;
    source_glyph(&posted.origin.feature, p)
}

/// An action that opens a panel opens it too, after doing what `handler` does.
pub(super) fn invoke(
    notification: &Notification,
    handler: impl Fn(String) -> Handler,
) -> Vec<(String, Handler)> {
    notification
        .buttons()
        .map(|action| {
            let then = handler(action.key.clone());
            let handler = match action.opens.clone() {
                Some((name, view)) => panel::on(move |ui| {
                    ui.run(&then);
                    ui.open_named(&name, Some(&view), false);
                }),
                None => then,
            };
            (action.key.clone(), handler)
        })
        .collect()
}

impl Notifications {
    /// One that timed out settles once no island shows it; any other goes from every island.
    pub(super) fn dismiss_card(&self, cards: &mut Cards, card: u64, reason: Reason) {
        let Some(notification) = cards.toasts.dismiss(card, Instant::now()) else {
            return;
        };
        if reason == Reason::Expired {
            self.feed.send(Event::Expired(notification));
        } else {
            self.feed.send(Event::Withdrawn(notification.id));
            self.signal(Signal::Closed(notification.id, reason));
        }
    }

    pub(super) fn activate_card(&self, cards: &mut Cards, card: u64) {
        let target = cards
            .toasts
            .cards()
            .iter()
            .find(|shown| shown.id == card && shown.notification.default_action())
            .map(|shown| (shown.notification.id, shown.notification.resident));
        if let Some((notification, resident)) = target {
            self.signal(Signal::Action(notification, DEFAULT_ACTION.to_owned()));
            if resident {
                return;
            }
        }
        self.dismiss_card(cards, card, Reason::Dismissed);
    }

    pub(super) fn invoke_card(&self, cards: &mut Cards, card: u64, key: &str) {
        let Some(shown) = cards.toasts.cards().iter().find(|shown| shown.id == card) else {
            return;
        };
        self.signal(Signal::Action(shown.notification.id, key.to_owned()));
        if !shown.notification.resident {
            self.dismiss_card(cards, card, Reason::Dismissed);
        }
    }
}

/// With the markup read and its lines joined, as the card shows it, up to `most`.
pub fn body_lines(body: &str, card_width: f32, most: usize, measure: &Measure<'_>) -> usize {
    let width = card_width - 2.0 * card::RAISED_PAD - ICON - item::LEAD_GAP;
    measure
        .wrapped_lines(&markdown::parse(body).text, text::BODY_SIZE, width)
        .min(most)
}

pub fn height(body_lines: usize, buttons: bool) -> f32 {
    let body = if body_lines == 0 {
        0.0
    } else {
        item::MESSAGE_GAP + text::BODY_LINE * body_lines as f32
    };
    let buttons = if buttons {
        card::RAISED_GAP + CONTROL_H
    } else {
        0.0
    };
    let text = item::OVERLINE_H + item::MESSAGE_GAP + item::HEADLINE_H + body;
    text.max(ICON) + buttons + 2.0 * card::RAISED_PAD
}

/// `lines` as measured for its text, which the panel's lists show up to [`LIST_LINES`] of.
pub fn missed_height(notification: &Notification, lines: usize) -> f32 {
    height(
        if notification.body.is_empty() {
            0
        } else {
            lines.clamp(1, LIST_LINES)
        },
        notification.buttons().next().is_some(),
    )
}

fn received_label(received: SystemTime) -> String {
    let minutes = received
        .elapsed()
        .map_or(0, |elapsed| elapsed.as_secs() / 60);
    match minutes {
        0 => "now".to_owned(),
        1..60 => format!("{minutes}m"),
        60..1440 => format!("{}h", minutes / 60),
        _ => chrono::DateTime::<Local>::from(received)
            .format("%b %-d")
            .to_string(),
    }
}

pub(super) fn next_label_change(received: SystemTime) -> Option<Duration> {
    let elapsed = received.elapsed().unwrap_or_default();
    (elapsed.as_secs() < 86_400).then(|| units::next_change(units::Label::Ago, elapsed))
}

/// The markup as styled text.
fn body(body: &str, lines: usize) -> Text {
    let parsed = markdown::parse(body);
    let links = parsed.link_ranges().into_iter().zip(parsed.links).collect();
    let spans = parsed
        .spans
        .into_iter()
        .map(|(range, style)| {
            let style = TextStyle {
                bold: style.bold,
                italic: style.italic,
                underline: style.underline,
                strike: style.strike,
                code: style.code,
                covered: style.spoiler,
                link: style.link.is_some(),
                color: None,
            };
            (range, style)
        })
        .collect();
    Text {
        spans,
        links,
        lines: Some(lines),
        color: Some(SUBTEXT0),
        ..Text::new(Tone::Body, parsed.text)
    }
}

/// What a private notification shows in place of what it says.
fn redacted(notification: &Notification) -> Notification {
    Notification {
        summary: "New notification".to_owned(),
        body: if notification.body.is_empty() {
            String::new()
        } else {
            "Contents hidden".to_owned()
        },
        actions: notification
            .actions
            .iter()
            .filter(|action| action.key == DEFAULT_ACTION)
            .cloned()
            .collect(),
        image: None,
        ..notification.clone()
    }
}

/// How a card stands in its list.
struct Standing {
    height: f32,
    /// Shows only its top, this tall.
    shown_height: Option<f32>,
    /// How far it is behind the front of its group.
    behind: f32,
}

impl Standing {
    fn front(height: f32) -> Self {
        Self {
            height,
            shown_height: None,
            behind: 0.0,
        }
    }
}

fn message(kind: Kind, notification: &Notification, look: Look, standing: Standing) -> Block {
    let hidden;
    let notification = if look.hidden {
        hidden = redacted(notification);
        &hidden
    } else {
        notification
    };
    let frame_id = kind.element_id("body");
    let from = match &notification.posted {
        Some(posted) if posted.via => format!("{} via {}", notification.app, posted.origin.source),
        _ => notification.app.clone(),
    };
    let tinted = if notification.critical {
        vec![Tint::Overline(" · critical".into(), CRITICAL)]
    } else {
        notification
            .posted
            .as_ref()
            .and_then(|posted| posted.detail.as_ref())
            .map(|detail| Tint::Overline(format!(" · {detail}").into(), PEACH))
            .into_iter()
            .collect()
    };
    let (overline, trail) = match kind {
        Kind::Toast(_) => (
            from,
            Trail::Faint(received_label(notification.received).into()),
        ),
        Kind::Missed(_) => (
            format!("{from} · {}", received_label(notification.received)),
            Trail::Close {
                group: frame_id.clone(),
                on_click: look.dismiss.clone(),
            },
        ),
        Kind::Earlier(..) => (
            format!(
                "{from} · {}",
                chrono::DateTime::<Local>::from(notification.received).format("%H:%M")
            ),
            Trail::Close {
                group: frame_id.clone(),
                on_click: look.dismiss.clone(),
            },
        ),
    };
    let tint = if notification.critical {
        CRITICAL
    } else {
        app_color(&notification.app)
    };
    let mark = match (look.lead, &notification.image, &notification.icon) {
        (Some(lent), _, _) => lent,
        (None, Some(image), _) => Mark::Picture(image.clone(), true),
        (None, None, Some(app)) => Mark::Picture(app.clone(), false),
        (None, None, None) => Mark::Letter(notification.app.clone().into(), tint),
    };
    let glow = if notification.critical {
        CRITICAL
    } else {
        mark.color().unwrap_or(tint)
    };
    let mark = match look.corner {
        Some(glyph) => Mark::Marked(Box::new(mark), glyph, SAPPHIRE, 0.5),
        None => mark,
    };
    let item = Item {
        id: kind.element_id("item"),
        lead: Some(Lead {
            mark: Some(mark),
            size: Some(ICON),
            ..Default::default()
        }),
        overline: Some(overline.into()),
        overline_color: Some(SUBTEXT0),
        title: markdown::parse(&notification.summary).text.into(),
        title_color: notification.critical.then_some(CRITICAL),
        tinted,
        trail: vec![trail],
        ..Default::default()
    };
    let lines = match kind {
        Kind::Toast(_) => BODY_LINES,
        Kind::Missed(_) | Kind::Earlier(..) => LIST_LINES,
    };
    let under = if notification.body.is_empty() {
        Vec::new()
    } else {
        vec![Block::Text(body(&notification.body, lines))]
    };
    let buttons: Vec<IconButton> = notification
        .buttons()
        .map(|action| IconButton {
            glyph: action.icon.clone(),
            color: None,
            label: action.label.clone().into(),
            active: false,
            badge: None,
            enabled: true,
            busy: false,
            on_click: look
                .invoke
                .iter()
                .find(|(key, _)| *key == action.key)
                .map_or_else(|| panel::on(|_| {}), |(_, handler)| handler.clone()),
        })
        .collect();
    let foot = if buttons.is_empty() {
        0.0
    } else {
        card::RAISED_GAP + CONTROL_H
    };
    let mut blocks = vec![Block::Item(item, under)];
    if !buttons.is_empty() {
        blocks.push(Block::Buttons(ButtonRow {
            lead: None,
            fill: false,
            labels: false,
            buttons,
            compact: true,
            indent: ICON + item::LEAD_GAP,
            menu: None,
            end: false,
        }));
    }
    let frame = FrameView {
        id: frame_id,
        look: FrameLook::Layered(Layer {
            urgent: notification.critical,
            on_glass: matches!(kind, Kind::Toast(_)),
            behind: standing.behind,
            drawn_in: stack::drawn_in(standing.behind),
            faded: standing.behind * standing.behind,
            glow: Some(Glow {
                color: glow,
                x: card::RAISED_PAD + ICON / 2.0,
                y: (standing.height - foot) / 2.0,
            }),
        }),
        on_click: Some(look.activate),
        on_hover: None,
        on_dismiss: Some(look.dismiss),
        countdown: look.countdown,
        selected: false,
        // Placed and moved by what holds it.
        motion: card::Motion::Still,
        shown_height: standing.shown_height,
        min_height: None,
    };
    Block::Frame(frame, blocks)
}

/// What a group's heading does, and the glyphs on its buttons.
pub struct HeadLook {
    pub toggle: Handler,
    pub clear: Handler,
    pub more: Option<PathBuf>,
    pub close: Option<PathBuf>,
}

/// A missed row's handlers, as its kind needs.
pub enum RowLook {
    Card(Look),
    Head(HeadLook),
}

/// The app's name, where it came through, and how many it has, with a button spreading them out
/// or folding them back and a ✕ clearing them.
fn head(app: &str, count: usize, via: Option<&str>, open: bool, look: HeadLook) -> Block {
    let toggle = if open {
        "Fold".to_owned()
    } else {
        format!("Show {count}")
    };
    Block::Item(
        Item {
            id: format!("missed-head-{app}").into(),
            title: app.to_owned().into(),
            tinted: via
                .map(|source| Tint::Title(format!("via {source}").into(), SAPPHIRE))
                .into_iter()
                .chain([Tint::Title(format!("· {count}").into(), SUBTEXT1)])
                .collect(),
            trail: vec![
                Trail::Button(TrailButton {
                    label: Some(toggle.into()),
                    glyph: look.more,
                    turned: open,
                    tint: None,
                    on_click: look.toggle,
                }),
                Trail::Button(TrailButton {
                    label: None,
                    glyph: look.close,
                    turned: false,
                    tint: None,
                    on_click: look.clear,
                }),
            ],
            ..Default::default()
        },
        Vec::new(),
    )
}

/// `looks` is in the order of `rows.rows()`. States its own size from the cards' known heights
/// rather than being measured, and scrolls past the most it shows. Cards folded behind another
/// are drawn first, the furthest back first, so the front one covers them, and one leaving slides
/// off over what takes its place.
pub fn missed(rows: &MissedList, looks: Vec<RowLook>, empty: EmptyView) -> Block {
    let empty = rows.is_empty().then(|| {
        let outgoing = rows
            .rows()
            .iter()
            .map(|row| row.exit.room())
            .fold(0.0, f32::max);
        Empty {
            view: empty,
            opacity: 1.0 - outgoing,
        }
    });
    let mut looks: Vec<Option<RowLook>> = looks.into_iter().map(Some).collect();
    let drawn = rows.drawn();
    let mut order: Vec<usize> = (0..rows.rows().len()).collect();
    order.sort_by_key(|&index| {
        let row = &rows.rows()[index];
        (std::cmp::Reverse(row.depth), row.leaving)
    });
    let mut cards = Vec::new();
    for index in order {
        let row = &rows.rows()[index];
        let alpha = row.alpha.value().clamp(0.0, 1.0);
        let Some(look) = looks.get_mut(index).and_then(Option::take) else {
            continue;
        };
        let behind = row.behind();
        let (y, lent) = drawn[index];
        let height = row.drawn_height() + lent;
        let shown_height = row
            .clip
            .or_else(|| (height != row.height()).then_some(height));
        let peeks = row
            .notification()
            .filter(|_| row.depth == 0)
            .map(|notification| Peeks {
                id: format!("missed-{}", notification.id).into(),
                out: row.edges.map(|edge| edge.value().clamp(0.0, 1.0)),
            });
        let block = match (&row.body, look) {
            (Body::Card(notification), RowLook::Card(look)) => message(
                Kind::Missed(notification.id),
                notification,
                look,
                Standing {
                    height: row.height(),
                    shown_height,
                    behind,
                },
            ),
            (
                Body::Head {
                    app,
                    count,
                    via,
                    open,
                },
                RowLook::Head(look),
            ) => head(app, *count, via.as_deref(), *open, look),
            _ => continue,
        };
        cards.push(StackCard {
            y,
            height,
            behind,
            offset: row.exit.offset(),
            opacity: alpha * row.exit.opacity(),
            peeks,
            leaving: row.leaving,
            block,
        });
    }
    stack::stack(Stack {
        width: LIST_W,
        cards,
        height: rows.extent(),
        scroll: Some(Scroll {
            visible: rows.visible_height(),
            still: rows.full_height(),
        }),
        empty,
    })
}

fn day_label(day: chrono::NaiveDate) -> String {
    let today = Local::now().date_naive();
    match (today - day).num_days() {
        0 => "Today".to_owned(),
        1 => "Yesterday".to_owned(),
        _ => day.format("%A %-d %B").to_string(),
    }
}

/// `looks` is in the order of `list.rows()`, `None` for a day's heading. One dismissed slides out
/// and fades before those below rise into its place.
pub fn earlier(list: &EarlierList, mut looks: Vec<Option<Look>>, empty: EmptyView) -> Block {
    let empty = list.is_empty().then(|| {
        let outgoing = list
            .rows()
            .iter()
            .map(|row| row.exit.room())
            .fold(0.0, f32::max);
        Empty {
            view: empty,
            opacity: 1.0 - outgoing,
        }
    });
    let drawn = list.drawn_y();
    let mut cards = Vec::new();
    for (index, row) in list.rows().iter().enumerate() {
        let block = match (&row.body, looks.get_mut(index).and_then(Option::take)) {
            (EarlierEntry::Day(day), _) => Block::heading(day_label(*day)),
            (EarlierEntry::Card(kept), Some(look)) => {
                let (session, id) = kept.key();
                message(
                    Kind::Earlier(session, id),
                    &kept.notification,
                    look,
                    Standing::front(row.height()),
                )
            }
            (EarlierEntry::Card(_), None) => continue,
        };
        cards.push(StackCard {
            y: drawn[index],
            height: row.height(),
            behind: 0.0,
            offset: row.exit.offset(),
            opacity: row.alpha.value().clamp(0.0, 1.0) * row.exit.opacity(),
            peeks: None,
            leaving: row.leaving,
            block,
        });
    }
    stack::stack(Stack {
        width: LIST_W,
        cards,
        height: list.extent(),
        scroll: Some(Scroll {
            visible: list.visible_height(),
            still: list.full_height(),
        }),
        empty,
    })
}

/// One as a pop-up, lying on a piece of the island's glass of its own.
pub fn toast(shown: &Toast, look: Look) -> Block {
    message(
        Kind::Toast(shown.id),
        &shown.notification,
        look,
        Standing::front(shown.height()),
    )
}

#[cfg(test)]
#[path = "card_test.rs"]
mod tests;
