use super::Settings;
use crate::features::parse_settings;

#[test]
fn partitions_are_hidden_or_picked() {
    let mounts = ["/", "/boot", "/home", "/mnt/data"];
    let shown = |raw: &str| {
        parse_settings::<Settings>(&toml::from_str(raw).unwrap())
            .unwrap()
            .storage
            .shown_partitions(&mounts, |mount| *mount)
            .into_iter()
            .copied()
            .collect::<Vec<_>>()
    };
    assert_eq!(shown(""), ["/", "/home", "/mnt/data"]);
    assert_eq!(
        shown("[storage]\npartitions = ['/home', '/', '/gone']"),
        ["/home", "/"]
    );
    assert_eq!(shown("[storage]\nhidden_partitions = []"), mounts);
}
