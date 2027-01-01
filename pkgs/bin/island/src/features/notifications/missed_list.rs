use std::{
    collections::{HashMap, HashSet, hash_map},
    time::{Duration, Instant},
};

use super::{card, notification::Notification};
use crate::{
    components::{
        measure::Measure,
        rows::{self, Kept, Kind, Place, Rows},
        stack::{self, PEEKS},
    },
    spring::Spring,
    stage::{CONTENT_IN, CONTENT_OUT, SHAPE_SPRING},
};

/// How long the front of a group is on its way before the next comes forward.
const FORWARD_AFTER: Duration = Duration::from_millis(60);
/// How far out the front of a group leaving whole is as the edges below it go.
const EDGES_GO_AT: f32 = 0.4;
/// Below a group, besides the gap between cards.
const GROUP_GAP: f32 = 4.0;
/// A group's heading over its cards.
pub const HEAD_H: f32 = 24.0;
const HEAD_GAP: f32 = 6.0;

#[derive(Clone)]
pub enum Body {
    Card(Notification),
    /// Over an app's cards, when it has more than one.
    Head {
        app: String,
        count: usize,
        via: Option<String>,
        open: bool,
    },
}

#[derive(Clone, PartialEq, Eq)]
pub enum Key {
    Card(u32),
    Head(String),
}

/// Where a card sits in its group.
#[derive(Clone, Copy)]
pub struct Stacked {
    /// How far behind the front card of its group it is folded; 0 for one in front.
    depth: usize,
    /// Drawn this tall, as the card it is folded behind.
    clip: Option<f32>,
    /// The edges of the cards folded behind it that show below it.
    peeks: usize,
    /// How far behind its own place the front of its group is, still coming forward.
    front_behind: f32,
}

pub struct Folded {
    pub depth: usize,
    pub clip: Option<f32>,
    pub peeks: usize,
    /// How far out each of those edges is, nearest first: 1 while folded, 0 once spread out.
    pub edges: [Spring; PEEKS.len()],
    /// How many places behind the front one just uncovered still is, 0 once it is there.
    forward: Spring,
    /// How tall it was drawn behind the one it was folded behind, no more than its own height.
    folded_height: f32,
}

/// How far out the edge at `index` is with `peeks` of them showing.
fn shows(index: usize, peeks: usize) -> f32 {
    if index < peeks { 1.0 } else { 0.0 }
}

/// Those folded behind another are out of sight until spread out.
fn faded(depth: usize) -> f32 {
    if depth == 0 { 1.0 } else { 0.0 }
}

pub enum Groups {}

impl Kind for Groups {
    type Body = Body;
    type Key = Key;
    type Place = Stacked;
    type Extra = Folded;

    const WIDTH: f32 = card::LIST_W;

    /// About five cards.
    const MAX_VISIBLE_H: f32 = 600.0;

    fn key(body: &Body) -> Key {
        match body {
            Body::Card(notification) => Key::Card(notification.id),
            Body::Head { app, .. } => Key::Head(app.clone()),
        }
    }

    fn alpha(place: &Stacked) -> f32 {
        faded(place.depth)
    }

    fn slides(body: &Body) -> bool {
        matches!(body, Body::Card(_))
    }

    fn enter(place: &Stacked, animate: bool, reveal_at: Instant) -> Folded {
        let edges = std::array::from_fn(|index| {
            let out = shows(index, place.peeks);
            let mut edge = Spring::new(if animate { 0.0 } else { out }, SHAPE_SPRING, 0.002);
            if animate {
                edge.retarget_at(out, SHAPE_SPRING, reveal_at);
            }
            edge
        });
        Folded {
            depth: place.depth,
            clip: place.clip,
            peeks: place.peeks,
            edges,
            forward: Spring::new(0.0, SHAPE_SPRING, 0.002),
            folded_height: 0.0,
        }
    }

    /// The front of a folded group gives no room back while others of it stay: the next of them is
    /// already there under it, and takes over the edges showing below. A taller one lends it the
    /// difference, so the list does not close on it before it is out of the way.
    fn leave(row: &mut Row, placed: &[Place<Self>]) {
        let next = row.notification().and_then(|front| {
            placed
                .iter()
                .find(|place| matches!(&place.body, Body::Card(card) if card.app == front.app))
        });
        if row.depth == 0
            && row.peeks > 0
            && let Some(next) = next
        {
            row.room = (row.height() - next.height).max(0.0);
            row.lends = true;
            for edge in &mut row.extra.edges {
                edge.reset(0.0);
            }
        }
    }

