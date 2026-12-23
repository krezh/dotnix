use super::*;
use crate::report::config_diff::{ConfigChange, ConfigContent};

#[test]
fn drops_versionless_entries_listed_as_files() {
    let config = ConfigDiff {
        changes: vec![ConfigChange {
            status: ChangeStatus::Added,
            path: "~/.config/slumber/config.toml".to_owned(),
            store_name: Some("slumber-config.toml".to_owned()),
            content: ConfigContent::Binary,
        }],
        store_path_only: Vec::new(),
    };
    let change = |name: &str, new: &str| Change {
        status: ChangeStatus::Added,
        name: name.to_owned(),
        old: String::new(),
        new: new.to_owned(),
        size: 0,
    };
    let mut changes = vec![
        change("slumber-config.toml", ""),
        change("slumber-config.toml", "1.0"),
        change("other.toml", ""),
    ];
    remove_config_files(&mut changes, &config);
    let kept = changes
        .iter()
        .map(|change| (change.name.as_str(), change.new.as_str()))
        .collect::<Vec<_>>();
    assert_eq!(kept, [("slumber-config.toml", "1.0"), ("other.toml", "")]);
}
