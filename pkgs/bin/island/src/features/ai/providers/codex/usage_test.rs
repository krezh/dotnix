use serde_json::json;

use super::*;
use crate::features::ai::{
    providers::usage::model::Tracker,
    settings::Settings,
    state::{Severity, State},
};

fn chatgpt_account(email: &str, plan: &str) -> Value {
    json!({
        "account": {
            "type": "chatgpt",
            "email": email,
            "planType": plan,
        },
        "userId": "user-123",
        "requiresOpenaiAuth": true,
    })
}

#[test]
fn parses_primary_secondary_scoped_buckets_and_reset_credits() {
    let account = chatgpt_account("user@example.test", "pro");
    let limits = json!({
        "accountId": "acct-42",
        "rateLimits": {
            "limitId": "codex",
            "planType": "pro",
            "primary": {
                "usedPercent": 42,
                "windowDurationMins": 300,
                "resetsAt": 1700003600,
            },
            "secondary": {
                "usedPercent": 100,
                "windowDurationMins": 10080,
                "resetsAt": 1700500000,
            },
        },
        "rateLimitsByLimitId": {
            "codex_spark": {
                "limitId": "codex_spark",
                "limitName": "GPT-5.3-Codex-Spark",
                "planType": "pro",
                "primary": {
                    "usedPercent": 15,
                    "windowDurationMins": 300,
                    "resetsAt": 1700003600,
                },
            },
            "codex": {
                "limitId": "codex",
                "planType": "pro",
                "primary": {
                    "usedPercent": 42,
                    "windowDurationMins": 300,
                    "resetsAt": 1700003600,
                },
                "secondary": {
                    "usedPercent": 100,
                    "windowDurationMins": 10080,
                    "resetsAt": 1700500000,
                },
            },
        },
        "rateLimitResetCredits": {
            "availableCount": 2,
            "credits": [
                {
                    "id": "c-2",
                    "status": "available",
                    "resetType": "codexRateLimits",
                    "grantedAt": 1700000000,
                    "expiresAt": 1702000000,
                },
                {
                    "id": "c-1",
                    "status": "available",
                    "resetType": "codexRateLimits",
                    "grantedAt": 1700000000,
                    "expiresAt": 1701000000,
                },
                {
                    "id": "c-used",
                    "status": "redeemed",
                    "resetType": "codexRateLimits",
                    "grantedAt": 1700000000,
                    "expiresAt": 1700500000,
                },
            ],
        },
    });

    let parsed = parse(&account, &limits, 1234).unwrap();
    assert!(parsed.issues.is_empty());
    assert_eq!(parsed.providers.len(), 1);

    let provider = &parsed.providers[0];
    assert_eq!(provider.source, Source::Codex);
    assert_eq!(provider.provider_id, "openai-codex");
    assert_eq!(provider.name, "OpenAI Codex");
    assert_eq!(provider.account, "user@example.test");
    assert_eq!(provider.plan, "pro");
    assert_eq!(provider.fetched_at, 1234);
    assert_eq!(provider.limits.len(), 3);

    let five_hour = &provider.limits[0];
    assert_eq!(five_hour.id, "five_hour");
    assert_eq!(five_hour.label, "5 Hour");
    assert!((five_hour.used - 42.0).abs() < 1e-6);
    assert!((five_hour.remaining - 58.0).abs() < 1e-6);
    assert_eq!(five_hour.duration_ms, Some(300 * MINUTE_MS));
    assert_eq!(five_hour.resets_at, Some(1_700_003_600_000));
    assert_eq!(five_hour.severity, Severity::Ok);

    let weekly = &provider.limits[1];
    assert_eq!(weekly.id, "seven_day");
    assert_eq!(weekly.label, "Weekly");
    assert!((weekly.used - 100.0).abs() < 1e-6);
    assert_eq!(weekly.remaining, 0.0);
    assert_eq!(weekly.duration_ms, Some(WEEK_MINS * MINUTE_MS));
    assert_eq!(weekly.severity, Severity::Exhausted);

    let spark = &provider.limits[2];
    assert_eq!(spark.id, "codex_spark:five_hour");
    assert_eq!(spark.label, "GPT-5.3-Codex-Spark · 5 Hour");
    assert!((spark.used - 15.0).abs() < 1e-6);

    let credits = provider.credits.as_ref().unwrap();
    assert_eq!(credits.count, 2);
    assert_eq!(credits.expires_at, Some(1_701_000_000_000));
    assert!(credits.next.is_none());
}

