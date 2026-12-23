use std::os::unix::fs::symlink;

use super::*;

#[test]
fn only_the_roots_of_ended_processes_are_released() {
    let directory = env::temp_dir().join(format!("molt-roots-{}", std::process::id()));
    fs::create_dir_all(&directory).unwrap();
    for name in [
        "reviewed-nixos-10-1",
        "reviewed-home-manager-10-2",
        "reviewed-nixos-20-1",
        "other-nixos-10-1",
    ] {
        symlink("/nix/store", directory.join(name)).unwrap();
    }
    fs::write(directory.join("reviewed-nixos-10-3"), "").unwrap();
    release_abandoned_in(&directory, |owner| owner == 20);
    let mut left: Vec<String> = fs::read_dir(&directory)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    left.sort();
    fs::remove_dir_all(&directory).unwrap();
    assert_eq!(
        left,
        [
            "other-nixos-10-1",
            "reviewed-nixos-10-3",
            "reviewed-nixos-20-1"
        ]
    );
}

#[test]
fn a_root_names_its_owner() {
    assert_eq!(gc_root_owner("reviewed-home-manager-42-7"), Some(42));
    assert_eq!(gc_root_owner("reviewed-42-7"), None);
    assert_eq!(gc_root_owner("reviewed-nixos-x-7"), None);
}
