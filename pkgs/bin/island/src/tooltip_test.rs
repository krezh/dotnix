use std::{fs, path::Path};

use super::{Row, Tooltip};
use crate::theme::{BLUE, GREEN};

#[test]
fn only_rows_after_others_stand_apart() {
    let row = || Row::new("Battery", GREEN, "80%");
    let first = Tooltip::named("Mouse").apart([row(), row()]);
    assert!(first.groups()[0].rows().iter().all(|row| !row.is_apart()));
    let later = Tooltip::named("Mouse").row(row()).apart([row(), row()]);
    let apart: Vec<bool> = later.groups()[0].rows().iter().map(Row::is_apart).collect();
    assert_eq!(apart, [false, true, false]);
}

#[test]
fn an_empty_figure_takes_no_room() {
    assert!(Row::new("5h", BLUE, "42%").quiet("").end().is_none());
}

#[test]
fn a_name_or_a_row_makes_a_tooltip() {
    assert!(Tooltip::named("").is_empty());
    assert!(Tooltip::reading(Vec::new()).is_empty());
    assert!(!Tooltip::named("Back").is_empty());
    assert!(!Tooltip::fact(Row::new("Uptime", GREEN, "3d")).is_empty());
}

fn sources(dir: &Path, found: &mut Vec<String>) {
    for entry in fs::read_dir(dir).unwrap().flatten() {
        let path = entry.path();
        if path.is_dir() {
            sources(&path, found);
        } else if path.extension().is_some_and(|extension| extension == "rs") {
            found.push(path.to_string_lossy().into_owned());
        }
    }
}

/// What stands between the parentheses `source` starts inside of.
fn arguments(source: &str) -> &str {
    let mut depth = 1;
    for (at, letter) in source.char_indices() {
        match letter {
            '(' => depth += 1,
            ')' => depth -= 1,
            _ => {}
        }
        if depth == 0 {
            return &source[..at];
        }
    }
    source
}

/// A name that joins facts is a row, a note or a pill written as a sentence.
#[test]
fn names_hold_no_facts() {
    let mut files = Vec::new();
    sources(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("src"),
        &mut files,
    );
    let call = ["Tooltip::", "named("].concat();
    let mut checked = 0;
    for path in files {
        let source = fs::read_to_string(&path).unwrap();
        for rest in source.split(&call).skip(1) {
            let name = arguments(rest);
            checked += 1;
            for joint in [" · ", ": ", " — ", "\\n"] {
                assert!(
                    !name.contains(joint),
                    "{path} names a tooltip {name}; give each fact a row, a note or a pill"
                );
            }
        }
    }
    assert!(checked > 20);
}
