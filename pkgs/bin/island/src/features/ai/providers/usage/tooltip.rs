use super::{format, overview};
use crate::{
    features::ai::state::{Limit, Provider, Source, State},
    theme::{CRITICAL, GREEN, YELLOW},
    tooltip::{MeterGroup, MeterRow, Tooltip},
};

fn row(provider: &Provider, limit: &Limit, now: i64) -> MeterRow {
    let freshness = provider.freshness_of(limit);
    let label = overview::short_label(&limit.label, &provider.limits);
    let (detail_label, detail) = format::reset(limit.resets_at, freshness, now);
    MeterRow {
        label: match label.as_str() {
            "5 Hour" => "5h".into(),
            "7 Day" => "Weekly".into(),
            _ => label.into(),
        },
        percent: limit.used.clamp(0.0, 100.0) as u8,
        value: format::percent(limit.used).into(),
        color: overview::bar_color(limit, freshness.is_fresh()),
        detail_label: detail_label.into(),
        detail: detail.into(),
    }
}

pub(in crate::features::ai) fn usage(sources: &[Source], state: &State, now: i64) -> Tooltip {
    if sources.is_empty() {
        return Tooltip::text("AI usage · disabled");
    }
    let mut groups = Vec::new();
    let mut oldest = i64::MAX;
    let mut all_fresh = true;
    for &source in sources {
        let providers: Vec<_> = state
            .providers
            .iter()
            .filter(|p| p.source == source && !p.is_empty())
            .collect();
        let start = groups.len();
        for provider in &providers {
            let brand = provider.brand();
            let title = if providers.len() > 1 && !provider.account.is_empty() {
                format!("{} · {}", brand.brand, provider.account).into()
            } else {
                brand.brand.into()
            };
            let mut notes = Vec::new();
            if provider.freshness.is_fresh() {
                oldest = oldest.min(provider.fetched_at);
                if let Some(saved) = format::saved_resets(provider) {
                    notes.push((saved.into(), GREEN));
                }
            } else {
                all_fresh = false;
                let status = format::freshness(provider.freshness);
                let age = format::ago(provider.fetched_at, now);
                notes.push((format!("{status} · {age}").into(), YELLOW));
            }
            groups.push(MeterGroup {
                icon: brand.logo.to_path_buf(),
                color: brand.color,
                title,
                rows: provider
                    .limits
                    .iter()
                    .map(|limit| row(provider, limit, now))
                    .collect(),
                notes,
            });
        }
        for issue in state.issues.iter().filter(|issue| issue.source == source) {
            all_fresh = false;
            let note = (issue.message.as_str().into(), CRITICAL);
            if let Some(index) = providers.iter().position(|p| {
                p.account == issue.account || (issue.account.is_empty() && providers.len() == 1)
            }) {
                groups[start + index].notes.push(note);
                continue;
            }
            let info = source.info();
            groups.push(MeterGroup {
                icon: info.logo.to_path_buf(),
                color: info.color,
                title: info.brand.into(),
                rows: Vec::new(),
                notes: vec![note],
            });
        }
    }
    if groups.is_empty() {
        return Tooltip::text(if state.refreshing {
            "AI usage · refreshing…"
        } else if !state.issues.is_empty() {
            "AI usage · unavailable"
        } else if state.attempted_at.is_none() {
            "AI usage · not refreshed yet"
        } else {
            "AI usage · no usage data"
        });
    }
    let footer =
        (all_fresh && oldest > 0).then(|| format!("Updated {}", format::ago(oldest, now)).into());
    Tooltip::Meters {
        groups: groups.into(),
        footer,
    }
}

#[cfg(test)]
#[path = "tooltip_test.rs"]
mod tests;
