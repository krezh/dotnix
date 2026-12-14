//! What the open browser shows: the search, the tab and the selection, kept in view past the
//! groups' labels.

use std::rc::Rc;

use super::entry::Entry;
use crate::components::{
    list::{ROWS, Selection},
    search::SECTION_SHARE,
};

#[derive(Default)]
pub struct Picker {
    pub(super) selection: Selection,
    pub(super) tab: usize,
}

/// Where the shown rows start a new group, which a label goes over.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Layout {
    pub(super) count: usize,
    starts: Rc<[usize]>,
}

impl Layout {
    pub(super) fn of(entries: &[&Entry]) -> Self {
        let starts = entries
            .iter()
            .enumerate()
            .filter(|(position, entry)| {
                position
                    .checked_sub(1)
                    .is_none_or(|before| entries[before].group != entry.group)
            })
            .map(|(position, _)| position)
            .collect();
        Self {
            count: entries.len(),
            starts,
        }
    }

    pub(super) fn starts_group(&self, position: usize) -> bool {
        self.starts.contains(&position)
    }

    /// How many rows from `top` show whole, the labels among them taking their share.
    fn whole(&self, top: usize) -> usize {
        let labels = (top..(top + ROWS).min(self.count))
            .filter(|&position| self.starts_group(position))
            .count();
        (ROWS as f32 - labels as f32 * SECTION_SHARE).floor() as usize
    }

    fn fit(&self, selection: &mut Selection) {
        while selection.selected >= selection.top + self.whole(selection.top).max(1) {
            selection.top += 1;
        }
    }
}

impl Picker {
    pub(super) fn point(&mut self, position: usize, layout: &Layout) {
        self.selection.point(position, layout.count);
        layout.fit(&mut self.selection);
    }

    pub(super) fn step(&mut self, step: i32, layout: &Layout) {
        self.selection.step(step, layout.count);
        layout.fit(&mut self.selection);
    }

    pub(super) fn scroll(&mut self, rows: i32, layout: &Layout) {
        self.selection.scroll(rows, layout.count);
    }

    pub(super) fn search(&mut self, change: impl FnOnce(&mut String)) {
        self.selection.search(change);
    }

    pub(super) fn pick_tab(&mut self, tab: usize) {
        self.tab = tab;
        self.selection.search(|_| {});
    }
}

impl crate::features::Local for Picker {
    fn panel_closed(&mut self) {
        *self = Self::default();
    }
}
