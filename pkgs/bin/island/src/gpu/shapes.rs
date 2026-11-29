//! Text shaped once and found again by its words and style, without copying the words to look,
//! keeping what was used lately when it grows too big.

use std::{
    collections::HashMap,
    hash::{BuildHasher, Hash, RandomState},
};

struct Kept<S, V> {
    text: String,
    style: S,
    value: V,
    used: u64,
}

pub struct Shapes<S, V> {
    kept: HashMap<u64, Vec<Kept<S, V>>>,
    hasher: RandomState,
    len: usize,
    most: usize,
    /// Counts lookups, so each kept one knows how lately it was used.
    tick: u64,
}

impl<S: Hash + Eq + Copy, V: Clone> Shapes<S, V> {
    pub fn new(most: usize) -> Self {
        Self {
            kept: HashMap::new(),
            hasher: RandomState::new(),
            len: 0,
            most,
            tick: 0,
        }
    }

    pub fn get(&mut self, text: &str, style: S) -> Option<V> {
        self.tick += 1;
        let hash = self.hasher.hash_one((text, style));
        let kept = self
            .kept
            .get_mut(&hash)?
            .iter_mut()
            .find(|kept| kept.text == text && kept.style == style)?;
        kept.used = self.tick;
        Some(kept.value.clone())
    }

    /// Past the most kept, those not used in the latest half of that many lookups go.
    pub fn insert(&mut self, text: &str, style: S, value: V) {
        self.tick += 1;
        if self.len >= self.most {
            let since = self.tick.saturating_sub((self.most / 2) as u64);
            for bucket in self.kept.values_mut() {
                bucket.retain(|kept| kept.used > since);
            }
            self.kept.retain(|_, bucket| !bucket.is_empty());
            self.len = self.kept.values().map(Vec::len).sum();
        }
        let hash = self.hasher.hash_one((text, style));
        self.kept.entry(hash).or_default().push(Kept {
            text: text.to_owned(),
            style,
            value,
            used: self.tick,
        });
        self.len += 1;
    }

    #[cfg(test)]
    pub fn len(&self) -> usize {
        self.len
    }
}

#[cfg(test)]
#[path = "shapes_test.rs"]
mod tests;
