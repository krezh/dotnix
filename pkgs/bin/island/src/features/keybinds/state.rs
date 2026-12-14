use std::sync::Arc;

use super::{
    entry::{Entry, query_words},
    group::{Group, TABS},
};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct State {
    pub(super) entries: Arc<Vec<Entry>>,
    /// The compositor they were read from.
    pub(super) source: Option<&'static str>,
    pub(super) fault: Option<Fault>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Fault {
    /// Neither supported compositor is running.
    Unsupported,
    Unreadable(String),
}

/// Under All, then each of [`TABS`].
pub(super) const TAB_COUNT: usize = TABS.len() + 1;

impl State {
    /// What the tab at `tab` keeps of what matches `query`, in order.
    pub(super) fn matching(&self, query: &str, tab: usize) -> Vec<&Entry> {
        let words = query_words(query);
        self.entries
            .iter()
            .filter(|entry| admits(tab, &entry.group) && entry.matches(&words))
            .collect()
    }

    pub(super) fn counts(&self, query: &str) -> [usize; TAB_COUNT] {
        let words = query_words(query);
        let mut counts = [0; TAB_COUNT];
        for entry in self.entries.iter().filter(|entry| entry.matches(&words)) {
            for (tab, count) in counts.iter_mut().enumerate() {
                if admits(tab, &entry.group) {
                    *count += 1;
                }
            }
        }
        counts
    }
}

fn admits(tab: usize, group: &Group) -> bool {
    match tab.checked_sub(1) {
        None => true,
        Some(index) => TABS.get(index) == Some(group),
    }
}
