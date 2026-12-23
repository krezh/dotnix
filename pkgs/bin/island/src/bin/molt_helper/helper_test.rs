use super::*;
use molt_core::protocol::{HelperRequest, OwnedHelperRequest};
use molt_core::test_support::write_executable_script;
use std::os::unix::fs::symlink;
use std::sync::atomic::{AtomicU64, Ordering};

static FIXTURE_ID: AtomicU64 = AtomicU64::new(0);

struct ActivationFixture {
    root: PathBuf,
    paths: HelperPaths,
    prior: PathBuf,
    requested: PathBuf,
}

impl ActivationFixture {
    fn new(activation_succeeds: bool, rollback_succeeds: bool) -> Self {
        let id = FIXTURE_ID.fetch_add(1, Ordering::Relaxed);
        let root =
            std::env::temp_dir().join(format!("molt-helper-test-{}-{id}", std::process::id()));
        if root.exists() {
            fs::remove_dir_all(&root).unwrap();
        }
        let store = root.join("store");
        let prior = store.join("prior-system");
        let requested = store.join("requested-system");
        fs::create_dir_all(prior.join("bin")).unwrap();
        fs::create_dir_all(requested.join("bin")).unwrap();
        let arguments = root.join("activation-arguments");
        write_executable_script(
            &requested.join("bin/switch-to-configuration"),
            &format!(
                "printf '%s\\n' \"$*\" > \"{}\"\n{}",
                arguments.display(),
                if activation_succeeds {
                    "exit 0"
                } else {
                    "printf 'activation fixture failed\\n' >&2\nexit 7"
                }
            ),
        );
        let profile = root.join("profiles/system");
        fs::create_dir_all(profile.parent().unwrap()).unwrap();
        symlink(&prior, &profile).unwrap();
        let nix_env = root.join("nix-env");
        let script = if rollback_succeeds {
            "ln -sfnT \"$4\" \"$2\"\nexit 0".to_owned()
        } else {
            let counter = root.join("nix-env-called");
            format!(
                "if [ -e \"{}\" ]; then exit 9; fi\n: > \"{}\"\nln -sfnT \"$4\" \"$2\"\nexit 0",
                counter.display(),
                counter.display()
            )
        };
        write_executable_script(&nix_env, &script);
        let paths = HelperPaths {
            profile,
            store,
            lock: root.join("activation.lock"),
            nix_env,
            nix: root.join("nix"),
            journalctl: root.join("journalctl"),
            cancellation_directory: root.join("cancel"),
        };
        Self {
            root,
            paths,
            prior,
            requested,
        }
    }

    fn prior_exits(&self, code: i32) {
        write_executable_script(
            &self.prior.join("bin/switch-to-configuration"),
            &format!(
                "printf '%s\\n' \"$*\" > \"{}\"\nexit {code}",
                self.root.join("prior-arguments").display()
            ),
        );
    }

    fn requested_exits(&self, code: i32, says: &str) {
        write_executable_script(
            &self.requested.join("bin/switch-to-configuration"),
            &format!("printf '{says}\\n' >&2\nexit {code}"),
        );
    }

    fn activate(&self) -> Result<Option<String>, String> {
        self.activate_with(ActivationMode::Switch)
    }

    fn activate_with(&self, mode: ActivationMode) -> Result<Option<String>, String> {
        activate_request(
            "f1a-1",
            self.prior.clone(),
            self.requested.clone(),
            mode,
            &self.paths,
        )
    }

    /// Arguments the last `switch-to-configuration` run received.
    fn activation_arguments(&self) -> String {
        fs::read_to_string(self.root.join("activation-arguments"))
            .unwrap()
            .trim_end()
            .to_owned()
    }
}

impl Drop for ActivationFixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

#[test]
fn parses_service_requests() {
    let encoded = serde_json::to_vec(&HelperRequest::ActivateOnBoot {
        request_id: "abc-123",
        baseline: Path::new("/nix/store/old-system"),
        output: Path::new("/nix/store/new-system"),
    })
    .unwrap();
    let request = parse_request(&encoded).unwrap();
    let OwnedHelperRequest::ActivateOnBoot {
        request_id,
        baseline,
        output,
    } = request
    else {
        panic!("expected boot activation request");
    };
    assert_eq!(request_id, "abc-123");
    assert_eq!(baseline, Path::new("/nix/store/old-system"));
    assert_eq!(output, Path::new("/nix/store/new-system"));

    let cleanup = parse_request(
            br#"{"operation":"cleanup","request_id":"abc-123","nix":true,"journals":false,"keep_generations":3,"journal_max_age":"14d"}"#,
        )
        .unwrap();
    assert!(matches!(
        cleanup,
        OwnedHelperRequest::Cleanup {
            nix: true,
            journals: false,
            keep_generations: 3,
            ..
        }
    ));
}

