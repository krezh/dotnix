use std::path::Path;

use super::Settings;

fn settings(text: &str) -> Settings {
    toml::from_str(text).unwrap()
}

#[test]
fn an_empty_command_leaves_downloads_off() {
    assert!(settings("").is_enabled());
    assert!(!settings("command = \"\"").is_enabled());
}

#[test]
fn a_directory_is_named_in_full() {
    assert!(settings("").check().is_ok());
    assert!(settings("directory = \"Downloads\"").check().is_err());
    let named = settings("directory = \"/data\"");
    assert!(named.check().is_ok());
    assert_eq!(named.directory().as_deref(), Some(Path::new("/data")));
}
