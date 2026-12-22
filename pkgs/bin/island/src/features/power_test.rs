use std::{fs, path::Path};

use super::{Charge, charge};
use crate::testing::scratch;

fn supply(root: &Path, name: &str, files: &[(&str, &str)]) {
    let dir = root.join(name);
    fs::create_dir_all(&dir).unwrap();
    for (file, text) in files {
        fs::write(dir.join(file), format!("{text}\n")).unwrap();
    }
}

#[test]
fn no_battery_of_its_own_reads_as_none() {
    let root = scratch("power-none");
    supply(&root, "AC", &[("type", "Mains"), ("online", "1")]);
    supply(
        &root,
        "hidpp_battery_0",
        &[("type", "Battery"), ("scope", "Device"), ("capacity", "40")],
    );
    assert_eq!(charge(&root), None);
}

#[test]
fn its_batteries_read_as_one() {
    let root = scratch("power-two");
    supply(
        &root,
        "BAT0",
        &[
            ("type", "Battery"),
            ("capacity", "30"),
            ("status", "Discharging"),
        ],
    );
    supply(
        &root,
        "BAT1",
        &[
            ("type", "Battery"),
            ("capacity", "10"),
            ("status", "Discharging"),
        ],
    );
    assert_eq!(
        charge(&root),
        Some(Charge {
            level: 20,
            charging: false
        })
    );
}

#[test]
fn charging_or_full_counts_as_charging() {
    let root = scratch("power-full");
    supply(
        &root,
        "BAT0",
        &[("type", "Battery"), ("capacity", "100"), ("status", "Full")],
    );
    assert_eq!(
        charge(&root),
        Some(Charge {
            level: 100,
            charging: true
        })
    );
}
