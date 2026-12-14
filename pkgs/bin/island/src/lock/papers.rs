//! The wallpapers behind the glass: the one showing, and those coming over it as awww brings them.

use std::time::Instant;

use super::transition::Transition;
use crate::gpu::Reveal;

struct Paper {
    picture: wgpu::TextureView,
    /// Since when it has been coming; `None` once it is all there.
    since: Option<Instant>,
}

pub struct Papers {
    transition: Transition,
    stack: Vec<Paper>,
    /// One of awww's is among them, rather than the screen as it was.
    pub real: bool,
}

impl Papers {
    pub fn new(transition: Transition) -> Self {
        Self {
            transition,
            stack: Vec::new(),
            real: false,
        }
    }

    /// Shows the screen as it was until awww's wallpaper has been read.
    pub fn stand_in(&mut self, picture: wgpu::TextureView) {
        self.stack = vec![Paper {
            picture,
            since: None,
        }];
    }

    /// The first is simply there; each after it comes as awww brings it.
    pub fn push(&mut self, picture: wgpu::TextureView, now: Instant) {
        let first = !std::mem::replace(&mut self.real, true);
        if first {
            self.stack.clear();
        }
        self.stack.push(Paper {
            picture,
            since: (!first).then_some(now),
        });
    }

    /// Drops those another has wholly covered.
    pub fn advance(&mut self, now: Instant) {
        let transition = self.transition;
        for paper in &mut self.stack {
            paper.since = paper.since.filter(|since| {
                transition.reveal(now.saturating_duration_since(*since)) != Reveal::WHOLE
            });
        }
        if let Some(newest) = self.stack.iter().rposition(|paper| paper.since.is_none()) {
            self.stack.drain(..newest);
        }
    }

    pub fn coming(&self) -> bool {
        self.stack.iter().any(|paper| paper.since.is_some())
    }

    /// Lowest first.
    pub fn shown(&self, now: Instant) -> Vec<(wgpu::TextureView, Reveal)> {
        self.stack
            .iter()
            .map(|paper| {
                let reveal = paper.since.map_or(Reveal::WHOLE, |since| {
                    self.transition.reveal(now.saturating_duration_since(since))
                });
                (paper.picture.clone(), reveal)
            })
            .collect()
    }
}
