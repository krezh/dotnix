use std::rc::Rc;

use futures::channel::oneshot;

use super::{
    Tray,
    arrival::{BLEND, RADIUS},
    icons::{ICON, Icons},
    sni::{Command, TrayItem},
};
use crate::{
    bar_widget::{BarWidget, Drip, Frame, Part, Pointer},
    features::WidgetCx,
    menu::{Fetch, MenuIcon},
    panel::Ui,
    theme::{BLUE, PEACH},
    tooltip::{Row, Tooltip},
    units::plural,
};

/// The line under an icon that wants attention.
const LINE_SHORT: f32 = 6.0;
const LINE_LONG: f32 = 16.0;
const LINE_H: f32 = 3.0;
const LINE_LIFT: f32 = 3.0;
/// The menu the fold hangs, by the name the island knows it by.
const FOLDED: &str = "tray";
/// How much bigger the fold's peek grows at the height of its knock.
const SWELL: f32 = 0.14;

impl Tray {
    /// Where an app that wants attention is in its breath, from 0 to 1 and back, easing at both
    /// ends.
    fn breath(&self) -> f32 {
        const CYCLE: f32 = 1.8;
        let phase = self.epoch.elapsed().as_secs_f32() / CYCLE * std::f32::consts::TAU;
        0.5 - 0.5 * phase.cos()
    }

    pub(super) fn widget_view(&self, w: &WidgetCx<'_>) -> Option<BarWidget> {
        let icons = w.local::<Icons>()?;
        icons.slots.iter().next()?;
        let half = w.padding();
        let breath = self.breath();
        let mut slots: Vec<Part> = icons
            .slots
            .iter()
            .map(|slot| {
                let item = &slot.item;
                let presence = slot.presence.value().clamp(0.0, 1.0) * icons.shown(&slot.key);
                let key = item.key.clone();
                let (click_key, menu_key, middle_key) = (key.clone(), key.clone(), key.clone());
                let opens_menu = item.item_is_menu && item.has_menu;
                let has_menu = item.has_menu;
                let mut widget = w
                    .base()
                    .width((ICON + 2.0 * half) * presence)
                    .padding(half * presence)
                    .clip()
                    .opacity(presence);
                if !item.title.is_empty() {
                    widget = widget.tooltip(Tooltip::named(item.title.clone()));
                }
                // Folding away, its icon is carried into the fold rather than shrinking with
                // its place.
                if icons.in_bar(&key) {
                    widget = match &item.icon {
                        Some(picture) => widget
                            .mark(key.clone())
                            .part(Part::Picture(picture.clone(), ICON)),
                        None => widget.small().part(Part::plain(
                            item.title
                                .chars()
                                .next()
                                .map(String::from)
                                .unwrap_or_default(),
                        )),
                    };
                }
                // A short line under the icon that slowly stretches and settles.
                if item.attention {
                    widget = widget.part(Part::Underline {
                        width: LINE_SHORT + (LINE_LONG - LINE_SHORT) * breath,
                        height: LINE_H,
                        lift: LINE_LIFT,
                        opacity: 0.55 + 0.45 * breath,
                        color: PEACH,
                    });
                }
                if opens_menu {
                    widget = widget.holds_press();
                }
                let on_right = if has_menu {
                    w.on_island(move |tray: &Tray, pointer: Pointer, ui: &mut dyn Ui| {
                        ui.stop_propagation();
                        tray.open_menu(menu_key.clone(), pointer.x, ui);
                    })
                } else {
                    w.on_island(move |tray: &Tray, pointer: Pointer, ui: &mut dyn Ui| {
                        let (x, y) = ui.below_bar(pointer.x).unwrap_or_default();
                        tray.send(Command::ContextMenu(menu_key.clone(), x, y));
                    })
                };
                Part::Widget(
                    widget
                        .on_click(w.on_island(
                            move |tray: &Tray, pointer: Pointer, ui: &mut dyn Ui| {
                                if opens_menu {
                                    tray.open_menu(click_key.clone(), pointer.x, ui);
                                } else {
                                    tray.send(Command::Activate(click_key.clone()));
                                }
                            },
                        ))
                        .on_right(on_right)
                        .on_middle(w.call(move |tray: &Tray| {
                            tray.send(Command::Secondary(middle_key.clone()));
                        })),
                )
            })
            .collect();
        let fold = icons.fold();
        if fold > 0.001 {
            slots.push(Part::Widget(self.fold_view(w, icons, fold)));
        }
        Some(BarWidget::new(Frame::Row).parts(slots))
    }

