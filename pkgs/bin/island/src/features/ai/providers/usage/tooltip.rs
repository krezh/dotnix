use super::{format, overview};
use crate::{
    features::ai::state::{Limit, Provider, Severity, Source, State},
    theme::{ACCENT, CRITICAL, GREEN, OVERLAY2, YELLOW},
    tooltip::{Row, Tooltip},
};

/// What a limit is called where there is little room.
pub(super) fn window(limit: &Limit, limits: &[Limit]) -> String {
    let label = overview::short_label(&limit.label, limits);
    match label.as_str() {
        "5 Hour" => "5h".to_owned(),
        "7 Day" => "Weekly".to_owned(),
        _ => label,
    }
}

fn row(provider: &Provider, limit: &Limit, now: i64) -> Row {
    let freshness = provider.freshness_of(limit);
    let color = match limit.severity {
        _ if !freshness.is_fresh() => OVERLAY2,
        // It runs out before it resets, at this pace.
        Severity::Ok if limit.exhausts_at.is_some() => YELLOW,
        severity => format::color(severity),
    };
    Row::meter(
        window(limit, &provider.limits),
        color,
        format::percent(limit.used),
        limit.used.clamp(0.0, 100.0) as u8,
    )
    .quiet(format::reset(limit.resets_at, freshness, now))
}

/// An account's limits; `several` of one provider are told apart by whose they are.
fn account(provider: &Provider, several: bool, now: i64) -> Tooltip {
    let brand = provider.brand();
    let mut tip = Tooltip::named(brand.brand).glyph(Some(brand.logo.as_path()), brand.color);
    if !provider.freshness.is_fresh() {
        tip = tip.pill(format::freshness(provider.freshness), YELLOW);
    } else if let Some(saved) = format::saved_resets(provider) {
        tip = tip.pill(saved, GREEN);
    }
    let age = format::ago(provider.fetched_at, now);
    tip.note(if several && !provider.account.is_empty() {
        format!("{} · {age}", provider.account)
    } else {
        age
    })
    .rows(
        provider
            .limits
            .iter()
            .map(|limit| row(provider, limit, now)),
    )
}

fn nothing(sources: &[Source], state: &State) -> Tooltip {
    let (stands, color) = if sources.is_empty() {
        ("Disabled", OVERLAY2)
    } else if state.refreshing {
        ("Refreshing…", ACCENT)
    } else if !state.issues.is_empty() {
        ("Unavailable", CRITICAL)
    } else if state.attempted_at.is_none() {
        ("Not refreshed yet", OVERLAY2)
    } else {
        ("No usage data", OVERLAY2)
    };
    let source = sources.first().copied().unwrap_or(Source::Claude);
    Tooltip::named("AI usage")
        .glyph(Some(source.info().logo.as_path()), OVERLAY2)
        .pill(stands, color)
}

pub(in crate::features::ai) fn usage(sources: &[Source], state: &State, now: i64) -> Tooltip {
    let mut accounts = Vec::new();
    for &source in sources {
        let providers: Vec<_> = state
            .providers
            .iter()
            .filter(|provider| provider.source == source && !provider.is_empty())
            .collect();
        let several = providers.len() > 1;
        let (theirs, others): (Vec<_>, Vec<_>) = state
            .issues
            .iter()
            .filter(|issue| issue.source == source)
            .partition(|issue| {
                providers.iter().any(|provider| {
                    provider.account == issue.account || (issue.account.is_empty() && !several)
                })
            });
        let problem = |message: &str| Row::new("Error", CRITICAL, message.to_owned());
        accounts.extend(providers.iter().map(|provider| {
            let issues = theirs.iter().filter(|issue| {
                provider.account == issue.account || (issue.account.is_empty() && !several)
            });
            account(provider, several, now).rows(issues.map(|issue| problem(&issue.message)))
        }));
        accounts.extend(others.iter().map(|issue| {
            let info = source.info();
            Tooltip::named(info.brand)
                .glyph(Some(info.logo.as_path()), info.color)
                .pill("Unavailable", CRITICAL)
                .row(problem(&issue.message))
        }));
    }
    accounts
        .into_iter()
        .reduce(Tooltip::and)
        .unwrap_or_else(|| nothing(sources, state))
}

#[cfg(test)]
#[path = "tooltip_test.rs"]
mod tests;
