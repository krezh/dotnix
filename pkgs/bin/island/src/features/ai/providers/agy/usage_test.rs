use serde_json::json;

use super::*;
use crate::features::ai::{
    providers::usage::model::Tracker,
    settings::Settings,
    state::{Severity, State},
};

fn usage_payload(groups: Value) -> Value {
    json!({
        "conversation_id": "",
        "status": "SUCCESS",
        "command": {
            "name": "usage",
            "data": {
                "groups": groups,
            },
        },
    })
}

#[test]
fn parses_groups_buckets_and_exhausted_state() {
    let payload = usage_payload(json!([
        {
            "name": "Gemini Models",
            "buckets": [
                {
                    "id": "gemini-weekly",
                    "name": "Weekly Limit Remaining",
                    "window": "weekly",
                    "remaining_fraction": 0.25,
                    "reset_time": "2026-12-25T09:27:41Z",
                },
                {
                    "id": "gemini-5h",
                    "name": "Five Hour Limit Remaining",
                    "window": "5h",
                    "remaining_fraction": 0.0,
                    "reset_time": "2026-12-21T13:50:53Z",
                },
            ],
        },
        {
            "name": "Claude and GPT models",
            "buckets": [
                {
                    "id": "3p-weekly",
                    "name": "Weekly Limit Remaining",
                    "window": "weekly",
                    "remaining_fraction": 1,
                },
                {
                    "id": "3p-5h",
                    "name": "Five Hour Limit Remaining",
                    "window": "5h",
                    "remaining_fraction": 0.9,
                },
            ],
        },
    ]));

    let parsed = parse(&payload, "user@example.test", 1234).unwrap();
    assert!(parsed.issues.is_empty());
    assert_eq!(parsed.providers.len(), 1);

    let provider = &parsed.providers[0];
    assert_eq!(provider.source, Source::Agy);
    assert_eq!(provider.provider_id, "google-antigravity");
    assert_eq!(provider.name, "Google Antigravity");
    assert_eq!(provider.account, "user@example.test");
    assert_eq!(provider.fetched_at, 1234);
    assert_eq!(provider.limits.len(), 4);

    let weekly = &provider.limits[0];
    assert_eq!(weekly.id, "gemini-weekly");
    assert_eq!(weekly.label, "Gemini · Weekly");
    assert!((weekly.used - 75.0).abs() < 1e-6);
    assert!((weekly.remaining - 25.0).abs() < 1e-6);
    assert_eq!(weekly.duration_ms, Some(7 * DAY_MS));
    assert_eq!(weekly.resets_at, timestamp(&json!("2026-12-25T09:27:41Z")));
    assert_eq!(weekly.severity, Severity::Ok);

    let five_hour = &provider.limits[1];
    assert_eq!(five_hour.id, "gemini-5h");
    assert_eq!(five_hour.label, "Gemini · 5 Hour");
    assert!((five_hour.used - 100.0).abs() < 1e-6);
    assert_eq!(five_hour.remaining, 0.0);
    assert_eq!(five_hour.duration_ms, Some(5 * HOUR_MS));
    assert_eq!(five_hour.severity, Severity::Exhausted);

    assert_eq!(provider.limits[2].id, "3p-weekly");
    assert_eq!(provider.limits[2].label, "Claude & GPT · Weekly");
    assert_eq!(provider.limits[2].used, 0.0);
    assert_eq!(provider.limits[2].resets_at, None);

    assert_eq!(provider.limits[3].id, "3p-5h");
    assert_eq!(provider.limits[3].label, "Claude & GPT · 5 Hour");
    assert!((provider.limits[3].used - 10.0).abs() < 1e-6);
}

#[test]
fn skips_buckets_without_remaining_fraction() {
    let partial = usage_payload(json!([
        {
            "name": "Gemini Models",
            "buckets": [
                {"id": "missing", "name": "Missing", "window": "weekly"},
                {"id": "null-value", "name": "Null", "remaining_fraction": null},
                {"id": "gemini-5h", "name": "Five Hour Limit Remaining", "window": "5h", "remaining_fraction": 0.5},
            ],
        },
    ]));
    let parsed = parse(&partial, "", 1000).unwrap();
    assert_eq!(parsed.providers.len(), 1);
    assert_eq!(parsed.providers[0].limits.len(), 1);
    assert_eq!(parsed.providers[0].limits[0].id, "gemini-5h");

    let empty = usage_payload(json!([
        {
            "name": "Gemini Models",
            "buckets": [
                {"id": "count-only", "name": "Requests", "window": "daily"},
            ],
        },
    ]));
    let parsed = parse(&empty, "", 1000).unwrap();
    assert!(parsed.providers.is_empty());
    assert!(parsed.issues.is_empty());
}

#[test]
fn rejects_invalid_envelopes_status_and_amounts() {
    assert!(parse(&json!({}), "", 1000).is_err());
    assert!(parse(&json!([]), "", 1000).is_err());
    assert!(
        parse(
            &json!({"status": "ERROR", "error": "not signed in"}),
            "",
            1000
        )
        .unwrap_err()
        .contains("not signed in")
    );
    assert!(
        parse(
            &json!({"status": "ERROR", "error": {"message": "quota unavailable"}}),
            "",
            1000
        )
        .unwrap_err()
        .contains("quota unavailable")
    );
    assert!(
        parse(&json!({"status": "FAILED"}), "", 1000)
            .unwrap_err()
            .contains("FAILED")
    );
    assert!(parse(&usage_payload(json!({})), "", 1000).is_err());

    for bad_fraction in [json!(1.2), json!("0.5")] {
        let payload = usage_payload(json!([
            {
                "name": "Gemini Models",
                "buckets": [{"id": "bad", "window": "5h", "remaining_fraction": bad_fraction}],
            },
        ]));
        assert!(parse(&payload, "", 1000).is_err());
    }
}

#[test]
fn disabled_limits_filters_agy_buckets() {
    let settings: Settings = toml::from_str(
        r#"
        [alerts]
        pace_alerts = false
        [agy]
        disabled_limits = ["3p-weekly", "3p-5h"]
    "#,
    )
    .unwrap();
    let payload = usage_payload(json!([
        {
            "name": "Gemini Models",
            "buckets": [{"id": "gemini-weekly", "window": "weekly", "remaining_fraction": 0.8}],
        },
        {
            "name": "Claude and GPT models",
            "buckets": [
                {"id": "3p-weekly", "window": "weekly", "remaining_fraction": 0.0},
                {"id": "3p-5h", "window": "5h", "remaining_fraction": 0.0},
            ],
        },
    ]));
    let mut tracker = Tracker::default();
    let mut state = State::default();
    let notices = tracker.apply(
        &mut state,
        Source::Agy,
        Ok(parse(&payload, "user@example.test", 1000).unwrap()),
        &settings,
    );
    assert!(notices.is_empty());
    assert!(state.worst().is_none());
    let ids: Vec<_> = state.providers[0]
        .limits
        .iter()
        .map(|limit| limit.id.as_str())
        .collect();
    assert_eq!(ids, ["gemini-weekly"]);
}

#[test]
fn parses_login_status_output() {
    assert_eq!(
        parse_login_status("Signed in as user@example.test (Google OAuth).\n"),
        Some("user@example.test".to_owned())
    );
    assert_eq!(parse_login_status("Not signed in.\n"), None);
    assert_eq!(parse_login_status(""), None);
}