    fn kept(row: &mut Row, place: &Place<Self>, kept: Kept) {
        let alpha = faded(place.extra.depth);
        let peeks = place.extra.peeks;
        // Uncovered by the one in front of it leaving.
        let promoted = row.depth > 0 && place.extra.depth == 0 && kept.left > 0;
        if kept.animate && promoted {
            row.alpha.reset(alpha);
            row.y.reset(place.y);
            row.extra.folded_height = row.height().min(place.height);
            row.extra.forward.reset(1.0 + place.extra.front_behind);
            row.extra
                .forward
                .retarget_at(0.0, SHAPE_SPRING, Instant::now() + FORWARD_AFTER);
            for (index, edge) in row.extra.edges.iter_mut().enumerate() {
                edge.reset(shows(index, peeks));
            }
        } else if kept.animate {
            row.alpha.retarget(alpha, CONTENT_IN);
            for (index, edge) in row.extra.edges.iter_mut().enumerate() {
                edge.retarget(shows(index, peeks), SHAPE_SPRING);
            }
        } else {
            row.alpha.reset(alpha);
            for (index, edge) in row.extra.edges.iter_mut().enumerate() {
                edge.reset(shows(index, peeks));
            }
        }
    }

    fn assign(row: &mut Row, place: Stacked) {
        row.extra.depth = place.depth;
        row.extra.clip = place.clip;
        row.extra.peeks = place.peeks;
    }

    fn advance(folded: &mut Folded, out: f32, dt: f32, now: Instant) {
        folded.forward.advance(dt, now);
        for edge in &mut folded.edges {
            // With all of a group going, its edges stay until the front is on its way.
            if out > EDGES_GO_AT && edge.target() > 0.0 {
                edge.retarget(0.0, CONTENT_OUT);
            }
            edge.advance(dt, now);
        }
    }

    fn settled(folded: &Folded) -> bool {
        folded.forward.is_settled() && folded.edges.iter().all(Spring::is_settled)
    }
}

pub type Row = rows::Row<Groups>;

impl Row {
    /// The front of a group with cards folded behind it, which opens the group when clicked.
    pub fn folded_front(&self) -> bool {
        !self.leaving && self.depth == 0 && self.peeks > 0
    }

    /// How many places behind the front of its group it is drawn, 0 once there.
    pub fn behind(&self) -> f32 {
        self.forward.value().max(0.0)
    }

    /// As tall as it shows by itself: as the card it is folded behind, easing to its own height as
    /// it comes forward.
    pub fn drawn_height(&self) -> f32 {
        let own = self.clip.unwrap_or(self.height());
        own + (self.folded_height - own) * self.behind().min(1.0)
    }

    pub fn notification(&self) -> Option<&Notification> {
        match &self.body {
            Body::Card(notification) => Some(notification),
            Body::Head { .. } => None,
        }
    }
}

/// Each app's cards are grouped under a heading once it has more than one, folded behind the
/// newest until opened.
#[derive(Default)]
pub struct MissedList {
    rows: Rows<Groups>,
    items: Vec<Notification>,
    /// Apps whose cards are spread out rather than folded.
    open: HashSet<String>,
    /// How many lines each card's text takes, once measured.
    lines: HashMap<u32, usize>,
    /// Apps in the order their groups show: one moves to the top only when something new arrives
    /// for it, so dismissing never moves a group.
    order: Vec<String>,
}

/// Its visible height is known from the cards' heights alone, so the center never has to measure
/// it, and dismissing while the list overflows leaves the center's size alone.
impl std::ops::Deref for MissedList {
    type Target = Rows<Groups>;

    fn deref(&self) -> &Rows<Groups> {
        &self.rows
    }
}

impl MissedList {
    pub fn sync(&mut self, items: &[Notification], animate: bool, reveal_at: Instant) {
        let arrived: Vec<&str> = items
            .iter()
            .filter(|item| !self.items.iter().any(|known| known.id == item.id))
            .map(|item| item.app.as_str())
            .collect();
        self.order
            .retain(|app| items.iter().any(|item| item.app == *app));
        for app in arrived.iter().rev() {
            self.order.retain(|known| known != app);
            self.order.insert(0, (*app).to_owned());
        }
        let before = &self.items;
        self.lines.retain(|id, _| {
            items.iter().any(|item| {
                item.id == *id
                    && before
                        .iter()
                        .find(|known| known.id == *id)
                        .is_none_or(|known| known.body == item.body)
            })
        });
        self.items = items.to_vec();
        self.open
            .retain(|app| items.iter().filter(|item| item.app == *app).count() > 1);
        self.layout(animate, reveal_at);
    }

