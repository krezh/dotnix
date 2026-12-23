use std::{collections::HashMap, sync::Arc};

use chrono::{Local, TimeZone, Timelike};

use super::{forecast, format, history::SAME_WINDOW_MS};
use crate::features::ai::{
    mascot::Feeling,
    providers::claude::hook::Reading,
    settings::Settings,
    state::{Freshness, Issue, Limit, Provider, Severity, Source, SourceReport, State},
};
use crate::{time, units::plural};

const LIVE_FOR_MS: i64 = 30 * 60 * 1000;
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

#[derive(Debug, PartialEq)]
pub(in crate::features::ai) struct Notice {
    /// What it is about, so a later notice about the same takes its place.
    pub(in crate::features::ai) key: String,
    /// Who it is from, as the notification names it.
    pub(in crate::features::ai) app: &'static str,
    pub(in crate::features::ai) title: String,
    pub(in crate::features::ai) body: String,
    pub(in crate::features::ai) critical: bool,
    pub(in crate::features::ai) feeling: Feeling,
}

#[derive(Default)]
pub(in crate::features::ai) struct Tracker {
    previous: HashMap<(Source, String, String), Severity>,
    previous_credits: HashMap<(Source, String), u64>,
}

/// The local hour of a time, which the forecast counts nights by.
fn local_hour(at: i64) -> u32 {
    Local
        .timestamp_millis_opt(at)
        .single()
        .map_or(12, |time| time.hour())
}

/// `readings` are the window's earlier readings, which the forecast reads the recent pace from.
fn project(limit: &mut Limit, measured_at: i64, readings: &[(i64, f64)], settings: &Settings) {
    if limit.used >= 100.0 {
        limit.severity = Severity::Exhausted;
    } else if limit.used >= settings.alerts.high_usage_threshold {
        limit.severity = limit.severity.max(Severity::High);
    }
    let seen = (limit.severity != Severity::Exhausted)
        .then(|| forecast::forecast(limit, readings, measured_at, local_hour))
        .flatten();
    limit.expected = seen.as_ref().map(|seen| seen.expected);
    limit.exhausts_at = seen.and_then(|seen| seen.exhausts_at);
    if settings.alerts.pace_alerts && limit.exhausts_at.is_some() {
        limit.severity = limit.severity.max(Severity::High);
    }
}

fn subject(provider: &Provider) -> String {
    let account = if provider.account.is_empty() {
        String::new()
    } else {
        format!(" · {}", provider.account)
    };
    format!("{} · {}{account}", provider.source.name(), provider.name)
}

fn notice(provider: &Provider, limit: &Limit, before: Severity) -> Option<Notice> {
    let subject = format!("{} · {}", subject(provider), limit.label);
    let (title, body, critical, feeling) = match limit.severity {
        Severity::Exhausted => (
            format!("{subject} exhausted"),
            "Quota exhausted; see AI usage for the reset time.".to_owned(),
            true,
            Feeling::Asleep,
        ),
        _ if before == Severity::Exhausted => (
            format!("{subject} available again"),
            format!("{} used", format::percent(limit.used)),
            false,
            Feeling::Happy,
        ),
        Severity::High => (
            format!("{subject} running high"),
            if limit.exhausts_at.is_some() {
                "On pace to run out before the quota resets.".to_owned()
            } else {
                format!("{} used", format::percent(limit.used))
            },
            false,
            Feeling::Tired,
        ),
        Severity::Ok => return None,
    };
    Some(Notice {
        key: format!("quota {subject}"),
        app: "Island AI",
        title,
        body,
        critical,
        feeling,
    })
}
fn credit_notice(provider: &Provider, count: u64, before: u64) -> Option<Notice> {
    let added = count.checked_sub(before)?;
    if added == 0 {
        return None;
    }
    let subject = subject(provider);
    let title = if added == 1 {
        format!("{subject} · Reset token added")
    } else {
        format!("{subject} · {added} reset tokens added")
    };
    Some(Notice {
        key: format!("credits {subject}"),
        app: "Island AI",
        title,
        body: format!("{} available", plural(count, "reset token", "reset tokens")),
        critical: false,
        feeling: Feeling::Happy,
    })
}

impl Tracker {
    /// Drops what the settings no longer ask for, without waiting for the next reading.
    pub(in crate::features::ai) fn keep_wanted(&mut self, state: &mut State, settings: &Settings) {
        let wanted = |source: &Source| settings.sources.contains(source);
        let providers = Arc::make_mut(&mut state.providers);
        providers.retain(|provider| wanted(&provider.source));
        for provider in providers {
            let (source, id) = (provider.source, &provider.provider_id);
            provider
                .limits
                .retain(|limit| !settings.is_limit_disabled(source, id, &limit.id));
        }
        Arc::make_mut(&mut state.issues).retain(|issue| wanted(&issue.source));
        self.previous.retain(|(source, _, _), _| wanted(source));
        self.previous_credits
            .retain(|(source, _), _| wanted(source));
    }

