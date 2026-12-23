use super::{
    pointer::bar_press,
    sizes::{LEFT, RIGHT},
    state::{Act, Grip, Island, Pressed},
    ui::IslandUi,
};
use crate::{
    bar::WIDGET_H,
    bar_widget::Pointer,
    components::slider::HANDLE_W,
    gpu::{
        chrome::Action,
        menu::{self, Menu},
        renderer::inside,
    },
    stage::{Mode, SHAPE_SPRING},
};

impl Island {
    /// `button` as Linux numbers them.
    pub fn release(&mut self, button: u32) {
        if button == RIGHT {
            let local = self.pointer.map(|at| self.in_panel(at));
            let handler = self
                .active_built()
                .zip(local)
                .and_then(|(built, local)| built.under(local).find_map(|hit| hit.on_right.clone()));
            if let Some(handler) = handler {
                handler(&mut IslandUi { island: self });
                self.stale = true;
                self.dirty = true;
            }
            return;
        }
        self.held = None;
        self.stretch.retarget(0.0, SHAPE_SPRING);
        self.dirty = true;
        let Some(pressed) = self.pressed.take() else {
            return;
        };
        let Some(at) = self.pointer else {
            return;
        };
        let spot = if pressed.panel { self.in_panel(at) } else { at };
        if !inside(pressed.rect, spot) {
            return;
        }
        match pressed.act {
            Act::Chrome(Action::Open(panel)) => self.set_mode(Mode::Open(panel)),
            Act::Chrome(Action::Close) => self.set_mode(Mode::Collapsed),
            Act::Panel(handler) => {
                handler(&mut IslandUi { island: self });
                self.stale = true;
            }
            Act::Menu(action) => match action {
                menu::Action::Enter(index) => {
                    if let Some(menu) = &mut self.menu {
                        menu.enter(index);
                    }
                }
                menu::Action::Back => {
                    if let Some(menu) = &mut self.menu {
                        menu.back();
                    }
                }
                menu::Action::Pick(id) => {
                    if let Some(menu) = &self.menu {
                        (menu.pick)(id);
                    }
                    self.close_menu();
                }
                menu::Action::Icon(index) => {
                    let activate = self
                        .menu
                        .as_ref()
                        .and_then(|menu| menu.icon(index))
                        .map(|icon| icon.activate.clone());
                    match activate {
                        Some(Some(activate)) => {
                            activate();
                            self.close_menu();
                        }
                        Some(None) => self.choose_icon(index),
                        None => {}
                    }
                }
            },
            Act::Bar(press, x) => press(Pointer { x }, &mut IslandUi { island: self }),
        }
    }

    /// `button` as Linux numbers them.
    pub fn press(&mut self, button: u32) {
        let Some(at) = self.pointer else {
            return;
        };
        self.tip = None;
        if self.bubble.covers(at) {
            let carried = self
                .bubble
                .answer_at(&self.carried, at, |hit| bar_press(hit, button));
            if let Some((press, rect)) = carried {
                if button == LEFT {
                    self.pressed = Some(Pressed {
                        act: Act::Bar(press, at.0),
                        rect,
                        panel: false,
                        sprites: (0, 0),
                    });
                } else {
                    press(Pointer { x: at.0 }, &mut IslandUi { island: self });
                }
                self.dirty = true;
            }
            return;
        }
        let menu_open = self.menu.as_ref().is_some_and(Menu::is_open);
        self.stopped = false;
        if menu_open {
            let row = self.menu.as_ref().and_then(|menu| menu.action_at(at));
            if let Some((_, menu::Action::Icon(index))) = row
                && button == RIGHT
            {
                self.choose_icon(index);
                return;
            }
            if let Some((rect, action)) = row.filter(|_| button == LEFT) {
                self.pressed = Some(Pressed {
                    act: Act::Menu(action),
                    rect,
                    panel: false,
                    sprites: (0, 0),
                });
                self.dirty = true;
                return;
            }
            if self.menu.as_ref().is_some_and(|menu| inside(menu.rect, at)) {
                return;
            }
            let holds = button == LEFT
                && self
                    .answer_at(at, |hit| hit.holds_press.then_some(()))
                    .is_some();
            if button == LEFT && !holds {
                self.close_menu();
            }
        }
        if button == LEFT
            && let Some(hit) = self.chrome.iter().find(|hit| inside(hit.rect, at))
        {
            self.pressed = Some(Pressed {
                act: Act::Chrome(hit.action),
                rect: hit.rect,
                panel: false,
                sprites: (0, 0),
            });
            return;
        }
        if let Some(built) = self.active_built() {
            let local = self.in_panel(at);
            let track = built
                .track_at(local)
                .filter(|_| button == LEFT)
                .map(|track| {
                    let level = track.fill.map_or(0.0, |(_, value)| value);
                    (track.key, track.rect, track.on_change.clone(), level)
                });
            if let Some((key, rect, on_change, level)) = track {
                let width = rect[2].max(1.0);
                let from_end = local.0 - (rect[0] + width * level);
                let on_end = from_end.abs() <= HANDLE_W;
                self.held = Some(Grip {
                    key,
                    rect,
                    on_change: on_change.clone(),
                    offset: if on_end { from_end } else { 0.0 },
                });
                if !on_end {
                    let value = ((local.0 - rect[0]) / width).clamp(0.0, 1.0);
                    on_change(value, &mut IslandUi { island: self });
                }
                self.dirty = true;
                return;
            }
            let found = built.under(local).find_map(|hit| {
                let handler = match button {
                    LEFT => hit.on_click.clone(),
                    RIGHT => hit.on_right.clone(),
                    _ => None,
                };
                handler.map(|handler| (handler, hit.rect, hit.immediate, (hit.from, hit.to)))
            });
            if let Some((handler, rect, immediate, sprites)) = found {
                if button == RIGHT {
                    return;
                }
                if immediate {
                    handler(&mut IslandUi { island: self });
                    self.stale = true;
                } else {
                    self.pressed = Some(Pressed {
                        act: Act::Panel(handler),
                        rect,
                        panel: true,
                        sprites,
                    });
                }
                self.dirty = true;
                return;
            }
        }
        let press = self.answer_at(at, |hit| bar_press(hit, button));
        self.pressing = self.placed.iter().rev().find_map(|placed| {
            let hit = self
                .cache
                .get(&placed.widget)?
                .drawn
                .hits
                .get(placed.index)?;
            (inside([placed.x, placed.y, placed.w, WIDGET_H], at)
                && bar_press(hit, button).is_some())
            .then_some((placed.widget, placed.index))
        });
        if let Some(press) = press {
            let place = self
                .placed
                .iter()
                .rev()
                .find(|placed| inside([placed.x, placed.y, placed.w, WIDGET_H], at))
                .map(|placed| [placed.x, placed.y, placed.w, WIDGET_H]);
            match place.filter(|_| button == LEFT) {
                Some(rect) => {
                    self.pressed = Some(Pressed {
                        act: Act::Bar(press, at.0),
                        rect,
                        panel: false,
                        sprites: (0, 0),
                    });
                }
                None => press(Pointer { x: at.0 }, &mut IslandUi { island: self }),
            }
        }
        if menu_open && button != LEFT && !self.stopped {
            self.close_menu();
        }
        self.dirty = true;
    }
}
