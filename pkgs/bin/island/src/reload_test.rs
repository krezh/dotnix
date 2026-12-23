use std::fs;

use super::*;

/// A config file of its own, gone once dropped.
struct File(PathBuf);

impl File {
    fn new(name: &str, raw: &str) -> Self {
        let path =
            std::env::temp_dir().join(format!("island-reload-{name}-{}.toml", std::process::id()));
        fs::write(&path, raw).unwrap();
        Self(path)
    }

    fn source(&self) -> Source {
        Source {
            path: Some(self.0.clone()),
            ..Source::default()
        }
    }
}

impl Drop for File {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

fn config(raw: &str) -> Config {
    toml::from_str(raw).unwrap()
}

fn loaded(raw: &str) -> Loaded {
    Loaded {
        source: Source::default(),
        config: config(raw),
    }
}

#[test]
fn flags_stay_over_a_config_read_again() {
    let file = File::new("flags", "[appearance]\nradius = 10\nopacity = 0.5");
    let source = Source {
        radius: Some(20.0),
        icon_theme: Some("Papirus".to_owned()),
        ..file.source()
    };
    source.load().unwrap();
    fs::write(&file.0, "[appearance]\nradius = 12\nopacity = 0.7").unwrap();
    let appearance = source.load().unwrap().appearance;
    assert_eq!(appearance.radius, 20.0);
    assert_eq!(appearance.icon_theme, "Papirus");
    assert_eq!(appearance.opacity, 0.7, "no flag, so the file's");
}

#[test]
fn a_config_that_is_wrong_names_its_file() {
    let file = File::new("wrong", "[features.battery]\nlow = 5\ncritical = 10");
    let error = file.source().load().unwrap_err();
    assert!(error.contains("island-reload-wrong"), "{error}");
    assert!(error.contains("critical below low"), "{error}");
}

#[test]
fn starting_goes_without_what_is_wrong_and_keeps_the_flags() {
    let file = File::new(
        "salvaged",
        "[appearance]\nradius = 10\nopacity = 0.5\n[features.battery]\nlow = 5\ncritical = 10",
    );
    let source = Source {
        radius: Some(20.0),
        ..file.source()
    };
    let (config, mistakes) = source.salvage();
    assert_eq!(config.appearance.radius, 20.0);
    assert_eq!(config.appearance.opacity, 0.5);
    assert_eq!(mistakes.len(), 1);
    fs::write(&file.0, "[appearance]\nopacity = 0.7").unwrap();
    assert!(source.salvage().1.is_empty());
}

#[test]
fn only_features_whose_settings_changed_are_named() {
    let loaded = loaded(
        "[bar]\nspacing = 4\n[features.disk]\nlow_gib = 5\n[features.clock]\n[features.idle]",
    );
    let changed = loaded.changed_features(&config(
        "[bar]\nspacing = 9\n[features.visualizer]\nglow = 0\n[features.battery]\nlow = 30\n\
         [features.disk]\nlow_gib = 6\n[features.ai]\n[features.idle]",
    ));
    assert_eq!(changed, ["ai", "clock", "disk"]);
}

#[test]
fn the_log_level_changes_only_when_the_config_does() {
    let mut loaded = loaded("[log]\nlevel = 'debug'");
    assert_eq!(
        loaded.new_log_level(&config("[log]\nlevel = 'debug'")),
        None,
        "one set by hand stays"
    );
    assert_eq!(loaded.new_log_level(&config("")), Some("info"));
    loaded.source.logs_from_env = true;
    assert_eq!(loaded.new_log_level(&config("")), None);
}
