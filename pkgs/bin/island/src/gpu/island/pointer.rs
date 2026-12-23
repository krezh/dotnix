use std::time::Instant;

use super::{
    sizes::{LEAVE_GRACE, LEFT, RIGHT},
    state::{Island, Tip},
    ui::IslandUi,
};
use crate::{
    bar::WIDGET_H,
    bar_widget::Press,
    components::slider::{HELD_H, HIT_H, HOVER_H, STRETCH_REACH},
    features::{self},
    gpu::{renderer::inside, widget::Hit},
    spring::{Spring, rubber},
    stage::{Mode, Panel, SHAPE_SPRING},
};

const MIDDLE: u32 = 0x112;

/// What pressing `button` on a widget's `hit` does.
pub(super) fn bar_press(hit: &Hit, button: u32) -> Option<Press> {
    match button {
        LEFT => hit.on_click.clone(),
        RIGHT => hit.on_right.clone(),
        MIDDLE => hit.on_middle.clone(),
        _ => None,
    }
}

/// How the pointer looks.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Cursor {
    Default,
    Pointer,
    Text,
    Grab,
    Grabbing,
}

/// Names what a hover in a panel covers by where it was laid out.
pub(super) fn pane_key(rect: [f32; 4]) -> u64 {
    use std::hash::{DefaultHasher, Hash, Hasher};
    let mut hasher = DefaultHasher::new();
    rect.map(|edge| edge.round() as i32).hash(&mut hasher);
    hasher.finish()
}

impl Island {
    pub(super) fn in_panel(&self, at: (f32, f32)) -> (f32, f32) {
        (at.0 - self.panel_at.0, at.1 - self.panel_at.1)
    }

    /// A press, in a panel or out of one, is held on what the pointer is still on.
    pub(super) fn holding(&self, panel: bool) -> bool {
        let (Some(pressed), Some(at)) = (&self.pressed, self.pointer) else {
            return false;
        };
        let spot = if panel { self.in_panel(at) } else { at };
        pressed.panel == panel && inside(pressed.rect, spot)
    }

    /// The innermost area under `pointer` that `answer` finds something in.
    pub(super) fn answer_at<T>(
        &self,
        pointer: (f32, f32),
        answer: impl Fn(&Hit) -> Option<T>,
    ) -> Option<T> {
        self.placed.iter().rev().find_map(|placed| {
            let hit = self
                .cache
                .get(&placed.widget)?
                .drawn
                .hits
                .get(placed.index)?;
            inside([placed.x, placed.y, placed.w, WIDGET_H], pointer)
                .then(|| answer(hit))
                .flatten()
        })
    }

    /// The pointer came over the island or left it. What features do with that, such as pausing a
    /// countdown, shows at once.
    pub(super) fn hover(&mut self, over: bool) {
        if self.stage.hovered == over {
            return;
        }
        for name in self.stage.set_pointer(over) {
            self.note_change(name);
        }
        self.dirty = true;
    }

    /// `at` is on its surface, which shows the island moved while it stands off the bar.
    pub fn pointer_moved(&mut self, at: (f32, f32)) {
        let (x, y) = self.stand.shift(self.scale);
        let at = (at.0 - x, at.1 - y);
        self.pointer = Some(at);
        let on_bubble = self.bubble.covers(at);
        self.point(if on_bubble { None } else { Some(at) });
        if on_bubble {
            self.hover(false);
            self.aim_menu_leave(None);
            self.tip = None;
            self.leave_at = None;
            self.last_frame.get_or_insert_with(Instant::now);
            self.dirty = true;
            return;
        }
        self.hover(true);
        self.leave_at = None;
        self.aim_menu_leave(Some(at));
        if let Some(grip) = self.held.clone() {
            let x = at.0 - self.panel_at.0 - grip.rect[0] - grip.offset;
            let width = grip.rect[2].max(1.0);
            let over = if x < 0.0 { x } else { (x - width).max(0.0) };
            self.stretch.reset(rubber(over, STRETCH_REACH));
            self.pulled = Some(grip.key);
            (grip.on_change)((x / width).clamp(0.0, 1.0), &mut IslandUi { island: self });
            self.dirty = true;
        }
        self.enter(at);
        let (tip, charted) = self.tip_at(at);
        match (&mut self.tip, tip) {
            (Some(shown), Some(text)) if shown.text == text => shown.at = at,
            (Some(shown), Some(text)) if shown.charted && charted => {
                shown.text = text;
                shown.at = at;
            }
            (_, Some(text)) => {
                let now = Instant::now();
                self.tip = Some(Tip {
                    text,
                    since: now,
                    at,
                    charted,
                    rechecked: now,
                    behind: false,
                    shown: false,
                });
            }
            (_, None) => self.tip = None,
        }
        self.dirty = true;
    }

    /// Tells the row under `at` the pointer came onto it, once per row.
    pub(super) fn enter(&mut self, at: (f32, f32)) {
        let entered = self.active_built().and_then(|built| {
            let local = self.in_panel(at);
            built
                .answering(local, |hit| hit.on_hover.is_some())
                .map(|hit| (hit.rect, hit.on_hover.clone()))
        });
        match entered {
            Some((rect, Some(handler))) if self.entered != Some(rect) => {
                self.entered = Some(rect);
                handler(&mut IslandUi { island: self });
            }
            Some(_) => {}
            None => self.entered = None,
        }
    }

