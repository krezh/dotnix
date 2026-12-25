use std::{fs, path::Path};

use super::*;

const MACROS: [&str; 5] = ["error!(", "warn!(", "info!(", "debug!(", "trace!("];

fn logs(path: &Path) -> bool {
    if path.is_dir() {
        return fs::read_dir(path)
            .unwrap()
            .flatten()
            .any(|entry| logs(&entry.path()));
    }
    let name = path.to_string_lossy();
    name.ends_with(".rs")
        && !name.ends_with("_test.rs")
        && fs::read_to_string(path)
            .is_ok_and(|source| MACROS.iter().any(|name| source.contains(name)))
}

#[test]
fn every_part_of_island_that_logs_has_a_name() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let main = fs::read_to_string(root.join("main.rs")).unwrap();
    let missing: Vec<&str> = main
        .lines()
        .filter_map(|line| line.strip_prefix("mod ")?.strip_suffix(';'))
        .filter(|name| *name != "features")
        .filter(|name| logs(&root.join(format!("{name}.rs"))) || logs(&root.join(name)))
        .filter(|name| !OWN.contains(name))
        .collect();
    assert!(missing.is_empty(), "add {missing:?} to OWN");
}

#[test]
fn a_slip_is_named_with_what_was_meant() {
    let text = crate::cli::render(&check("adio").unwrap_err().lines(), false);
    assert!(text.contains("No module adio"), "{text}");
    assert!(text.contains("Did you mean audio?"), "{text}");
}

#[test]
fn paths_and_dependencies_are_known() {
    for name in [
        "audio::pulse",
        "island::launch",
        "tiny_skia",
        "wgpu",
        "feed",
        "instance",
        "registry",
        "which-key",
        "which_key",
        "which-key::panel",
        "which_key::panel",
    ] {
        assert!(check(name).is_ok(), "{name}");
    }
}

#[test]
fn malformed_targets_are_refused() {
    for name in ["audio::[", "audio::", "::audio", "island::", "audio::a b"] {
        assert!(check(name).is_err(), "{name}");
    }
}
