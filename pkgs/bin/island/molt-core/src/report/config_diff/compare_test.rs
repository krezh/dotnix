use std::sync::atomic::AtomicU64;

use super::*;

const HASH_A: &str = "0123456789abcdefghijklmnopqrstuv";
const HASH_B: &str = "vutsrqponmlkjihgfedcba9876543210";

#[test]
fn hides_store_hashes_only() {
    assert_eq!(
        normalize(&format!("ExecStart=/nix/store/{HASH_A}-dbus-1.16/bin/dbus")),
        "ExecStart=/nix/store/…-dbus-1.16/bin/dbus"
    );
    // Not a hash: too short, wrong alphabet, or not followed by a name.
    for text in [
        "/nix/store/abc-short",
        "/nix/store/0123456789ABCDEFGHIJKLMNOPQRSTUV-upper",
        &format!("/nix/store/{HASH_A}"),
    ] {
        assert_eq!(normalize(text), text);
    }
}

#[test]
fn names_the_store_path_a_file_resolves_to() {
    let name = |path: String| store_name(Path::new(&path));
    assert_eq!(
        name(format!("/nix/store/{HASH_A}-slumber-config.toml")).as_deref(),
        Some("slumber-config.toml")
    );
    assert_eq!(
        name(format!("/nix/store/{HASH_A}-etc/etc/nix/nix.conf")).as_deref(),
        Some("etc")
    );
    assert_eq!(name("/etc/nix/nix.conf".to_owned()), None);
    assert_eq!(name(format!("/nix/store/{HASH_A}")), None);
}

pub(in crate::report::config_diff) fn texts(lines: &[DiffLine]) -> Vec<String> {
    lines
        .iter()
        .map(|line| {
            let sign = match line.kind {
                DiffLineKind::Hunk => "",
                DiffLineKind::Context => " ",
                DiffLineKind::Removed => "-",
                DiffLineKind::Added => "+",
            };
            format!("{sign}{}", line.text)
        })
        .collect()
}

struct Fixture(PathBuf);

impl Fixture {
    fn new() -> Self {
        static ID: AtomicU64 = AtomicU64::new(0);
        let root = std::env::temp_dir().join(format!(
            "molt-config-diff-test-{}-{}",
            std::process::id(),
            ID.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = fs::remove_dir_all(&root);
        Self(root)
    }

    fn write(&self, path: &str, contents: &str) {
        let path = self.0.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, contents).unwrap();
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn classifies_system_and_home_files() {
    let fixture = Fixture::new();
    let unit = |generation: &str| {
        format!("[Service]\nExecStart=/nix/store/{HASH_A}-hm-setup-env {generation}\nUser=alice\n")
    };
    for (side, hash, size) in [("old", HASH_A, "12"), ("new", HASH_B, "13")] {
        let home = fixture.0.join(format!("{side}-home"));
        let generation = format!("{}-home-manager-generation", home.display());
        fixture.write(
            &format!("{side}/etc/systemd/system/home-manager-alice.service"),
            &unit(&generation),
        );
        fixture.write(
            &format!("{side}/etc/dbus-1/system.conf"),
            &format!("<include>/nix/store/{hash}-dbus/etc</include>\n"),
        );
        fixture.write(&format!("{side}/etc/profiles/per-user/alice/bin/x"), side);
        fixture.write(
            &format!("{side}-home-home-manager-generation/home-files/.config/ghostty/config"),
            &format!("theme = mocha\nfont-size = {size}\n"),
        );
    }
    fixture.write("new/etc/hosts", "127.0.0.1 localhost\n");
    fixture.write("old/etc/motd", "hello\n");

    let diff = compare(
        Target::NixOs,
        &fixture.0.join("old"),
        &fixture.0.join("new"),
        &AtomicBool::new(false),
    )
    .unwrap();
    let summary = diff
        .changes
        .iter()
        .map(|change| (change.status, change.path.as_str()))
        .collect::<Vec<_>>();
    assert_eq!(
        summary,
        [
            (ChangeStatus::Added, "/etc/hosts"),
            (ChangeStatus::Removed, "/etc/motd"),
            (
                ChangeStatus::Changed,
                "/etc/systemd/system/home-manager-alice.service"
            ),
            (ChangeStatus::Changed, "~alice/.config/ghostty/config"),
        ]
    );
    assert_eq!(diff.store_path_only, ["/etc/dbus-1/system.conf"]);
    let ConfigContent::Text {
        lines,
        added,
        removed,
    } = &diff.changes[3].content
    else {
        panic!("ghostty config should be text");
    };
    assert_eq!((*added, *removed), (1, 1));
    assert_eq!(
        texts(lines),
        [
            "@@ -1,2 +1,2 @@",
            " theme = mocha",
            "-font-size = 12",
            "+font-size = 13"
        ]
    );
}

#[test]
fn compares_oversized_files_by_content() {
    let fixture = Fixture::new();
    let large = "a".repeat(MAX_TEXT_BYTES as usize + 1);
    let mut changed = large.clone();
    changed.replace_range(changed.len() - 1.., "b");
    for side in ["old", "new"] {
        fixture.write(&format!("{side}/home-files/same"), &large);
    }
    fixture.write("old/home-files/changed", &large);
    fixture.write("new/home-files/changed", &changed);

    let diff = compare(
        Target::HomeManager,
        &fixture.0.join("old"),
        &fixture.0.join("new"),
        &AtomicBool::new(false),
    )
    .unwrap();
    let summary = diff
        .changes
        .iter()
        .map(|change| (change.status, change.path.as_str()))
        .collect::<Vec<_>>();
    assert_eq!(summary, [(ChangeStatus::Changed, "~/changed")]);
    assert!(matches!(diff.changes[0].content, ConfigContent::Binary));
}