    fn point(&mut self, at: Option<(f32, f32)>) {
        let local = at.map(|at| self.in_panel(at));
        let told = self.active_built().and_then(|built| {
            built.hits.iter().find_map(|hit| {
                let handler = hit.on_point.clone()?;
                let [x, y, w, h] = hit.rect;
                let from = local.map(|(px, py)| {
                    (
                        (px - x - w / 2.0) / w.max(1.0),
                        (py - y - h / 2.0) / h.max(1.0),
                    )
                });
                Some((handler, from))
            })
        });
        let Some((handler, from)) = told.filter(|_| local.is_some() || self.pointed) else {
            self.pointed = false;
            return;
        };
        self.pointed = local.is_some();
        handler(from, &mut IslandUi { island: self });
    }

    /// What the pointer should look like over the island.
    pub fn cursor(&self) -> Cursor {
        if self.held.is_some() {
            return Cursor::Grabbing;
        }
        let Some(at) = self.pointer else {
            return Cursor::Default;
        };
        if self.bubble.covers(at) {
            let carried = self
                .bubble
                .answer_at(&self.carried, at, |hit| {
                    hit.on_click.is_some().then_some(())
                })
                .is_some();
            return if carried {
                Cursor::Pointer
            } else {
                Cursor::Default
            };
        }
        if self
            .menu
            .as_ref()
            .is_some_and(|menu| menu.action_at(at).is_some())
            || self.chrome.iter().any(|hit| inside(hit.rect, at))
        {
            return Cursor::Pointer;
        }
        let local = self.in_panel(at);
        if let Some(built) = self.active_built() {
            if built.track_at(local).is_some() {
                return Cursor::Grab;
            }
            if let Some(hit) = built
                .under(local)
                .find(|hit| hit.on_click.is_some() || hit.hover.is_some() || hit.blocks)
            {
                return if hit.typing.is_some() {
                    Cursor::Text
                } else if hit.on_click.is_some() && !hit.blocks || hit.hover.is_some() {
                    Cursor::Pointer
                } else {
                    Cursor::Default
                };
            }
        }
        if self.stage.mode == Mode::Collapsed
            && self
                .answer_at(at, |hit| {
                    (hit.pressable || hit.on_click.is_some()).then_some(())
                })
                .is_some()
        {
            return Cursor::Pointer;
        }
        Cursor::Default
    }

    /// Names the pointer is on glide; off them they go back to their start.
    #[tracing::instrument(level = "trace", skip_all)]
    pub(super) fn aim_glides(&mut self) {
        let local = self.pointer.map(|at| self.in_panel(at));
        let on: Vec<u64> = self
            .active_built()
            .into_iter()
            .flat_map(|built| &built.marquees)
            .filter(|marquee| {
                marquee
                    .hover
                    .is_some_and(|rect| local.is_some_and(|local| inside(rect, local)))
            })
            .map(|marquee| marquee.key)
            .collect();
        self.glides.retain(|key, _| on.contains(key));
        for key in on {
            self.glides.entry(key).or_insert_with(Instant::now);
        }
    }

    /// Sliders the pointer is on show a handle, a little bigger while held.
    #[tracing::instrument(level = "trace", skip_all)]
    pub(super) fn aim_grips(&mut self) {
        let held = self.held.as_ref().map(|grip| grip.key);
        let local = self.pointer.map(|at| self.in_panel(at));
        let Some(built) = self.active_built() else {
            self.grips.clear();
            return;
        };
        let aims: Vec<(u64, f32)> = built
            .sliding
            .iter()
            .filter(|track| track.rect[3] <= HIT_H + 0.5)
            .map(|track| {
                let over = local.is_some_and(|local| inside(track.seen, local));
                let tall = if held == Some(track.key) {
                    HELD_H
                } else if over {
                    HOVER_H
                } else {
                    0.0
                };
                (track.key, tall)
            })
            .collect();
        self.grips
            .retain(|key, _| aims.iter().any(|(aimed, _)| aimed == key));
        for (key, tall) in aims {
            self.grips
                .entry(key)
                .or_insert_with(|| Spring::new(0.0, SHAPE_SPRING, 0.1))
                .retarget(tall, SHAPE_SPRING);
        }
    }

    pub fn pointer_left(&mut self) {
        self.point(None);
        self.pointer = None;
        self.pressed = None;
        if self.held.take().is_some() {
            self.stretch.retarget(0.0, SHAPE_SPRING);
        }
        self.tip = None;
        self.last_frame.get_or_insert_with(Instant::now);
        self.hover(false);
        self.aim_menu_leave(None);
        let stays = matches!(self.stage.mode, Mode::Open(Panel::Feature(name)) if features::stays_open(name));
        if !stays && !matches!(self.stage.mode, Mode::Collapsed | Mode::Open(Panel::Popups)) {
            self.leave_at = Some(Instant::now() + LEAVE_GRACE);
        }
        self.dirty = true;
    }
}
