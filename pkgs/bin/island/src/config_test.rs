use super::*;

#[test]
fn only_the_sections_that_are_wrong_are_left_out() {
    let (config, mistakes) = sound(
        "[appearance]\nradius = 12\n[bar]\nspacing = 'wide'\n[features.battery]\nlow = 15\ncritical = 5\n\
         [features.disk]\nlow = 5\n[features.idle]\n[features.nothing]\n",
    );
    assert_eq!(config.appearance.radius, 12.0);
    assert_eq!(config.bar, Bar::default());
    assert_eq!(config.features.battery.low, 15);
    assert!(config.features.settings.contains_key("idle"));
    assert!(!config.features.settings.contains_key("disk"));
    assert_eq!(mistakes.len(), 3, "{mistakes:?}");
    for section in ["[bar]", "[features.disk]", "[features.nothing]"] {
        assert!(
            mistakes.iter().any(|mistake| mistake.starts_with(section)),
            "{mistakes:?}"
        );
    }
}

#[test]
fn a_config_that_cannot_be_read_at_all_leaves_the_defaults() {
    let (config, mistakes) = sound("[appearance\nradius = 12");
    assert_eq!(config.appearance.radius, DEFAULT_RADIUS);
    assert_eq!(mistakes.len(), 1);
    let (_, none) = sound("[appearance]\nradius = 12");
    assert!(none.is_empty());
}

#[test]
fn layouts_name_feature_widgets() {
    let bar: Bar = toml::from_str("widgets = [\"notifications\", \"clock\", \"zowie\"]").unwrap();
    assert_eq!(
        bar.widgets,
        vec![Widget("notifications"), Widget("clock"), Widget("zowie")]
    );
}

#[test]
fn over_fullscreen_names_widgets() {
    let bar: Bar = toml::from_str("over_fullscreen = [\"disk\", \"molt\"]").unwrap();
    assert_eq!(bar.over_fullscreen, vec![Widget("disk"), Widget("molt")]);
    assert!(Bar::default().over_fullscreen.is_empty());
    assert!(toml::from_str::<Bar>("over_fullscreen = [\"disc\"]").is_err());
}

#[test]
fn invalid_feature_settings_are_rejected() {
    for raw in [
        "[features.notifications.privacy]\nprivat = true",
        "[features.notificatons.privacy]\nprivate = true",
        "[features.caffeine]\non = true",
        "[features.system.storage]\npartition = ['/']",
        "[features.notifications]\nprivate = true",
        "[features.system]\npartitions = ['/']",
        "[notifications]\nprivate = true",
        "[system]\npartitions = ['/']",
        "[visualizer]\nglow = 0.8",
        "[features.battery]\nnotifi = true",
    ] {
        let result = toml::from_str::<Config>(raw)
            .map_err(|error| error.to_string())
            .and_then(Config::check);
        assert!(result.is_err(), "{raw}");
    }
}

#[test]
fn numbers_out_of_bounds_are_rejected() {
    let parse = |section: &str, setting: &str| {
        toml::from_str::<Config>(&format!("[{section}]\n{setting}"))
            .map_err(|error| error.to_string())
            .and_then(Config::check)
    };
    for (section, name, good, bad) in [
        ("bar", "spacing", "0", "-1"),
        ("appearance", "opacity", "1", "5"),
        ("appearance", "radius", "0", "-5"),
        ("appearance", "power", "0.5", "0"),
        ("appearance", "border", "0", "-1"),
        ("appearance", "shadow", "0", "-1"),
        ("screensaver", "fps", "15", "1"),
        ("screensaver", "speed", "10", "50"),
        ("screensaver", "opacity", "1", "1.1"),
        ("screensaver", "motion_threshold", "0", "-1"),
        ("screensaver", "fade", "0", "-1"),
        ("lock", "blur", "0", "-1"),
        ("lock", "tint", "1", "7"),
        ("lock", "grace", "0", "-1"),
        ("lock.transition", "angle", "360", "361"),
        ("lock.transition", "seconds", "0", "-1"),
        ("lock.transition", "fps", "1", "0"),
        ("lock.transition", "step", "255", "0"),
        ("features.visualizer", "glow", "1", "9"),
        ("features.battery", "critical", "1", "0"),
        ("features.battery", "low", "100", "101"),
        ("features.ai", "refresh_minutes", "60", "99"),
        ("features.ai.sessions", "answer_seconds", "5", "0"),
        ("features.ai.alerts", "high_usage_threshold", "99", "500"),
        ("features.notifications.chime", "volume", "100", "101"),
        ("features.disk", "low_gib", "0", "-3"),
        ("features.idle", "grace", "0", "-1"),
        ("features.notifications", "history_days", "1", "0"),
        ("features.clipboard.history", "max_entries", "1", "0"),
        ("features.clipboard.history", "max_total_mb", "1", "0"),
        ("features.clipboard.history", "max_item_mb", "1", "0"),
        ("features.clock", "sync_seconds", "86400", "86401"),
        ("features.clock.dashboard", "days", "1", "0"),
        ("features.clock.dashboard", "max_events", "1", "0"),
        ("features.network", "latency_target", "'9.9.9.9'", "'x'"),
    ] {
        let allowed = parse(section, &format!("{name} = {good}"));
        assert!(allowed.is_ok(), "[{section}] {name}: {allowed:?}");
        let error = parse(section, &format!("{name} = {bad}")).unwrap_err();
        assert!(error.contains(name), "[{section}] {name}: {error}");
    }
}

