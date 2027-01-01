use super::{EFFORTS, MODELS, Settings};
use crate::features::ai::providers::agy::settings::AgyPermissionMode;
use crate::features::ai::state::Source;

fn check(settings: &toml::Value) -> Result<(), String> {
    crate::features::check_settings("ai", settings)
}

#[test]
fn a_chat_starts_with_a_known_model_and_an_effort_it_has() {
    let chat = Settings::default().chat;
    assert_eq!(MODELS[chat.model].alias, "haiku");
    assert_eq!(EFFORTS[chat.effort].1, "low");
    let of = |raw: &str| check(&toml::from_str(raw).unwrap());
    assert_eq!(of("[chat]\nmodel = 'opus'\neffort = 'max'"), Ok(()));
    let error = of("[chat]\nmodel = 'hal'").unwrap_err();
    assert!(error.contains("pick one of"), "{error}");
    assert!(of("[chat]\neffort = 'some'").is_err());
    let error = of("[chat]\nmodel = 'carbon'\neffort = 'max'").unwrap_err();
    assert!(error.contains("not supported"), "{error}");
}

#[test]
fn a_source_is_listed_once() {
    let twice = toml::from_str("sources = ['claude', 'claude']").unwrap();
    let error = check(&twice).unwrap_err();
    assert!(error.contains("twice"), "{error}");
}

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

    assert_eq!(settings.codex.command, "codex");
    assert!(settings.codex.disabled_limits.is_empty());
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

        [codex]
        command = "/run/current-system/sw/bin/codex"
        disabled_limits = ["five_hour"]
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
    assert!(settings.is_limit_disabled(Source::Claude, "five_hour"));
    assert!(!settings.is_limit_disabled(Source::Claude, "seven_day"));
    assert_eq!(settings.agy.command, "/run/current-system/sw/bin/agy");
    assert_eq!(
        settings.agy.permissions.mode,
        AgyPermissionMode::ProceedInSandbox
    );
    assert_eq!(settings.agy.permissions.allow, ["read_url(*)"]);
    assert_eq!(settings.agy.permissions.ask, ["command(git push)"]);
    assert!(settings.is_limit_disabled(Source::Agy, "3p-weekly"));
    assert_eq!(settings.codex.command, "/run/current-system/sw/bin/codex");
    assert!(settings.is_limit_disabled(Source::Codex, "five_hour"));
    assert!(!settings.is_limit_disabled(Source::Codex, "seven_day"));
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
        r#"[codex]
command = " ""#,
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
