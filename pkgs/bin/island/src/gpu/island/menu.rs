use std::{
    pin::Pin,
    task::{Context, Poll},
    time::Instant,
};

use super::{
    sizes::{LEAVE_GRACE, SHADOW_BELOW},
    state::Island,
    ui::IslandUi,
};
use crate::{
    bar_widget::Pointer,
    gpu::{
        menu::{self, Menu},
        paint::Painter,
        renderer::{Gpu, Sprite, inside},
    },
    merge::Merge,
    stage::{Mode, SURFACE_H, SURFACE_W},
};

impl Island {
    /// Also shows any pop-up that waited for the menu.
    pub fn close_menu(&mut self) {
        self.awaited = None;
        self.awaited_icon = None;
        self.menu_home = None;
        self.menu_leave_at = None;
        let Some(menu) = self.menu.as_mut().filter(|menu| menu.is_open()) else {
            return;
        };
        menu.close();
        self.last_frame.get_or_insert_with(Instant::now);
        self.dirty = true;
        if self.stage.popup_waiting() {
            self.set_mode(Mode::Collapsed);
        }
    }

    /// Hangs a menu of the icons the widget gave with `source`, at `anchor`.
    pub(super) fn hang_icons(&mut self, source: String, anchor: f32) {
        let Some((home, icons)) = self.cache.iter().find_map(|(kind, cached)| {
            cached
                .drawn
                .icons
                .as_ref()
                .filter(|(given, _)| *given == source)
                .map(|(_, icons)| (*kind, icons.clone()))
        }) else {
            return;
        };
        if icons.is_empty() || self.stage.mode != Mode::Collapsed || self.stage.fullscreen {
            return;
        }
        let pressed = self.pressing.filter(|(widget, _)| *widget == home);
        let spot = self
            .placed
            .iter()
            .filter(|placed| match pressed {
                Some((_, index)) => placed.widget == home && placed.index == index,
                None => {
                    placed.widget == home && placed.x <= anchor && anchor <= placed.x + placed.w
                }
            })
            .min_by(|a, b| a.w.total_cmp(&b.w))
            .map(|placed| (placed.index, placed.x + placed.w / 2.0));
        let (index, anchor) = spot.unwrap_or((0, anchor));
        self.awaited = None;
        self.awaited_icon = None;
        match &mut self.menu {
            Some(menu) => menu.replace_icons(source, &icons, anchor),
            None => self.menu = Some(Menu::of_icons(source, &icons, anchor)),
        }
        self.menu_home = Some((home, index));
        self.menu_leave_at = None;
        self.last_frame.get_or_insert_with(Instant::now);
        self.dirty = true;
    }

    /// Keeps a menu of icons in step with the icons its widget gives now.
    pub(super) fn sync_menu_icons(&mut self) {
        let followed = self.menu_home.and_then(|(widget, index)| {
            self.placed
                .iter()
                .find(|placed| placed.widget == widget && placed.index == index)
                .map(|placed| placed.x + placed.w / 2.0)
        });
        let Some(menu) = self
            .menu
            .as_mut()
            .filter(|menu| menu.has_icons() && menu.is_open())
        else {
            return;
        };
        if let Some(anchor) = followed {
            menu.follow(anchor);
        }
        let icons = self.cache.values().find_map(|cached| {
            cached
                .drawn
                .icons
                .as_ref()
                .filter(|(source, _)| *source == menu.source)
                .map(|(_, icons)| icons)
        });
        match icons {
            Some(icons) if !icons.is_empty() => menu.sync_icons(icons),
            _ => self.close_menu(),
        }
    }

    /// Opens the menu of the icon in place `index` of the row below it, or closes it again.
    pub(super) fn choose_icon(&mut self, index: usize) {
        let Some(menu) = &mut self.menu else {
            return;
        };
        let Some(key) = menu.icon(index).map(|icon| icon.key.clone()) else {
            return;
        };
        if menu.is_chosen(&key) {
            menu.unchoose();
            self.awaited_icon = None;
        } else if let Some(fetch) = menu.fetch(&key) {
            self.awaited_icon = Some((key, fetch()));
        } else if let Some(own_menu) = menu.icon(index).and_then(|icon| icon.own_menu.clone()) {
            let x = menu
                .icon_rect(index)
                .map_or(menu.rect[0], |rect| rect[0] + rect[2] / 2.0);
            self.close_menu();
            own_menu(Pointer { x }, &mut IslandUi { island: self });
        }
        self.dirty = true;
    }