#[test]
fn falls_back_to_single_rate_limits_snapshot() {
    let account = chatgpt_account("user@example.test", "plus");
    let limits = json!({
        "rateLimits": {
            "primary": {
                "usedPercent": 20,
                "windowDurationMins": 300,
            },
        },
        "rateLimitsByLimitId": null,
    });
    let parsed = parse(&account, &limits, 5000).unwrap();
    assert_eq!(parsed.providers.len(), 1);
    assert_eq!(parsed.providers[0].limits.len(), 1);
    assert_eq!(parsed.providers[0].limits[0].id, "five_hour");
    assert_eq!(parsed.providers[0].plan, "plus");
}

#[test]
fn omits_non_chatgpt_accounts_and_empty_snapshots() {
    let api_key = json!({
        "account": { "type": "apiKey" },
        "requiresOpenaiAuth": true,
    });
    let limits = json!({
        "rateLimits": {
            "primary": { "usedPercent": 10, "windowDurationMins": 300 },
        },
    });
    let parsed = parse(&api_key, &limits, 1000).unwrap();
    assert!(parsed.providers.is_empty());
    assert!(parsed.issues.is_empty());

    let chatgpt = chatgpt_account("user@example.test", "free");
    let empty_limits = json!({
        "rateLimits": {
            "primary": null,
            "secondary": null,
        },
    });
    let parsed = parse(&chatgpt, &empty_limits, 1000).unwrap();
    assert!(parsed.providers.is_empty());
    assert!(parsed.issues.is_empty());
}

#[test]
fn rejects_invalid_payloads_and_classifies_rpc_errors() {
    let account = chatgpt_account("user@example.test", "pro");
    assert!(parse(&account, &json!({}), 1000).is_err());
    assert!(parse(&account, &json!([]), 1000).is_err());
    assert!(
        parse(
            &account,
            &json!({"rateLimits": {"primary": {"usedPercent": -5}}}),
            1000,
        )
        .is_err()
    );

    assert!(
        rpc_error("GET https://chatgpt.com/backend-api/wham/usage failed: 401 Unauthorized; content-type=text/plain; body={...}")
            .contains("expired or was rejected")
    );
    assert!(rpc_error("HTTP 429 Too Many Requests").contains("rate limited"));
    assert_eq!(
        rpc_error("network timeout; content-type=text/plain; body=junk"),
        "network timeout"
    );
}

#[test]
fn disabled_limits_filters_codex_windows() {
    let settings: Settings = toml::from_str(
        r#"
        [alerts]
        pace_alerts = false
        [codex]
        disabled_limits = ["five_hour"]
    "#,
    )
    .unwrap();
    let account = chatgpt_account("user@example.test", "pro");
    let limits = json!({
        "accountId": "acct-1",
        "rateLimits": {
            "primary": { "usedPercent": 100, "windowDurationMins": 300 },
            "secondary": { "usedPercent": 30, "windowDurationMins": 10080 },
        },
    });
    let mut tracker = Tracker::default();
    let mut state = State::default();
    let notices = tracker.apply(
        &mut state,
        Source::Codex,
        Ok(parse(&account, &limits, 1000).unwrap()),
        &settings,
    );
    assert!(notices.is_empty());
    assert!(state.worst().is_none());
    let ids: Vec<_> = state.providers[0]
        .limits
        .iter()
        .map(|limit| limit.id.as_str())
        .collect();
    assert_eq!(ids, ["seven_day"]);
}
