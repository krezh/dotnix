use super::*;

#[test]
fn recognizes_only_manifest_backed_artifacts() {
    let root = std::env::temp_dir().join(format!("molt-artifact-test-{}", std::process::id()));
    let project = root.join("project");
    fs::create_dir_all(project.join("target")).unwrap();
    fs::write(project.join("Cargo.toml"), "[package]").unwrap();
    assert_eq!(artifact_kind(&project.join("target")), Some("Rust target"));
    assert_eq!(artifact_kind(&root.join("target")), None);
    let _ = fs::remove_dir_all(root);
}

#[test]
fn leaves_what_applications_keep_in_hidden_folders() {
    let home =
        std::env::temp_dir().join(format!("molt-hidden-folders-test-{}", std::process::id()));
    let extension = home.join(".rscode/extensions/some.extension");
    let project = home.join("project");
    for folder in [&extension, &project] {
        fs::create_dir_all(folder.join("node_modules")).unwrap();
        fs::write(folder.join("package.json"), "{}").unwrap();
    }
    assert!(skip_directory(&home.join(".rscode"), &home));
    assert!(!removable(&extension.join("node_modules"), &home));
    assert!(removable(&project.join("node_modules"), &home));
    assert!(!removable(&project, &home));
    let _ = fs::remove_dir_all(home);
}
