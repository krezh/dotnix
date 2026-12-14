use std::os::unix::fs::symlink;
use std::sync::atomic::AtomicU64;

use super::*;

static FIXTURE_ID: AtomicU64 = AtomicU64::new(0);

struct Fixture {
    root: PathBuf,
}

impl Fixture {
    fn new() -> Self {
        let id = FIXTURE_ID.fetch_add(1, Ordering::Relaxed);
        let root =
            std::env::temp_dir().join(format!("molt-games-test-{}-{id}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        Self { root }
    }

    fn write(&self, relative: &str, contents: &str) {
        let path = self.root.join(relative);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, contents).unwrap();
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

/// One `appinfo.vdf` entry: the app ID and its `(type, key, value)` fields.
type AppEntry<'a> = (u32, &'a [(u8, &'a str, &'a str)]);

fn appinfo_29(apps: &[AppEntry<'_>]) -> Vec<u8> {
    // Keys as indices into a table written after the apps.
    let mut keys: Vec<String> = Vec::new();
    let mut key = |name: &str| -> [u8; 4] {
        let index = keys
            .iter()
            .position(|known| known == name)
            .unwrap_or_else(|| {
                keys.push(name.to_owned());
                keys.len() - 1
            });
        (index as u32).to_le_bytes()
    };
    let mut body = Vec::new();
    for (appid, values) in apps {
        let mut entry = vec![0_u8; 60];
        entry.push(0x00);
        entry.extend(key("appinfo"));
        for (kind, name, value) in *values {
            match *kind {
                0x00 => {
                    entry.push(0x00);
                    entry.extend(key(name));
                }
                0x08 => entry.push(0x08),
                0x01 => {
                    entry.push(0x01);
                    entry.extend(key(name));
                    entry.extend(value.as_bytes());
                    entry.push(0);
                }
                0x02 => {
                    entry.push(0x02);
                    entry.extend(key(name));
                    entry.extend(7_u32.to_le_bytes());
                }
                _ => unreachable!(),
            }
        }
        entry.push(0x08);
        entry.push(0x08);
        body.extend(appid.to_le_bytes());
        body.extend((entry.len() as u32).to_le_bytes());
        body.extend(entry);
    }
    body.extend(0_u32.to_le_bytes());
    let mut data = Vec::new();
    data.extend(APPINFO_29.to_le_bytes());
    data.extend(1_u32.to_le_bytes());
    data.extend(((16 + body.len()) as u64).to_le_bytes());
    data.extend(body);
    data.extend((keys.len() as u32).to_le_bytes());
    for name in keys {
        data.extend(name.as_bytes());
        data.push(0);
    }
    data
}

#[test]
fn app_names_come_from_the_common_section_only() {
    let data = appinfo_29(&[
        (
            10,
            &[
                (0x00, "common", ""),
                (0x02, "type_id", ""),
                (0x01, "name", "Counter-Strike"),
                (0x08, "", ""),
            ],
        ),
        (
            20,
            &[
                (0x00, "extended", ""),
                (0x01, "name", "not the title"),
                (0x08, "", ""),
            ],
        ),
    ]);
    let names = parse_app_names(&data).unwrap();
    assert_eq!(names.get(&10).map(String::as_str), Some("Counter-Strike"));
    assert!(!names.contains_key(&20));
}

#[test]
fn trimming_keeps_saves_settings_and_the_user_registry() {
    let fixture = Fixture::new();
    for file in [
        "pfx/drive_c/users/steamuser/AppData/Roaming/Game/save.dat",
        "pfx/drive_c/ProgramData/Game/settings.ini",
        "pfx/drive_c/windows/system32/kernel32.dll",
        "pfx/drive_c/Program Files/redist.exe",
        "pfx/user.reg",
        "pfx/system.reg",
        "version",
    ] {
        fixture.write(file, "x");
    }
    symlink("drive_c", fixture.root.join("pfx/dosdevices")).unwrap();

    let mut targets = trim_targets(&fixture.root)
        .into_iter()
        .map(|path| path.strip_prefix(&fixture.root).unwrap().to_owned())
        .collect::<Vec<_>>();
    targets.sort();
    assert_eq!(
        targets,
        [
            "pfx/dosdevices",
            "pfx/drive_c/Program Files",
            "pfx/drive_c/windows",
            "pfx/system.reg",
            "version",
        ]
        .map(PathBuf::from)
    );
}

#[test]
fn prefixes_of_reinstalled_games_and_paths_outside_libraries_are_left_alone() {
    let fixture = Fixture::new();
    for prefix in ["100", "200"] {
        fixture.write(
            &format!("steamapps/compatdata/{prefix}/pfx/drive_c/windows/a.dll"),
            "x",
        );
        fixture.write(
            &format!("steamapps/compatdata/{prefix}/pfx/drive_c/users/save"),
            "x",
        );
    }
    fixture.write("elsewhere/100/pfx/drive_c/windows/a.dll", "x");
    let steam = Steam {
        root: fixture.root.clone(),
        libraries: vec![fixture.root.clone()],
        missing: Vec::new(),
        // 200 was installed again after the scan.
        installed: HashSet::from([200]),
    };
    let prefix = |path: PathBuf| CleanupItem {
        label: String::new(),
        detail: String::new(),
        bytes: Some(1),
        path: Some(path),
    };
    let group = CleanupGroup {
        kind: CleanupKind::GamePrefixes,
        available: true,
        reclaimable: 3,
        items: vec![
            prefix(fixture.root.join("steamapps/compatdata/100")),
            prefix(fixture.root.join("steamapps/compatdata/200")),
            prefix(fixture.root.join("elsewhere/100")),
        ],
        note: None,
        volumes: Vec::new(),
    };

    let error =
        clean_prefixes_in(&steam, &group, &AtomicBool::new(false), &Freed::default()).unwrap_err();
    assert!(error.contains("refused"), "{error}");
    let exists = |relative: &str| fixture.root.join(relative).exists();
    assert!(!exists("steamapps/compatdata/100/pfx/drive_c/windows"));
    assert!(exists("steamapps/compatdata/100/pfx/drive_c/users/save"));
    assert!(exists("steamapps/compatdata/200/pfx/drive_c/windows/a.dll"));
    assert!(exists("elsewhere/100/pfx/drive_c/windows/a.dll"));
}

#[test]
fn a_prefix_that_is_a_link_is_never_followed() {
    let fixture = Fixture::new();
    fixture.write("Documents/pfx/drive_c/windows/a.dll", "x");
    fixture.write("Documents/notes.txt", "x");
    fs::create_dir_all(fixture.root.join("steamapps/compatdata")).unwrap();
    let prefix = fixture.root.join("steamapps/compatdata/100");
    symlink(fixture.root.join("Documents"), &prefix).unwrap();
    let steam = Steam {
        root: fixture.root.clone(),
        libraries: vec![fixture.root.clone()],
        missing: Vec::new(),
        installed: HashSet::new(),
    };
    let group = CleanupGroup {
        kind: CleanupKind::GamePrefixes,
        available: true,
        reclaimable: 1,
        items: vec![CleanupItem {
            label: String::new(),
            detail: String::new(),
            bytes: Some(1),
            path: Some(prefix.clone()),
        }],
        note: None,
        volumes: Vec::new(),
    };

    assert!(trim_targets(&prefix).is_empty());
    let error =
        clean_prefixes_in(&steam, &group, &AtomicBool::new(false), &Freed::default()).unwrap_err();
    assert!(error.contains("not a directory"), "{error}");
    assert!(fixture.root.join("Documents/notes.txt").exists());
    assert!(
        fixture
            .root
            .join("Documents/pfx/drive_c/windows/a.dll")
            .exists()
    );
}

#[test]
fn a_library_not_there_leaves_every_prefix_alone() {
    let fixture = Fixture::new();
    fixture.write("steamapps/compatdata/100/pfx/drive_c/windows/a.dll", "x");
    fs::create_dir_all(fixture.root.join("unmounted")).unwrap();
    fixture.write(
        "steamapps/libraryfolders.vdf",
        &format!(
            "\"libraryfolders\"\n{{\n  \"0\" {{ \"path\" \"{root}\" }}\n  \"1\" {{ \"path\" \"{root}/unmounted\" }}\n}}\n",
            root = fixture.root.display()
        ),
    );
    let steam = Steam::at(fs::canonicalize(&fixture.root).unwrap());
    assert_eq!(steam.missing.len(), 1);
    let group = CleanupGroup {
        kind: CleanupKind::GamePrefixes,
        available: true,
        reclaimable: 1,
        items: vec![CleanupItem {
            label: String::new(),
            detail: String::new(),
            bytes: Some(1),
            path: Some(steam.root.join("steamapps/compatdata/100")),
        }],
        note: None,
        volumes: Vec::new(),
    };

    let error =
        clean_prefixes_in(&steam, &group, &AtomicBool::new(false), &Freed::default()).unwrap_err();
    assert!(error.contains("not there"), "{error}");
    assert!(
        fixture
            .root
            .join("steamapps/compatdata/100/pfx/drive_c/windows/a.dll")
            .exists()
    );
}

#[test]
fn proton_builds_named_by_any_setting_are_kept() {
    let fixture = Fixture::new();
    let tools = fixture.root.join("compatibilitytools.d");
    fixture.write(
        "compatibilitytools.d/GE-Dir/compatibilitytool.vdf",
        "\"compatibilitytools\"\n{\n  \"compat_tools\"\n  {\n    \"GE-Proton9-27\" // internal\n    {\n    }\n  }\n}\n",
    );
    fixture.write("compatibilitytools.d/Faugus-Pick/proton", "");
    fixture.write("compatibilitytools.d/Forgotten/proton", "");
    fixture.write("compatibilitytools.d/UMU-Proton-10.0-4/proton", "");
    fixture.write("store/Linked/proton", "");
    symlink(fixture.root.join("store/Linked"), tools.join("Linked")).unwrap();
    let uses = vec![
        "\"CompatToolMapping\" { \"0\" { \"name\" \"GE-Proton9-27\" } }".to_owned(),
        "{\"runner\": \"Faugus-Pick\"}".to_owned(),
    ];

    assert_eq!(unused_tools(&tools, &uses), [tools.join("Forgotten")]);
}
