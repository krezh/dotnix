use std::time::Duration;

use crate::features::ai::state::{Freshness, Limit, Provider, Severity, Source, State};
use crate::{
    theme::{BLUE, CRITICAL, GREEN, MAUVE, YELLOW},
    units,
};

const SLIP: f64 = 1e-6;

/// Usage as a percentage, truncated rather than rounded so a limit reads 100% only once it is
/// spent.
pub(in crate::features::ai) fn percent(value: f64) -> String {
    if (0.0..1.0).contains(&value) && value > 0.0 {
        format!("{:.1}%", (value * 10.0 + SLIP).floor() / 10.0)
    } else {
        format!("{:.0}%", (value + SLIP).floor())
    }
}

pub(in crate::features::ai) fn clock(at: i64) -> String {
    use chrono::TimeZone;
    let at = chrono::Local.timestamp_millis_opt(at).single();
    at.map(|at| at.format("%H:%M").to_string())
        .unwrap_or_default()
}

/// A day as `Thu 10 Dec`, in local time.
pub(in crate::features::ai) fn day(at: i64) -> Option<String> {
    use chrono::TimeZone;
    let at = chrono::Local.timestamp_millis_opt(at).single()?;
    Some(at.format("%a %-d %b").to_string())
}

/// What the widget's tooltip says of an account's saved resets, while it has any.
pub(in crate::features::ai) fn saved_resets(provider: &Provider) -> Option<String> {
    let credits = provider
        .credits
        .as_ref()
        .filter(|credits| credits.count > 0)?;
    let mut line = units::plural(credits.count, "saved reset", "saved resets");
    if let Some(day) = credits.expires_at.and_then(day) {
        line.push_str(&format!(" · expires {day}"));
    }
    if credits.next.is_some() {
        line.push_str(" · click the chip in the panel to use it");
    }
    Some(line)
}

/// How much of the limit's window has passed, from 0 to 1, when it says how long its window is.
pub(in crate::features::ai) fn elapsed(limit: &Limit, now: i64) -> Option<f32> {
    let (reset, duration) = (limit.resets_at?, limit.duration_ms?);
    if duration <= 0 {
        return None;
    }
    let start = reset - duration;
    Some(((now - start) as f64 / duration as f64).clamp(0.0, 1.0) as f32)
}

pub(in crate::features::ai) fn countdown(at: i64, now: i64) -> String {
    let minutes = at.saturating_sub(now).max(0).saturating_add(59_999) / 60_000;
    match u64::try_from(minutes).unwrap_or(0) {
        0 => "due now".to_owned(),
        minutes => units::span(minutes * 60),
    }
}

pub(in crate::features::ai) fn ago(at: i64, now: i64) -> String {
    if at <= 0 {
        return "not refreshed yet".to_owned();
    }
    units::ago(now.saturating_sub(at) / 1000)
}

pub(in crate::features::ai) fn color(severity: Severity) -> u32 {
    match severity {
        Severity::Ok => GREEN,
        Severity::High => YELLOW,
        Severity::Exhausted => CRITICAL,
    }
}

pub(in crate::features::ai) fn quota_color(limit: &Limit) -> u32 {
    match (limit.severity, limit.duration_ms) {
        (Severity::Exhausted, _) => CRITICAL,
        (Severity::High, _) => YELLOW,
        (Severity::Ok, Some(duration)) if duration > 86_400_000 => MAUVE,
        _ => BLUE,
    }
}

pub(in crate::features::ai) fn status(severity: Severity) -> &'static str {
    match severity {
        Severity::Ok => "Within quota",
        Severity::High => "High usage",
        Severity::Exhausted => "Quota exhausted",
    }
}

pub(in crate::features::ai) fn glyph(provider: &Provider) -> &'static str {
    let named = |needle: &str| {
        provider
            .name
            .as_bytes()
            .windows(needle.len())
            .any(|window| window.eq_ignore_ascii_case(needle.as_bytes()))
    };
    if provider.source == Source::Claude || named("claude") || named("anthropic") {
        "ai-claude"
    } else if named("openai") || named("codex") || named("chatgpt") {
        "ai-openai"
    } else if provider.source == Source::Agy || named("antigravity") {
        "ai-antigravity"
    } else if named("google") || named("gemini") {
        "ai-google"
    } else if named("github") || named("copilot") {
        "ai-github"
    } else {
        "ai"
    }
}

pub(in crate::features::ai) fn freshness(freshness: Freshness) -> &'static str {
    match freshness {
        Freshness::Cached => "Cached · pending verification",
        Freshness::Fresh => "Fresh",
        Freshness::Stale => "Stale · refresh failed",
    }
}

pub(in crate::features::ai) fn reset(at: Option<i64>, freshness: Freshness, now: i64) -> String {
    match at {
        Some(at) if at <= now && !freshness.is_fresh() => {
            "Reset passed · refresh required".to_owned()
        }
        Some(at) if at <= now => "Reset due now".to_owned(),
        Some(at) if freshness.is_fresh() => format!("Resets in {}", countdown(at, now)),
        Some(at) => format!("Recorded reset in {} · unverified", countdown(at, now)),
        None => "Reset time not reported".to_owned(),
    }
}

pub(in crate::features::ai) fn badge(
    limit: &Limit,
    freshness: Freshness,
    now: i64,
    countdown: bool,
) -> String {
    if !freshness.is_fresh() {
        return format!("{}?", percent(limit.used));
    }
    if countdown && let Some(at) = limit.resets_at {
        return self::countdown(at, now);
    }
    percent(limit.used)
}

pub(in crate::features::ai) fn next_countdown_ms(at: i64, now: i64) -> Option<u64> {
    let left = u64::try_from(at - now).ok().filter(|&left| left > 0)?;
    let minutes = left.div_ceil(60_000);
    let threshold = if minutes < 1440 {
        (minutes - 1) * 60_000
    } else {
        (minutes / 60 * 60 - 1) * 60_000
    };
    Some(left - threshold)
}

pub(in crate::features::ai) fn next_ago_ms(at: i64, now: i64) -> Option<u64> {
    if at <= 0 {
        return None;
    }
    let elapsed = Duration::from_millis(u64::try_from(now.saturating_sub(at)).unwrap_or(0));
    u64::try_from(units::next_change(units::Label::Ago, elapsed).as_millis()).ok()
}

pub(in crate::features::ai) fn usage_next_change(
    sources: &[Source],
    state: &State,
    now: i64,
) -> Option<Duration> {
    state
        .providers
        .iter()
        .filter(|provider| !provider.is_empty() && sources.contains(&provider.source))
        .flat_map(|provider| {
            let ago = next_ago_ms(provider.fetched_at, now);
            let credits = provider
                .credits
                .as_ref()
                .and_then(|credits| credits.expires_at)
                .and_then(|at| next_countdown_ms(at, now));
            let limits = provider.limits.iter().flat_map(move |limit| {
                [limit.resets_at, limit.exhausts_at]
                    .into_iter()
                    .flatten()
                    .filter_map(move |at| next_countdown_ms(at, now))
            });
            ago.into_iter().chain(credits).chain(limits)
        })
        .min()
        .map(Duration::from_millis)
}

#[cfg(test)]
#[path = "format_test.rs"]
mod tests;
