use std::os::unix::fs::symlink;

use super::*;

#[test]
fn running_generation_matches_the_active_closure_not_the_newest() {
    let root = std::env::temp_dir().join(format!("molt-system-test-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&root).unwrap();
    symlink("/nix/store/aaa-nixos-system", root.join("system-41-link")).unwrap();
    symlink("/nix/store/bbb-nixos-system", root.join("system-42-link")).unwrap();
    symlink("system-42-link", root.join("system")).unwrap();
    symlink(
        "/nix/store/aaa-nixos-system",
        root.join("home-manager-41-link"),
    )
    .unwrap();

    assert_eq!(
        running_generation(&root, Path::new("/nix/store/aaa-nixos-system")),
        Some(41)
    );
    assert_eq!(
        running_generation(&root, Path::new("/nix/store/ccc-nixos-system")),
        None
    );
    fs::remove_dir_all(&root).unwrap();
}

#[test]
fn staged_generation_is_the_boot_profile_only_when_it_is_not_running() {
    let root = std::env::temp_dir().join(format!("molt-staged-test-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&root).unwrap();
    symlink("/nix/store/aaa-nixos-system", root.join("system-41-link")).unwrap();
    symlink("/nix/store/bbb-nixos-system", root.join("system-42-link")).unwrap();
    symlink("system-42-link", root.join("system")).unwrap();

    assert_eq!(
        staged_generation(&root, Path::new("/nix/store/aaa-nixos-system")),
        Some(42)
    );
    assert_eq!(
        staged_generation(&root, Path::new("/nix/store/bbb-nixos-system")),
        None
    );
    fs::remove_dir_all(&root).unwrap();
}