#[test]
fn the_defaults_are_within_their_limits() {
    assert!(Config::default().check().is_ok());
}

#[test]
fn unknown_widgets_list_the_known_ones() {
    let error = toml::from_str::<Bar>("widgets = [\"headsett\"]")
        .unwrap_err()
        .to_string();
    assert!(error.contains("unknown widget 'headsett'"), "{error}");
    assert!(error.contains("headset"), "{error}");
    assert!(error.contains("zowie"), "{error}");
}

#[test]
fn battery_settings_are_parsed() {
    let config: Config =
        toml::from_str("[features.battery]\nnotify = false\nlow = 15\ncritical = 5").unwrap();
    assert!(!config.features.battery.notify);
    assert_eq!(config.features.battery.low, 15);
    assert_eq!(config.features.battery.critical, 5);
}

#[test]
fn battery_alerts_need_critical_below_low() {
    let parse = |raw: &str| {
        toml::from_str::<Config>(raw)
            .map_err(|error| error.to_string())
            .and_then(Config::check)
    };
    assert!(parse("[features.battery]\nlow = 25\ncritical = 5").is_ok());
    let error = parse("[features.battery]\nlow = 10\ncritical = 20").unwrap_err();
    assert!(error.contains("critical below low"), "{error}");
    assert!(parse("[features.battery]\nlow = 120").is_err());
}

#[test]
fn log_level_spec_is_validated() {
    let parse = |raw: &str| {
        toml::from_str::<Config>(raw)
            .map_err(|error| error.to_string())
            .and_then(Config::check)
    };
    assert!(parse("[log]\nlevel = \"info,controller=debug\"").is_ok());
    let error = parse("[log]\nlevel = \"loud\"").unwrap_err();
    assert!(error.contains("level = \"loud\""), "{error}");
    assert!(error.contains("'loud' is not a log level"), "{error}");
}

#[test]
fn a_feature_without_settings_has_no_section() {
    let error = features::check_settings("caffeine", &toml::from_str("on = true").unwrap());
    assert_eq!(
        error,
        Err("[features.caffeine]: takes no settings".to_owned())
    );
}

#[test]
fn check_args_accept_positional_or_flag() {
    let s = |items: &[&str]| {
        items
            .iter()
            .map(|item| (*item).to_owned())
            .collect::<Vec<_>>()
    };
    assert_eq!(parse_check_args(&s(&[])).unwrap(), None);
    assert_eq!(
        parse_check_args(&s(&["/tmp/a.toml"])).unwrap(),
        Some(PathBuf::from("/tmp/a.toml"))
    );
    assert_eq!(
        parse_check_args(&s(&["--config", "/tmp/b.toml"])).unwrap(),
        Some(PathBuf::from("/tmp/b.toml"))
    );
    assert_eq!(
        parse_check_args(&s(&["--config=/tmp/c.toml"])).unwrap(),
        Some(PathBuf::from("/tmp/c.toml"))
    );
    assert!(parse_check_args(&s(&["/tmp/a.toml", "/tmp/b.toml"])).is_err());
    assert!(parse_check_args(&s(&["--bogus"])).is_err());
}
