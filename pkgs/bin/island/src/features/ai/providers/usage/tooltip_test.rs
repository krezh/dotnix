use super::*;
use crate::{
    features::ai::state::{Credits, Freshness},
    theme::YELLOW,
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
    let tooltip = usage(&Source::ALL, &state, NOW);
    let [claude, codex] = tooltip.groups() else {
        panic!("expected two accounts")
    };
    assert_eq!((claude.name(), claude.aside()), ("Claude", "2m ago"));
    assert_eq!((codex.name(), codex.aside()), ("Codex", "just now"));
    let row = &claude.rows()[0];
    assert_eq!((row.label(), row.value()), ("5h", "86%"));
    assert_eq!(row.percent(), Some(86));
    assert_eq!(end(row), "resets in 42m");
    assert_eq!(row.color(), YELLOW);
    assert_eq!(claude.pills()[0].text, "1 saved reset");
    assert!(codex.pills().is_empty());
}

fn end(row: &Row) -> &str {
    row.end().map_or("", |figure| figure.text())
}

#[test]
fn what_has_no_data_still_says_why() {
    let state = State::default();
    let tooltip = usage(&Source::ALL, &state, NOW);
    assert_eq!(tooltip.groups()[0].pills()[0].text, "Not refreshed yet");
    assert_eq!(
        usage(&[], &state, NOW).groups()[0].pills()[0].text,
        "Disabled"
    );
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
    let tooltip = usage(&Source::ALL, &state, NOW);
    let group = &tooltip.groups()[0];
    let rows = group.rows();
    assert_eq!(rows[0].color(), GREEN);
    assert_eq!(end(&rows[0]), "resets in 42m");
    assert_eq!(rows[1].color(), OVERLAY2);
    assert_eq!(end(&rows[1]), "reset unverified");
    assert_eq!(group.pills()[0].text, "Refresh failed");
}