    /// Shows `items` in place of what it shows now, such as another source's: cards in both slide
    /// to their new places, and the rest fade where they are, together, giving their room at once.
    pub fn swap(&mut self, items: &[Notification], now: Instant) {
        self.rows.swapping = true;
        self.sync(items, true, now);
        self.rows.swapping = false;
    }

    /// Spreads an app's cards out, or folds them back behind the newest.
    pub fn toggle(&mut self, app: &str) {
        if !self.open.remove(app) {
            self.open.insert(app.to_owned());
        }
        self.layout(true, Instant::now());
    }

    /// True when any new card's text changed its height.
    pub fn measure(&mut self, measure: &Measure<'_>) -> bool {
        let mut measured = false;
        for item in &self.items {
            if let hash_map::Entry::Vacant(place) = self.lines.entry(item.id) {
                let lines = card::body_lines(&item.body, card::LIST_W, card::LIST_LINES, measure);
                place.insert(lines);
                measured = true;
            }
        }
        if measured {
            self.layout(true, Instant::now());
        }
        measured
    }

    fn card_height(&self, notification: &Notification) -> f32 {
        card::missed_height(
            notification,
            self.lines.get(&notification.id).copied().unwrap_or(1),
        )
    }

    /// Each app's cards together, newest first, the groups in their kept order.
    fn groups(&self) -> Vec<Vec<&Notification>> {
        let mut groups: Vec<Vec<&Notification>> = Vec::new();
        for item in &self.items {
            match groups.iter_mut().find(|group| group[0].app == item.app) {
                Some(group) => group.push(item),
                None => groups.push(vec![item]),
            }
        }
        groups.sort_by_key(|group| {
            self.order
                .iter()
                .position(|app| *app == group[0].app)
                .unwrap_or(usize::MAX)
        });
        groups
    }

    /// How far the front card of `app` still has to come forward.
    fn front_behind(&self, app: &str) -> f32 {
        self.rows
            .rows()
            .iter()
            .filter(|row| !row.leaving && row.depth == 0)
            .find(|row| row.notification().is_some_and(|card| card.app == app))
            .map_or(0.0, Row::behind)
    }

    fn placements(&self) -> (Vec<Place<Groups>>, f32) {
        const ALONE: Stacked = Stacked {
            depth: 0,
            clip: None,
            peeks: 0,
            front_behind: 0.0,
        };
        let mut placed = Vec::new();
        let mut y = 0.0;
        for group in self.groups() {
            let app = &group[0].app;
            let open = self.open.contains(app);
            if group.len() > 1 {
                placed.push(Place {
                    body: Body::Head {
                        app: app.clone(),
                        count: group.len(),
                        via: group[0]
                            .posted
                            .as_ref()
                            .filter(|posted| posted.via)
                            .map(|posted| posted.origin.source.clone()),
                        open,
                    },
                    y,
                    height: HEAD_H,
                    room: HEAD_H + HEAD_GAP,
                    extra: ALONE,
                });
                y += HEAD_H + HEAD_GAP;
            }
            if open || group.len() == 1 {
                let place = Stacked {
                    front_behind: self.front_behind(app),
                    ..ALONE
                };
                let below = if group.len() > 1 { GROUP_GAP } else { 0.0 };
                for item in group {
                    let height = self.card_height(item);
                    placed.push(Place {
                        body: Body::Card(item.clone()),
                        y,
                        height,
                        room: height + stack::GAP,
                        extra: place,
                    });
                    y += height + stack::GAP;
                }
                y += below;
                continue;
            }
            let front_behind = self.front_behind(app);
            let front = self.card_height(group[0]);
            let peeks = (group.len() - 1).min(PEEKS.len());
            let below = PEEKS[..peeks].iter().sum::<f32>() + GROUP_GAP;
            for (depth, item) in group.into_iter().enumerate() {
                placed.push(Place {
                    body: Body::Card(item.clone()),
                    y,
                    height: front,
                    room: if depth == 0 {
                        front + below + stack::GAP
                    } else {
                        0.0
                    },
                    extra: Stacked {
                        depth,
                        clip: (depth > 0).then_some(front),
                        peeks: if depth == 0 { peeks } else { 0 },
                        front_behind,
                    },
                });
            }
            y += front + below + stack::GAP;
        }
        (placed, (y - stack::GAP).max(0.0))
    }

    fn layout(&mut self, animate: bool, reveal_at: Instant) {
        let (placed, height) = self.placements();
        self.rows.layout(placed, height, animate, reveal_at);
    }

    pub fn advance(&mut self, dt: f32, now: Instant) {
        self.rows.advance(dt, now);
    }
}

#[cfg(test)]
#[path = "missed_list_test.rs"]
mod tests;
