use std::{fs, path::PathBuf};

use super::{MIGRATIONS, keep_to, load_from, save_to, windows_from};
use crate::{
    db,
    features::ai::{
        providers::usage::history::Window,
        state::{Credits, Freshness, Limit, Provider, Severity, Source},
    },
    testing,
};
use rusqlite::{Connection, params};

fn database() -> Connection {
    db::memory(MIGRATIONS)
}

fn window(start: i64, samples: Vec<(i64, f64)>) -> Window {
    Window {
        provider: "claude:account-a:org-a".to_owned(),
        limit: "five_hour".to_owned(),
        start,
        duration: 1_000,
        samples,
    }
}

#[test]
fn samples_come_back_as_the_window_they_were_kept_in() {
    let db = database();
    let mut kept = window(10_000, vec![(10_100, 5.0)]);
    keep_to(&db, &kept).unwrap();
    kept.samples.push((10_400, 12.5));
    keep_to(&db, &kept).unwrap();
    assert_eq!(windows_from(&db, 10_500).unwrap(), vec![kept]);
}

#[test]
fn a_new_window_lets_go_of_the_last_and_ended_ones_are_not_loaded() {
    let db = database();
    keep_to(&db, &window(10_000, vec![(10_100, 5.0)])).unwrap();
    let next = window(11_000, vec![(11_050, 1.0)]);
    keep_to(&db, &next).unwrap();
    assert_eq!(windows_from(&db, 11_100).unwrap(), vec![next]);
    assert_eq!(windows_from(&db, 12_000).unwrap(), Vec::new());
}

#[test]
fn the_same_window_read_twice_keeps_its_samples() {
    use crate::features::ai::{providers::usage::history::record, state::State};
    use std::sync::Arc;

    let mut state = State::default();
    for (at, off) in [(1_000, 0), (301_000, 155), (302_000, 0), (601_000, 0)] {
        let mut seen = provider("account");
        seen.freshness = Freshness::Fresh;
        seen.fetched_at = at;
        seen.limits.truncate(1);
        seen.limits[0].duration_ms = Some(18_000_000);
        seen.limits[0].resets_at = Some(20_000_000 + off);
        state.providers = Arc::new(vec![seen]);
        record(&mut state);
    }
    assert_eq!(state.windows[0].samples.len(), 3);
}

fn provider(identity: &str) -> Provider {
    Provider {
        source: Source::Claude,
        id: identity.to_owned(),
        provider_id: "claude".to_owned(),
        name: "Claude Code".to_owned(),
        account: "account@example.com".to_owned(),
        plan: "Max".to_owned(),
        limits: vec![Limit {
            id: "five_hour".to_owned(),
            label: "Session".to_owned(),
            used: 37.5,
            remaining: 62.5,
            resets_at: Some(1_800_018_000_000),
            duration_ms: Some(18_000_000),
            severity: Severity::Ok,
            exhausts_at: None,
            expected: None,
            live_at: None,
        }],
        credits: Some(Credits {
            count: 20,
            expires_at: Some(1_800_086_400_000),
            next: None,
        }),
        fetched_at: 1_800_000_000_000,
        freshness: Freshness::Fresh,
    }
}

fn cached(mut provider: Provider) -> Provider {
    provider.freshness = Freshness::Cached;
    for limit in &mut provider.limits {
        limit.exhausts_at = None;
    }
    provider
}

fn scratch() -> PathBuf {
    testing::scratch("ai-cache").join("usage.db")
}

#[test]
fn snapshots_survive_reopening_without_changing_source_values() {
    let path = scratch();
    let original = provider("claude:account-a:org-a");
    {
        let db = Connection::open(&path).unwrap();
        db.execute_batch(MIGRATIONS[0]).unwrap();
        save_to(&db, &original).unwrap();
    }
    {
        let db = Connection::open(&path).unwrap();
        assert_eq!(
            load_from(&db, &original.id).unwrap(),
            Some(cached(original))
        );
    }
    fs::remove_dir_all(path.parent().unwrap()).unwrap();
}

#[test]
fn accounts_and_organizations_have_distinct_snapshots_and_misses() {
    let db = database();
    let first = provider("claude:account-a:org-a");
    let mut other_account = provider("claude:account-b:org-a");
    other_account.account = "other@example.com".to_owned();
    other_account.limits[0].used = 81.0;
    other_account.limits[0].remaining = 19.0;
    let mut other_org = provider("claude:account-a:org-b");
    other_org.fetched_at += 1_000;
    for snapshot in [&first, &other_account, &other_org] {
        save_to(&db, snapshot).unwrap();
    }
    for snapshot in [first, other_account, other_org] {
        assert_eq!(
            load_from(&db, &snapshot.id).unwrap(),
            Some(cached(snapshot))
        );
    }
    assert_eq!(load_from(&db, "claude:account-b:org-b").unwrap(), None);
    assert_eq!(load_from(&db, "claude:account-a").unwrap(), None);
}

#[test]
fn only_fresh_claude_snapshots_can_replace_last_known_good() {
    let db = database();
    let original = provider("claude:account-a:org-a");
    save_to(&db, &original).unwrap();
    for freshness in [Freshness::Cached, Freshness::Stale] {
        let mut incoming = original.clone();
        incoming.freshness = freshness;
        incoming.limits[0].used = 99.0;
        incoming.fetched_at += 10_000;
        save_to(&db, &incoming).unwrap();
        assert_eq!(
            load_from(&db, &original.id).unwrap(),
            Some(cached(original.clone()))
        );
        incoming.id = "absent".to_owned();
        save_to(&db, &incoming).unwrap();
        assert_eq!(load_from(&db, "absent").unwrap(), None);
    }
    let mut incoming = original.clone();
    incoming.source = Source::Agy;
    save_to(&db, &incoming).unwrap();
    assert_eq!(
        load_from(&db, &original.id).unwrap(),
        Some(cached(original.clone()))
    );
    incoming.source = Source::Claude;
    incoming.limits[0].used = 42.0;
    incoming.limits[0].remaining = 58.0;
    incoming.fetched_at += 20_000;
    save_to(&db, &incoming).unwrap();
    assert_eq!(
        load_from(&db, &incoming.id).unwrap(),
        Some(cached(incoming))
    );
}

#[test]
fn loading_clears_exhaustion_projections() {
    let db = database();
    let mut original = provider("claude:account-a:org-a");
    original.limits[0].exhausts_at = Some(original.fetched_at + 60_000);
    save_to(&db, &original).unwrap();
    assert_eq!(
        load_from(&db, &original.id).unwrap(),
        Some(cached(original))
    );
}

#[test]
fn invalid_snapshots_are_errors_not_cross_account_results() {
    let db = database();
    let key = "claude:account-a:org-a";
    let mut wrong_source = provider(key);
    wrong_source.source = Source::Agy;
    for snapshot in [
        serde_json::to_string(&provider("claude:account-b:org-a")).unwrap(),
        serde_json::to_string(&wrong_source).unwrap(),
        "not json".to_owned(),
    ] {
        db.execute(
            "INSERT OR REPLACE INTO ai_usage (identity, snapshot) VALUES (?1, ?2)",
            params![key, snapshot],
        )
        .unwrap();
        assert!(load_from(&db, key).is_err());
    }
}
