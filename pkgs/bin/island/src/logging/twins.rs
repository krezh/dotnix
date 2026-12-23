use std::collections::VecDeque;

use super::entry::Entry;

const KEPT: usize = 512;
const APART: i64 = 2_000_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum From {
    Island,
    Journal,
}

#[derive(Default)]
pub struct Twins {
    island: VecDeque<Entry>,
    journal: VecDeque<Entry>,
}

fn twins(island: &Entry, journal: &Entry) -> bool {
    island.pid == journal.pid
        && (island.time - journal.time).abs() < APART
        && island.level == journal.level
        && island.module == journal.module
        && island.message == journal.message
        && island.fields.iter().all(|(name, value)| {
            let name = name.replace('.', "_").to_lowercase();
            journal.field(&name) == Some(value)
        })
}

impl Twins {
    pub fn is_new(&mut self, from: From, entry: &Entry) -> bool {
        let (own, other) = match from {
            From::Island => (&mut self.island, &mut self.journal),
            From::Journal => (&mut self.journal, &mut self.island),
        };
        let twin = other.iter().position(|other| match from {
            From::Island => twins(entry, other),
            From::Journal => twins(other, entry),
        });
        if let Some(twin) = twin {
            other.remove(twin);
            return false;
        }
        if own.len() == KEPT {
            own.pop_front();
        }
        own.push_back(entry.clone());
        true
    }
}

#[cfg(test)]
#[path = "twins_test.rs"]
pub mod tests;