    /// The fold: a peek at the apps behind it, which hangs them in a row from the bar.
    fn fold_view(&self, w: &WidgetCx<'_>, icons: &Icons, fold: f32) -> BarWidget {
        let half = w.padding();
        let folded = icons.folded();
        let pictures = folded
            .iter()
            .filter_map(|item| Some((item.key.clone(), item.icon.clone()?)))
            .collect();
        let bump = icons.bump();
        let mut widget = w
            .base()
            .width((ICON + 2.0 * half) * fold)
            .padding(half * fold)
            .clip()
            .opacity(fold)
            .tooltip(Tooltip::fact(Row::new(
                "Tray",
                BLUE,
                plural(folded.len(), "more app", "more apps"),
            )))
            .part(Part::Peek {
                pictures,
                swell: 1.0 + SWELL * bump,
                glow: bump.min(1.0),
            })
            .holds_press()
            .icons(
                FOLDED,
                folded
                    .iter()
                    .filter_map(|item| self.menu_icon(item, w))
                    .collect(),
            )
            .on_click(w.on_island(|_: &Tray, pointer: Pointer, ui: &mut dyn Ui| {
                if ui.menu_open_for(FOLDED) {
                    ui.close_menu();
                } else {
                    ui.hang_icons(FOLDED.to_owned(), pointer.x);
                }
            }));
        if let Some(arrival) = &icons.arrival {
            let picture = icons
                .slots
                .iter()
                .find(|slot| slot.key == arrival.key)
                .and_then(|slot| slot.item.icon.clone());
            widget = widget.drip(Drip {
                below: arrival.below(),
                radius: arrival.radius(),
                blend: BLEND,
                picture,
                side: ICON * (arrival.radius() / RADIUS).min(1.0),
                opacity: arrival.opacity(),
            });
        }
        widget
    }

    /// `item` in the fold's row: a click does what it does in the bar, and its menu opens below.
    fn menu_icon(&self, item: &TrayItem, w: &WidgetCx<'_>) -> Option<MenuIcon> {
        let picture = item.icon.clone()?;
        let key = item.key.clone();
        let opens_menu = item.item_is_menu && item.has_menu;
        let activate = (!opens_menu).then(|| {
            let (tray, key) = (self.clone(), key.clone());
            Rc::new(move || tray.send(Command::Activate(key.clone()))) as Rc<dyn Fn()>
        });
        let entries = item.has_menu.then(|| {
            let (tray, key) = (self.clone(), key.clone());
            Rc::new(move || {
                let (reply, response) = oneshot::channel();
                tray.send(Command::Menu(key.clone(), reply));
                response
            }) as Fetch
        });
        let own_menu = (!item.has_menu).then(|| {
            let key = key.clone();
            w.on_island(move |tray: &Tray, pointer: Pointer, ui: &mut dyn Ui| {
                let (x, y) = ui.below_bar(pointer.x).unwrap_or_default();
                tray.send(Command::ContextMenu(key.clone(), x, y));
            })
        });
        Some(MenuIcon {
            key: key.clone(),
            label: item.title.clone(),
            picture,
            activate,
            entries,
            pick: Rc::from(self.picker(key)),
            own_menu,
        })
    }
}
