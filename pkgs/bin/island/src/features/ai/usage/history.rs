use std::sync::Arc;

use crate::features::ai::state::State;

pub(in crate::features::ai) const SAME_WINDOW_MS: i64 = 60_000;
const SAME_EVERY: i64 = 5 * 60_000;

/// How much of one limit's current window was used, as each refresh saw it.
#[derive(Clone, Debug, PartialEq)]
pub struct Window {
    pub(in crate::features::ai) provider: String,
    pub(in crate::features::ai) limit: String,
    pub(in crate::features::ai) start: i64,
    pub(in crate::features::ai) duration: i64,
    /// When, and how much was used then, oldest first.
    pub(in crate::features::ai) samples: Vec<(i64, f64)>,
}

/// Adds what the latest refresh saw to each limit's window; a limit that started a new window
/// starts its samples over. Gives the windows it changed, to keep.
pub(in crate::features::ai) fn record(state: &mut State) -> Vec<Window> {
    let mut windows = state.windows.as_ref().clone();
    let mut changed = Vec::new();
    for provider in state.providers.iter() {
        for limit in provider
            .limits
            .iter()
            .filter(|limit| provider.freshness_of(limit).is_fresh())
        {
            let (Some(reset), Some(duration)) = (limit.resets_at, limit.duration_ms) else {
                continue;
            };
            if duration <= 0 {
                continue;
            }
            let start = reset - duration;
            let sample = (provider.read_at(limit), limit.used);
            match windows
                .iter_mut()
                .find(|window| window.provider == provider.id && window.limit == limit.id)
            {
                Some(window) if (window.start - start).abs() < SAME_WINDOW_MS => {
                    if window.samples.last().is_none_or(|last| {
                        last.0 < sample.0 && (last.1 != sample.1 || sample.0 - last.0 >= SAME_EVERY)
                    }) {
                        window.samples.push(sample);
                        changed.push(window.clone());
                    }
                }
                Some(window) => {
                    window.start = start;
                    window.duration = duration;
                    window.samples = vec![sample];
                    changed.push(window.clone());
                }
                None => {
                    let window = Window {
                        provider: provider.id.clone(),
                        limit: limit.id.clone(),
                        start,
                        duration,
                        samples: vec![sample],
                    };
                    changed.push(window.clone());
                    windows.push(window);
                }
            }
        }
    }
    if !changed.is_empty() {
        state.windows = Arc::new(windows);
    }
    changed
}