    pub(in crate::features::ai) fn restore_claude(
        &mut self,
        state: &mut State,
        identity: Option<&str>,
        snapshot: Option<Provider>,
        settings: &Settings,
    ) {
        Arc::make_mut(&mut state.providers).retain(|provider| {
            provider.source != Source::Claude || Some(provider.id.as_str()) == identity
        });
        self.previous.retain(|(source, id, _), _| {
            *source != Source::Claude || Some(id.as_str()) == identity
        });
        self.previous_credits
            .retain(|(source, id), _| *source != Source::Claude || Some(id.as_str()) == identity);
        if state
            .providers
            .iter()
            .any(|provider| provider.source == Source::Claude)
        {
            return;
        }
        if let Some(mut provider) = snapshot.filter(|provider| {
            provider.source == Source::Claude && Some(provider.id.as_str()) == identity
        }) {
            provider.freshness = Freshness::Cached;
            for limit in &mut provider.limits {
                limit.exhausts_at = None;
            }
            self.apply(
                state,
                Source::Claude,
                Ok(SourceReport {
                    providers: vec![provider],
                    issues: Vec::new(),
                }),
                settings,
            );
        }
    }

    pub(in crate::features::ai) fn apply(
        &mut self,
        state: &mut State,
        source: Source,
        result: Result<SourceReport, String>,
        settings: &Settings,
    ) -> Vec<Notice> {
        let now = time::now_ms();
        let issues = Arc::make_mut(&mut state.issues);
        issues.retain(|issue| issue.source != source);
        let mut report = match result {
            Ok(report) => report,
            Err(message) => {
                for provider in Arc::make_mut(&mut state.providers)
                    .iter_mut()
                    .filter(|provider| provider.source == source)
                {
                    provider.freshness = Freshness::Stale;
                    for limit in &mut provider.limits {
                        limit.live_at = limit.live_at.filter(|at| now - at < LIVE_FOR_MS);
                    }
                }
                issues.push(Issue {
                    source,
                    account: String::new(),
                    message,
                });
                return Vec::new();
            }
        };
        for previous in state
            .providers
            .iter()
            .filter(|provider| provider.source == source)
        {
            if !previous.account.is_empty()
                && !report
                    .providers
                    .iter()
                    .any(|provider| provider.id == previous.id)
                && report
                    .issues
                    .iter()
                    .any(|issue| issue.account == previous.account)
            {
                let mut stale = previous.clone();
                stale.freshness = Freshness::Stale;
                report.providers.push(stale);
            }
        }
        let mut notices = Vec::new();
        let mut next = HashMap::new();
        let mut next_credits = HashMap::new();
        for provider in &mut report.providers {
            provider.limits.retain(|limit| {
                !settings.is_limit_disabled(source, &provider.provider_id, &limit.id)
            });
            let (freshness, fetched_at) = (provider.freshness, provider.fetched_at);
            for limit in &mut provider.limits {
                if limit.live_at.is_none() && !freshness.is_fresh() {
                    continue;
                }
                let readings = state
                    .windows
                    .iter()
                    .find(|window| window.provider == provider.id && window.limit == limit.id)
                    .map_or(&[][..], |window| &window.samples[..]);
                let read_at = limit.live_at.unwrap_or(fetched_at);
                project(limit, read_at, readings, settings);
            }
            for limit in &provider.limits {
                let key = (source, provider.id.clone(), limit.id.clone());
                let freshness = provider.freshness_of(limit);
                if settings.alerts.notifications
                    && freshness.is_fresh()
                    && let Some(before) = self
                        .previous
                        .get(&key)
                        .filter(|before| **before != limit.severity)
                    && let Some(notice) = notice(provider, limit, *before)
                {
                    notices.push(notice);
                }
                if freshness != Freshness::Cached {
                    next.insert(key, limit.severity);
                }
            }
            let credit_key = (source, provider.id.clone());
            let count = provider.credits.as_ref().map_or(0, |credits| credits.count);
            if settings.alerts.notifications
                && provider.freshness.is_fresh()
                && let Some(notice) = self
                    .previous_credits
                    .get(&credit_key)
                    .and_then(|&before| credit_notice(provider, count, before))
            {
                notices.push(notice);
            }
            if provider.freshness != Freshness::Cached {
                next_credits.insert(credit_key, count);
            }
        }
        self.previous
            .retain(|(kept_source, _, _), _| *kept_source != source);
        self.previous.extend(next);
        self.previous_credits
            .retain(|(kept_source, _), _| *kept_source != source);
        self.previous_credits.extend(next_credits);
        let providers = Arc::make_mut(&mut state.providers);
        providers.retain(|provider| provider.source != source);
        providers.extend(report.providers);
        issues.extend(report.issues);
        providers.sort_by(|left, right| {
            right
                .severity()
                .cmp(&left.severity())
                .then_with(|| {
                    let used = |provider: &Provider| {
                        provider
                            .limits
                            .iter()
                            .map(|limit| limit.used)
                            .fold(0.0, f64::max)
                    };
                    used(right).total_cmp(&used(left))
                })
                .then_with(|| left.name.cmp(&right.name))
                .then_with(|| left.account.cmp(&right.account))
        });
        notices
    }
}

#[cfg(test)]
#[path = "model_test.rs"]
mod tests;
