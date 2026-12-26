use super::hook::Reading;
use crate::features::ai::{
    providers::usage::history::SAME_WINDOW_MS,
    state::{Severity, Source, SourceReport, State},
};
use std::collections::HashMap;

const MOST_SESSIONS: usize = 64;

/// A status line reading as its bar shows it: rounded, so a window it shows as full is used up
/// here as well.
fn live_used(reading: &Reading) -> f64 {
    let used = reading.used.clamp(0.0, 100.0);
    if used.round() >= 100.0 { 100.0 } else { used }
}

fn same_window(heard: Option<i64>, known: Option<i64>) -> Option<bool> {
    Some((heard? - known?).abs() < SAME_WINDOW_MS)
}

/// Claude's numbers as Claude Code's status line reads them, laid over the usage API's last
/// reading, which names the account and its other limits. Nothing while there is no such reading
/// yet, or more than one Claude account to choose between. A reading whose reset has passed is
/// from before it, as the status line repeats its last one until Claude Code asks again, so it is
/// left out; so is one lower than what is known of the same window, as only an idle session still
/// has it.
pub(in crate::features::ai) fn status_line(
    state: &State,
    readings: &[Reading],
    now: i64,
) -> Option<SourceReport> {
    let mut claude = state
        .providers
        .iter()
        .filter(|provider| provider.source == Source::Claude);
    let known = claude.next()?;
    let readings: Vec<&Reading> = readings
        .iter()
        .filter(|reading| reading.resets_at.is_none_or(|at| at > now))
        .collect();
    if claude.next().is_some() || readings.is_empty() {
        return None;
    }
    let mut provider = known.clone();
    let mut moved = false;
    for reading in readings {
        let Some(limit) = provider
            .limits
            .iter_mut()
            .find(|limit| limit.id == reading.id)
        else {
            continue;
        };
        let used = live_used(reading);
        if same_window(reading.resets_at, limit.resets_at) == Some(true) && limit.used - used > 1.0
        {
            continue;
        }
        moved = true;
        limit.live_at = Some(now);
        limit.used = used;
        limit.remaining = 100.0 - limit.used;
        if reading.resets_at.is_some() {
            limit.resets_at = reading.resets_at;
        }
        limit.severity = if limit.used >= 100.0 {
            Severity::Exhausted
        } else {
            Severity::Ok
        };
        limit.exhausts_at = None;
    }
    if !moved {
        return None;
    }
    let verified = provider
        .limits
        .iter()
        .all(|limit| provider.freshness_of(limit).is_fresh());
    let issues = state
        .issues
        .iter()
        .filter(|issue| !verified && issue.source == Source::Claude)
        .cloned()
        .collect();
    Some(SourceReport {
        providers: vec![provider],
        issues,
    })
}

pub(in crate::features::ai) fn news(
    said: &mut HashMap<String, Vec<Reading>>,
    session: String,
    readings: Vec<Reading>,
) -> Vec<Reading> {
    if said.len() >= MOST_SESSIONS && !said.contains_key(&session) {
        said.clear();
    }
    let before = said.insert(session, readings.clone()).unwrap_or_default();
    readings
        .into_iter()
        .filter(|reading| !before.contains(reading))
        .collect()
}

/// Keeps the status line's reading of a window over the usage API's when both are of the same
/// window and the API is at most a point higher, as it rounds up where the status line does not.
pub(in crate::features::ai) fn keep_live(report: &mut SourceReport, live: &[Reading]) {
    for limit in report
        .providers
        .iter_mut()
        .flat_map(|provider| &mut provider.limits)
    {
        let Some(reading) = live.iter().find(|reading| reading.id == limit.id) else {
            continue;
        };
        let same_window = same_window(reading.resets_at, limit.resets_at).unwrap_or(true);
        let used = live_used(reading);
        if same_window && limit.used > used && limit.used - used <= 1.0 {
            limit.used = used;
            limit.remaining = 100.0 - used;
            limit.severity = Severity::Ok;
        }
    }
}

/// The latest reset of a Claude limit that has passed, after which its reading is out of date.
pub(in crate::features::ai) fn passed_reset(state: &State, now: i64) -> Option<i64> {
    state
        .providers
        .iter()
        .filter(|provider| provider.source == Source::Claude)
        .flat_map(|provider| &provider.limits)
        .filter_map(|limit| limit.resets_at)
        .filter(|at| *at <= now)
        .max()
}