    #[tracing::instrument(level = "trace", skip_all)]
    pub fn poll_menu(&mut self, cx: &mut Context<'_>) {
        if let Some((key, response)) = &mut self.awaited_icon
            && let Poll::Ready(root) = Pin::new(response).poll(cx)
        {
            let key = key.clone();
            self.awaited_icon = None;
            if let (Ok(Some(root)), Some(menu)) = (root, &mut self.menu)
                && !root.children.is_empty()
                && menu.is_open()
            {
                menu.choose(&key, root);
                self.last_frame.get_or_insert_with(Instant::now);
                self.dirty = true;
            }
        }
        let Some(awaited) = &mut self.awaited else {
            return;
        };
        let Poll::Ready(root) = Pin::new(&mut awaited.response).poll(cx) else {
            return;
        };
        if let Some(awaited) = self.awaited.take()
            && let Ok(Some(root)) = root
            && !root.children.is_empty()
            && self.stage.mode == Mode::Collapsed
            && !self.stage.fullscreen
        {
            match &mut self.menu {
                Some(menu) => menu.replace(awaited.source, root, awaited.pick, awaited.anchor),
                None => {
                    self.menu = Some(Menu::new(
                        awaited.source,
                        root,
                        awaited.pick,
                        awaited.anchor,
                    ));
                }
            }
            self.menu_home = awaited.home;
            self.menu_leave_at = None;
            self.awaited_icon = None;
            self.last_frame.get_or_insert_with(Instant::now);
            self.dirty = true;
        }
    }

    /// The menu hanging from the bar this frame, and how it blends into it: never so softly that the
    /// blend reaches the bar's rounded ends.
    pub(super) fn merge(&self, radius: f32) -> Option<Merge> {
        let menu = self.menu.as_ref()?;
        let hang = menu.rect;
        if hang[3] < 0.5 || hang[2] < 1.0 {
            return None;
        }
        let (rounding, blend) = menu.blend();
        let body = self.body;
        let room = (hang[0] - body[0] - radius).min(body[0] + body[2] - radius - hang[0] - hang[2]);
        Some(Merge {
            hang,
            radius: rounding,
            blend: blend.min((2.0 * room).max(menu::SOFT_OPEN)),
        })
    }

    /// Where the menu hangs this frame, so what is cut round it fits it.
    pub(super) fn place_menu(&mut self, painter: &mut Painter) {
        let body = self.body;
        let radius = self.look.corner.0.min(body[3] / 2.0);
        let scale = self.scale;
        let rest_w = self.bar_width(true).min(body[2]);
        let rest_x = ((SURFACE_W - rest_w) / 2.0 * scale).round() / scale;
        if let Some(menu) = &mut self.menu {
            let edges = (
                rest_x + radius + crate::menu::FILLET,
                rest_x + rest_w - radius - crate::menu::FILLET,
                body[1] + body[3],
                self.screen_h.min(SURFACE_H) - SHADOW_BELOW,
            );
            menu.place(edges, painter, scale);
        }
    }

    pub(super) fn menu_sprites(&mut self, painter: &mut Painter, gpu: &Gpu, out: &mut Vec<Sprite>) {
        let (pointer, scale) = (self.pointer, self.scale);
        let held = self.holding(false);
        if let Some(menu) = &mut self.menu {
            menu.draw(pointer, held, painter, gpu, scale, out);
        }
    }

    /// A menu that closes as the pointer leaves it, and the widget it hangs from, does so a
    /// moment after the pointer is off both; coming back keeps it open.
    pub(super) fn aim_menu_leave(&mut self, at: Option<(f32, f32)>) {
        let leaves = self
            .menu
            .as_ref()
            .is_some_and(|menu| menu.leaves && menu.is_open());
        let Some((home, _)) = self.menu_home.filter(|_| leaves) else {
            self.menu_leave_at = None;
            return;
        };
        let body = self.body;
        let over = at.is_some_and(|at| {
            self.menu.as_ref().is_some_and(|menu| inside(menu.rect, at))
                || self.placed.iter().any(|placed| {
                    placed.widget == home && inside([placed.x, body[1], placed.w, body[3]], at)
                })
        });
        if over {
            self.menu_leave_at = None;
        } else if self.menu_leave_at.is_none() {
            self.menu_leave_at = Some(Instant::now() + LEAVE_GRACE);
        }
    }
}