/// Helpers ignore unknown fields, so boot must never ride on an `activate` request: an older
/// helper would drop the extra field and switch immediately instead of failing.
#[test]
fn boot_is_a_distinct_operation_from_switch() {
    let encoded = serde_json::to_value(HelperRequest::ActivateOnBoot {
        request_id: "a",
        baseline: Path::new("/nix/store/old"),
        output: Path::new("/nix/store/new"),
    })
    .unwrap();
    assert_eq!(encoded["operation"], "activate_on_boot");

    let switch = parse_request(
            br#"{"operation":"activate","request_id":"a","baseline":"/nix/store/old","output":"/nix/store/new"}"#,
        )
        .unwrap();
    assert!(matches!(switch, OwnedHelperRequest::Activate { .. }));
}

#[test]
fn rejects_invalid_requests() {
    assert!(
        parse_request(br#"{"operation":"activate","output":"/nix/store/new-system"}"#).is_err()
    );
    assert!(parse_request(br#"{"operation":"activate","baseline":1,"output":2}"#).is_err());
    assert!(parse_request(br#"{"operation":"cleanup","nix":false}"#).is_err());
}

#[test]
fn rejects_oversized_requests() {
    let input = vec![b'a'; MAX_REQUEST_BYTES + 1];
    assert!(parse_request(&input).is_err());
}

#[test]
fn identifies_only_top_level_store_paths() {
    let store = Path::new("/nix/store");
    assert!(is_store_path(Path::new("/nix/store/hash-system"), store));
    assert!(!is_store_path(Path::new("/nix/store"), store));
    assert!(!is_store_path(
        Path::new("/nix/store/hash-system/bin"),
        store
    ));
    assert!(!is_store_path(Path::new("/tmp/hash-system"), store));
    assert!(!is_store_path(Path::new("nix/store/hash-system"), store));
}
#[test]
fn truncates_command_output() {
    let output = bounded_output(&vec![b'a'; MAX_OUTPUT_BYTES + 1]);
    assert_eq!(
        output.len(),
        MAX_OUTPUT_BYTES + "\n[output truncated]".len()
    );
    assert!(output.ends_with("[output truncated]"));
}

#[test]
fn activation_sets_the_requested_profile() {
    let fixture = ActivationFixture::new(true, true);
    fixture.activate().unwrap();
    assert_eq!(fixture.activation_arguments(), "switch");
    assert_eq!(
        fs::canonicalize(&fixture.paths.profile).unwrap(),
        fixture.requested
    );
}

#[test]
fn boot_activation_sets_the_requested_profile() {
    let fixture = ActivationFixture::new(true, true);
    fixture.activate_with(ActivationMode::Boot).unwrap();
    assert_eq!(fixture.activation_arguments(), "boot");
    assert_eq!(
        fs::canonicalize(&fixture.paths.profile).unwrap(),
        fixture.requested
    );
}

#[test]
fn failed_boot_activation_restores_the_prior_profile() {
    let fixture = ActivationFixture::new(false, true);
    let error = fixture.activate_with(ActivationMode::Boot).unwrap_err();
    assert_eq!(fixture.activation_arguments(), "boot");
    assert!(error.contains("restored prior system profile"), "{error}");
    assert_eq!(
        fs::canonicalize(&fixture.paths.profile).unwrap(),
        fixture.prior
    );
}

#[test]
fn changed_profile_is_rejected_before_activation() {
    let fixture = ActivationFixture::new(true, true);
    let replacement = fixture.paths.store.join("replacement-system");
    fs::create_dir_all(&replacement).unwrap();
    fs::remove_file(&fixture.paths.profile).unwrap();
    symlink(&replacement, &fixture.paths.profile).unwrap();

    let error = fixture.activate().unwrap_err();
    assert!(error.contains("active profile changed"));
    assert_eq!(
        fs::canonicalize(&fixture.paths.profile).unwrap(),
        replacement
    );
}

#[test]
fn closure_staged_for_reboot_can_still_be_switched_to() {
    let fixture = ActivationFixture::new(true, true);
    fs::remove_file(&fixture.paths.profile).unwrap();
    symlink(&fixture.requested, &fixture.paths.profile).unwrap();

    fixture.activate().unwrap();
    assert_eq!(fixture.activation_arguments(), "switch");
    assert_eq!(
        fs::canonicalize(&fixture.paths.profile).unwrap(),
        fixture.requested
    );
}

#[test]
fn failed_activation_restores_the_prior_profile() {
    let fixture = ActivationFixture::new(false, true);
    let error = fixture.activate().unwrap_err();
    assert!(error.contains("restored prior system profile"), "{error}");
    assert_eq!(
        fs::canonicalize(&fixture.paths.profile).unwrap(),
        fixture.prior
    );
}

#[test]
fn failed_activation_restores_the_prior_boot_entry() {
    let fixture = ActivationFixture::new(false, true);
    fixture.prior_exits(0);
    let error = fixture.activate().unwrap_err();
    assert!(error.contains("and its boot entry"), "{error}");
    assert_eq!(
        fs::read_to_string(fixture.root.join("prior-arguments")).unwrap(),
        "boot\n"
    );
}

#[test]
fn a_boot_entry_that_cannot_be_restored_is_reported() {
    let fixture = ActivationFixture::new(false, true);
    fixture.prior_exits(1);
    let error = fixture.activate().unwrap_err();
    assert!(error.contains("cannot restore its boot entry"), "{error}");
    assert_eq!(
        fs::canonicalize(&fixture.paths.profile).unwrap(),
        fixture.prior
    );
}

#[test]
fn failed_units_keep_the_requested_system() {
    let fixture = ActivationFixture::new(true, true);
    fixture.prior_exits(0);
    fixture.requested_exits(4, "warning: the following units failed: a.service");
    let warning = fixture.activate().unwrap().unwrap();
    assert_eq!(warning.lines().next(), Some("Some units failed: a.service"));
    assert_eq!(
        fs::canonicalize(&fixture.paths.profile).unwrap(),
        fixture.requested
    );
    assert!(!fixture.root.join("prior-arguments").exists());
}

#[test]
fn a_system_that_needs_a_reboot_is_kept() {
    let fixture = ActivationFixture::new(true, true);
    fixture.requested_exits(100, "Warning: incompatible init");
    let warning = fixture.activate().unwrap().unwrap();
    assert!(warning.starts_with("Takes effect after a reboot"));
    assert_eq!(
        fs::canonicalize(&fixture.paths.profile).unwrap(),
        fixture.requested
    );
}

#[test]
fn rollback_failure_is_reported_and_leaves_the_requested_profile() {
    let fixture = ActivationFixture::new(false, false);
    let error = fixture.activate().unwrap_err();
    assert!(error.contains("rollback to"));
    assert!(error.contains("failed"));
    assert_eq!(
        fs::canonicalize(&fixture.paths.profile).unwrap(),
        fixture.requested
    );
}

#[test]
fn cancelled_before_activation_leaves_the_profile() {
    let fixture = ActivationFixture::new(true, true);
    cancellation::cancel("f1a-1", &fixture.paths.cancellation_directory).unwrap();
    let error = fixture.activate().unwrap_err();
    assert_eq!(error, command::CANCELLED);
    assert!(!fixture.root.join("activation-arguments").exists());
    assert_eq!(
        fs::canonicalize(&fixture.paths.profile).unwrap(),
        fixture.prior
    );
}

#[test]
fn cancel_during_activation_lets_it_finish() {
    let fixture = ActivationFixture::new(true, true);
    let marker = fixture.paths.cancellation_directory.join("f1a-1");
    write_executable_script(
        &fixture.requested.join("bin/switch-to-configuration"),
        &format!(
            "printf '%s\\n' \"$*\" > \"{}\"\n: > \"{}\"\nsleep 0.3\nexit 0",
            fixture.root.join("activation-arguments").display(),
            marker.display()
        ),
    );
    fixture.activate().unwrap();
    assert_eq!(fixture.activation_arguments(), "switch");
    assert_eq!(
        fs::canonicalize(&fixture.paths.profile).unwrap(),
        fixture.requested
    );
}

#[test]
fn activation_lock_rejects_concurrent_requests() {
    let fixture = ActivationFixture::new(true, true);
    let _first = acquire_activation_lock(&fixture.paths.lock).unwrap();
    let error = acquire_activation_lock(&fixture.paths.lock).unwrap_err();
    assert!(error.contains("another privileged Molt operation is already running"));
}

#[test]
fn helper_rejects_excessive_command_output() {
    let mut command = Command::new("sh");
    command.args(["-c", "yes x | head -c 32769"]);
    let error = run_command(
        &mut command,
        "noisy fixture",
        Duration::from_secs(2),
        &AtomicBool::new(false),
    )
    .unwrap_err();
    assert!(error.contains("stdout exceeded"));
}

#[test]
fn helper_times_out_commands_and_descendants() {
    let mut command = Command::new("sh");
    command.args(["-c", "sleep 2 & wait"]);
    let started = Instant::now();
    let error = run_command(
        &mut command,
        "slow fixture",
        Duration::from_millis(100),
        &AtomicBool::new(false),
    )
    .unwrap_err();
    assert!(error.contains("timed out"));
    assert!(started.elapsed() < Duration::from_secs(1));
}
