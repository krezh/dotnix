//! What a feature describes its panel with: its own island part, its glyphs, the marks other
//! features lend, and handlers that reach the feature or the island.

use std::{
    any::Any,
    cell::Cell,
    path::{Path, PathBuf},
    rc::Rc,
    time::Duration,
};

use super::{AnyLocal, Local, Suggestion, Surface, instance::instance, widget_cx::redraw_by};
use crate::{
    components::{dropdown::Select, slider::OnChange},
    glyphs::Glyphs,
    panel::{Handler, Mark, Point, Ui},
};

pub struct PanelCx<'a> {
    glyphs: Glyphs,
    local: Option<&'a dyn AnyLocal>,
    redraw: &'a Cell<Option<Duration>>,
    pub(super) instance: Option<Rc<dyn Any>>,
    /// The mark a feature lends, by its name, as [`Feature::lead`] gives it; asked only when needed.
    lend: Box<dyn Fn(&str, Option<&str>) -> Option<Mark> + 'a>,
    /// What every feature knows is going on, as [`Feature::suggestion`] gives it; asked only when
    /// needed.
    suggest: Box<dyn Fn() -> Vec<Suggestion> + 'a>,
}

impl<'a> PanelCx<'a> {
    pub(crate) fn new(
        glyphs: Glyphs,
        local: Option<&'a dyn AnyLocal>,
        redraw: &'a Cell<Option<Duration>>,
        lend: Box<dyn Fn(&str, Option<&str>) -> Option<Mark> + 'a>,
        suggest: Box<dyn Fn() -> Vec<Suggestion> + 'a>,
    ) -> Self {
        Self {
            glyphs,
            local,
            redraw,
            instance: None,
            lend,
            suggest,
        }
    }

    /// What the other features know is going on now, such as the song playing; the panel then
    /// follows their changes.
    pub fn suggestions(&self) -> Vec<Suggestion> {
        (self.suggest)()
    }

    /// Asks to redraw the panel after `after`, when time-based text it shows next changes.
    pub fn redraw_in(&self, after: Duration) {
        redraw_by(self.redraw, after);
    }

    /// The mark the feature named `name` lends, showing `mood`, if it lends one now.
    pub fn lead(&self, name: &str, mood: Option<&str>) -> Option<Mark> {
        (self.lend)(name, mood)
    }

    pub fn glyph(&self, key: &str) -> Option<PathBuf> {
        self.glyphs.get(key).map(Path::to_path_buf)
    }

    pub fn local<T: Local>(&self) -> Option<&'a T> {
        self.local?.as_any().downcast_ref()
    }

    pub fn on_local<F: Surface>(&self, action: impl Fn(&F, &mut F::Local) + 'static) -> Handler {
        let with = self.on_local_with::<F, ()>(move |feature, local, ()| action(feature, local));
        Rc::new(move |ui: &mut dyn Ui| with((), ui))
    }

    pub fn on_local_with<F: Surface, T: 'static>(
        &self,
        action: impl Fn(&F, &mut F::Local, T) + 'static,
    ) -> Rc<dyn Fn(T, &mut dyn Ui)> {
        let instance = instance::<F>(&self.instance);
        Rc::new(move |value, ui: &mut dyn Ui| {
            let Some(instance) = &instance else {
                return;
            };
            let mut value = Some(value);
            ui.update_local(F::NAME, &mut |local| {
                if let (Some(local), Some(value)) =
                    (local.as_any_mut().downcast_mut::<F::Local>(), value.take())
                {
                    action(&instance.feature, local, value);
                }
            });
        })
    }

    pub fn on_point<F: Surface>(
        &self,
        action: impl Fn(&F, &mut F::Local, Option<(f32, f32)>) + 'static,
    ) -> Point {
        let instance = instance::<F>(&self.instance);
        Rc::new(move |at, ui: &mut dyn Ui| {
            let Some(instance) = &instance else {
                return;
            };
            ui.move_local(F::NAME, &mut |local| {
                if let Some(local) = local.as_any_mut().downcast_mut::<F::Local>() {
                    action(&instance.feature, local, at);
                }
            });
        })
    }

    pub fn call<F: Surface>(&self, action: impl Fn(&F) + 'static) -> Handler {
        self.on_island::<F>(move |feature, _| action(feature))
    }

    pub fn on_island<F: Surface>(&self, action: impl Fn(&F, &mut dyn Ui) + 'static) -> Handler {
        let instance = instance::<F>(&self.instance);
        Rc::new(move |ui: &mut dyn Ui| {
            if let Some(instance) = &instance {
                action(&instance.feature, ui);
            }
        })
    }

    pub fn slider<F: Surface>(&self, action: impl Fn(&F, f32) + 'static) -> OnChange {
        let instance = instance::<F>(&self.instance);
        Rc::new(move |value, _: &mut dyn Ui| {
            if let Some(instance) = &instance {
                action(&instance.feature, value);
            }
        })
    }

    /// For a dropdown: called with the index of the choice picked.
    pub fn pick<F: Surface>(&self, action: impl Fn(&F, usize) + 'static) -> Select {
        let instance = instance::<F>(&self.instance);
        Rc::new(move |index, _: &mut dyn Ui| {
            if let Some(instance) = &instance {
                action(&instance.feature, index);
            }
        })
    }
}
