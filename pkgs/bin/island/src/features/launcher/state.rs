use std::{path::PathBuf, sync::Arc};

use super::{
    desktop::{self, App},
    history,
};

use crate::{
    components::{
        list::{ROWS, Selection},
        search::ROW_STRIDE,
    },
    spring::Wheel,
};

#[derive(Clone, Default)]
pub struct Apps(pub(super) Arc<Vec<App>>);

impl PartialEq for Apps {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

impl Apps {
    pub(super) fn icons(&self) -> Vec<PathBuf> {
        self.0.iter().filter_map(|app| app.icon.clone()).collect()
    }

    fn matching(&self, query: &str) -> Vec<usize> {
        desktop::search(&self.0, query, &history::ranks())
    }
}

#[derive(Default)]
pub struct Local {
    pub(super) selection: Selection,
    apps: Apps,
    matching: Vec<usize>,
    fraction: f32,
    wheel: Option<Wheel>,
}

impl Local {
    pub(super) fn sync(&mut self, apps: &Apps) {
        let matching = apps.matching(&self.selection.query);
        let selected = self
            .selected()
            .and_then(|selected| {
                matching
                    .iter()
                    .position(|&index| apps.0[index].id == selected.id)
            })
            .unwrap_or(self.selection.selected);
        let top = self.selection.top;
        self.selection.keep(selected, matching.len());
        if self.selection.top != top || self.selection.top >= matching.len().saturating_sub(ROWS) {
            self.stop();
        }
        self.apps = apps.clone();
        self.matching = matching;
    }

    pub(super) fn matching(&self) -> impl ExactSizeIterator<Item = &App> {
        self.matching.iter().map(|&index| &self.apps.0[index])
    }

    pub(super) fn selected(&self) -> Option<&App> {
        self.matching
            .get(self.selection.selected)
            .map(|&index| &self.apps.0[index])
    }

    pub(super) fn point(&mut self, position: usize) {
        let top = self.selection.top;
        self.selection.point(position, self.matching.len());
        if self.fraction > 0.0 && position == top + ROWS {
            self.selection.top = top;
        }
    }

    pub(super) fn step(&mut self, step: i32) {
        self.stop();
        self.selection.step(step, self.matching.len());
    }

    pub(super) fn fraction(&self) -> f32 {
        self.fraction
    }

    fn stop(&mut self) {
        self.wheel = None;
        self.fraction = 0.0;
    }

    fn reach(&self) -> f32 {
        self.matching.len().saturating_sub(ROWS) as f32 * ROW_STRIDE
    }

    fn offset(&self) -> f32 {
        self.selection.top as f32 * ROW_STRIDE + self.fraction
    }

    fn show(&mut self, offset: f32) {
        let top = (offset / ROW_STRIDE).floor() as usize;
        self.fraction = offset - top as f32 * ROW_STRIDE;
        self.selection
            .scroll(top as i32 - self.selection.top as i32, self.matching.len());
    }

    pub(super) fn scroll(&mut self, pixels: f32, touch: bool) {
        let offset = self.offset();
        let reach = self.reach();
        if touch {
            self.wheel = None;
            self.show((offset + pixels).clamp(0.0, reach));
        } else {
            self.wheel
                .get_or_insert_with(|| Wheel::new(offset))
                .turn(pixels, reach);
        }
    }

    pub(super) fn search(&mut self, change: impl FnOnce(&mut String)) {
        self.stop();
        self.selection.search(change);
        self.matching = self.apps.matching(&self.selection.query);
    }
}

impl crate::features::Local for Local {
    fn advance(&mut self, dt: f32, now: std::time::Instant) {
        if let Some(mut wheel) = self.wheel.take() {
            let mut offset = self.offset();
            if wheel.advance(&mut offset, self.reach(), dt, now) {
                self.wheel = Some(wheel);
            }
            self.show(offset);
        }
    }

    fn is_settled(&self) -> bool {
        self.wheel.is_none()
    }

    fn panel_closed(&mut self) {
        self.stop();
        self.selection.reset();
        self.matching = self.apps.matching("");
    }
}

#[cfg(test)]
#[path = "state_test.rs"]
mod tests;
