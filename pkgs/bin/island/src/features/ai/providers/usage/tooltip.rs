use super::{format, overview};
use crate::{
    features::ai::state::{Limit, Provider, Source, State},
    theme::{CRITICAL, GREEN, YELLOW},
    tooltip::{MeterGroup, MeterRow, Tooltip},
};

fn row(provider: &Provider, limit: &Limit, now: i64) -> MeterRow {
    let freshness = provider.freshness_of(limit);
    let label = overview::short_label(&limit.label, &provider.limits);
    let detail = if freshness.is_fresh() {
        format::reset(limit.resets_at, freshness, now)
    } else if limit.resets_at.is_some_and(|at| at <= now) {
        "Reset unverified".to_owned()
    } else {
        "Last reported".to_owned()
    };
    MeterRow {
        label: match label.as_str() {
            "5 Hour" => "5h".into(),
            "7 Day" => "Weekly".into(),
            _ => label.into(),
        },
        percent: limit.used.clamp(0.0, 100.0) as u8,
        value: format::percent(limit.used).into(),
        color: overview::bar_color(limit, freshness.is_fresh()),
        detail: detail.into(),
    }
}

pub(in crate::features::ai) fn usage(sources: &[Source], state: &State, now: i64) -> Tooltip {
    if sources.is_empty() {
        return Tooltip::text("AI usage · disabled");
    }
    let mut groups = Vec::new();
    let mut oldest = None;
    let mut all_fresh = true;
    for &source in sources {
        let providers: Vec<_> = state
            .providers
            .iter()
            .filter(|p| p.source == source && !p.is_empty())
            .collect();
        for provider in &providers {
            let brand = provider.brand();
            let title = if providers.len() > 1 && !provider.account.is_empty() {
                format!("{} · {}", brand.brand, provider.account).into()
            } else {
                brand.brand.into()
            };
            let mut notes = Vec::new();
            if provider.freshness.is_fresh() {
                oldest = Some(
                    provider
                        .fetched_at
                        .min(oldest.unwrap_or(provider.fetched_at)),
                );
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
            let info = source.info();
            groups.push(MeterGroup {
                icon: info.logo.to_path_buf(),
                color: info.color,
                title: info.brand.into(),
                rows: Vec::new(),
                notes: vec![(issue.message.as_str().into(), CRITICAL)],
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
    let footer = oldest
        .filter(|&at| all_fresh && at > 0)
        .map(|at| format!("Updated {}", format::ago(at, now)).into());
    Tooltip::Meters {
        groups: groups.into(),
        footer,
    }
}
