use super::{AgyPermissionMode, Settings, check};
use crate::features::ai::state::Source;

#[test]
fn defaults_keep_read_only_web_permissions() {
    let settings = Settings::default();
    assert_eq!(settings.claude.command, "claude");
    assert_eq!(
        settings.claude.permissions.tools,
        ["WebSearch", "WebFetch", "AskUserQuestion"]
    );
    assert_eq!(settings.claude.permissions.allow, ["WebSearch", "WebFetch"]);
    assert!(settings.claude.permissions.deny.is_empty());

    assert_eq!(settings.agy.command, "agy");
    assert_eq!(
        settings.agy.permissions.mode,
        AgyPermissionMode::RequestReview
    );
    assert_eq!(settings.agy.permissions.allow, ["read_url(*)"]);
    assert!(settings.agy.permissions.ask.is_empty());
    assert_eq!(
        settings.agy.permissions.deny,
        [
            "command(*)",
            "write_file(*)",
            "read_file(*)",
            "mcp(*)",
            "execute_url(*)",
            "download_url(*)",
        ]
    );

    assert_eq!(settings.omp.command, "omp");
    assert!(settings.omp.disabled_limits.is_empty());
}

#[test]
fn partial_provider_overrides_keep_other_defaults() {
    let value: toml::Value = toml::from_str(
        r#"
        [claude]
        disabled_limits = ["five_hour"]
        [claude.permissions]
        deny = ["Bash(rm *)"]

        [agy]
        command = "/run/current-system/sw/bin/agy"
        disabled_limits = ["3p-weekly"]
        [agy.permissions]
        mode = "proceed-in-sandbox"
        ask = ["command(git push)"]

        [omp.disabled_limits]
        google-antigravity = ["3p-weekly:weekly"]
        "#,
    )
    .unwrap();
    check(&value).unwrap();
    let settings: Settings = value.try_into().unwrap();
    assert_eq!(
        settings.claude.permissions.tools,
        ["WebSearch", "WebFetch", "AskUserQuestion"]
    );
    assert_eq!(settings.claude.permissions.deny, ["Bash(rm *)"]);
    assert!(settings.is_limit_disabled(Source::Claude, "anthropic", "five_hour"));
    assert!(!settings.is_limit_disabled(Source::Claude, "anthropic", "seven_day"));
    assert_eq!(settings.agy.command, "/run/current-system/sw/bin/agy");
    assert_eq!(
        settings.agy.permissions.mode,
        AgyPermissionMode::ProceedInSandbox
    );
    assert_eq!(settings.agy.permissions.allow, ["read_url(*)"]);
    assert_eq!(settings.agy.permissions.ask, ["command(git push)"]);
    assert!(settings.is_limit_disabled(Source::Agy, "google-antigravity", "3p-weekly"));
    assert!(settings.is_limit_disabled(Source::Omp, "google-antigravity", "3p-weekly:weekly"));
    assert!(!settings.is_limit_disabled(Source::Omp, "anthropic", "3p-weekly:weekly"));
}

#[test]
fn rejects_invalid_agy_mode_empty_commands_and_empty_permission_entries() {
    let bad_mode: toml::Value = toml::from_str(
        r#"
        [agy.permissions]
        mode = "yolo"
        "#,
    )
    .unwrap();
    assert!(check(&bad_mode).is_err());

    for table in [
        r#"[claude]
command = " ""#,
        r#"[agy]
command = """#,
        r#"[omp]
command = "  ""#,
        r#"[claude.permissions]
tools = [""]"#,
        r#"[claude.permissions]
allow = ["   "]"#,
        r#"[claude.permissions]
deny = [""]"#,
        r#"[agy.permissions]
allow = [""]"#,
        r#"[agy.permissions]
ask = [" "]"#,
        r#"[agy.permissions]
deny = [""]"#,
    ] {
        let value: toml::Value = toml::from_str(table).unwrap();
        let error = check(&value).unwrap_err();
        assert!(error.contains("must not be empty"), "{error}");
    }
}
