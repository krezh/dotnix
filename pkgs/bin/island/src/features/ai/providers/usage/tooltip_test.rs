use super::*;
use crate::{
    features::ai::state::{Credits, Freshness, Severity},
    theme::{BLUE, OVERLAY2, YELLOW},
};

const NOW: i64 = 10_000_000;

fn provider(source: Source, used: f64) -> Provider {
    Provider {
        source,
        id: source.name().into(),
        provider_id: source.name().into(),
        name: source.name().into(),
        account: String::new(),
        plan: String::new(),
        limits: vec![Limit {
            id: "five_hour".into(),
            label: "5 Hour".into(),
            used,
            remaining: 100.0 - used,
            resets_at: Some(NOW + 42 * 60_000),
            duration_ms: Some(18_000_000),
            severity: Severity::Ok,
            exhausts_at: None,
            expected: None,
            live_at: None,
        }],
        credits: None,
        fetched_at: NOW,
        freshness: Freshness::Fresh,
    }
}

#[test]
fn fresh_groups_follow_source_order_and_share_the_oldest_update() {
    let mut claude = provider(Source::Claude, 86.8);
    claude.limits[0].severity = Severity::High;
    claude.fetched_at -= 120_000;
    claude.credits = Some(Credits {
        count: 1,
        expires_at: None,
        next: None,
    });
    let state = State {
        providers: vec![provider(Source::Codex, 41.0), claude].into(),
        ..State::default()
    };
    let Tooltip::Meters { groups, footer } = usage(&Source::ALL, &state, NOW) else {
        panic!()
    };
    assert_eq!(groups[0].title, "Claude");
    assert_eq!(groups[1].title, "Codex");
    let row = &groups[0].rows[0];
    assert_eq!(row.label, "5h");
    assert_eq!(row.value, "86%");
    assert_eq!(row.detail_label, "Resets in");
    assert_eq!(row.detail, "42m");
    assert_eq!(row.color, YELLOW);
    assert_eq!(groups[0].notes[0].0, "1 saved reset");
    assert_eq!(footer.as_deref(), Some("Updated 2m ago"));
}

#[test]
fn a_live_limit_stays_current_beside_an_unverified_reset() {
    let mut claude = provider(Source::Claude, 41.0);
    claude.freshness = Freshness::Stale;
    let mut weekly = claude.limits[0].clone();
    weekly.label = "7 Day".into();
    weekly.resets_at = Some(NOW - 1);
    claude.limits[0].live_at = Some(NOW);
    claude.limits.push(weekly);
    let state = State {
        providers: vec![claude].into(),
        ..State::default()
    };
    let Tooltip::Meters { groups, footer } = usage(&Source::ALL, &state, NOW) else {
        panic!()
    };
    assert!(footer.is_none());
    let rows = &groups[0].rows;
    assert_eq!(rows[0].color, BLUE);
    assert_eq!(rows[0].detail, "42m");
    assert!(rows[1].detail_label.is_empty());
    assert_eq!(rows[1].color, OVERLAY2);
    assert_eq!(rows[1].detail, "Reset unverified");
    assert!(groups[0].notes[0].0.contains("refresh failed"));
}
