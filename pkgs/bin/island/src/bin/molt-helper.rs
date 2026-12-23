#![deny(unsafe_code, unsafe_op_in_unsafe_fn, unfulfilled_lint_expectations)]

use std::fs::{self, File, OpenOptions};
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use molt_core::command::{self, OutputLimits};
use molt_core::protocol::{ActivationMode, HelperResponse, OwnedHelperRequest};

#[path = "molt_helper/cancellation.rs"]
mod cancellation;
#[path = "molt_helper/cleanup.rs"]
mod cleanup;
#[path = "../signals.rs"]
mod signals;

const MAX_REQUEST_BYTES: usize = 4096;
const MAX_OUTPUT_BYTES: usize = 32 * 1024;
const ACTIVATION_TIMEOUT: Duration = Duration::from_secs(30 * 60);
const ROLLBACK_TIMEOUT: Duration = Duration::from_secs(5 * 60);
const UNITS_FAILED: i32 = 4;
const REBOOT_NEEDED: i32 = 100;
const PROFILE: &str = "/nix/var/nix/profiles/system";
const STORE: &str = "/nix/store";
const ACTIVATION_LOCK: &str = "/run/molt-helper.lock";
const CANCELLATION_DIRECTORY: &str = "/run/molt-helper-cancel";

struct HelperPaths {
    profile: PathBuf,
    store: PathBuf,
    lock: PathBuf,
    nix_env: PathBuf,
    nix: PathBuf,
    journalctl: PathBuf,
    cancellation_directory: PathBuf,
}

impl HelperPaths {
    fn system() -> Self {
        Self {
            profile: PathBuf::from(PROFILE),
            store: PathBuf::from(STORE),
            lock: PathBuf::from(ACTIVATION_LOCK),
            nix_env: PathBuf::from("nix-env"),
            nix: PathBuf::from("nix"),
            journalctl: PathBuf::from("journalctl"),
            cancellation_directory: PathBuf::from(CANCELLATION_DIRECTORY),
        }
    }
}

fn main() {
    let started = Instant::now();
    let result = handle_request();

    match &result {
        Ok(_) => eprintln!(
            "molt-helper: outcome=success elapsed_ms={}",
            started.elapsed().as_millis()
        ),
        Err(error) => eprintln!(
            "molt-helper: outcome=failure error={error} elapsed_ms={}",
            started.elapsed().as_millis()
        ),
    }

    let response = match &result {
        Ok(output) => HelperResponse::Ok {
            output: output.clone(),
        },
        Err(error) => HelperResponse::Error {
            message: error.clone(),
        },
    };
    if let Err(error) = serde_json::to_writer(io::stdout().lock(), &response) {
        eprintln!("molt-helper: failed to write response: {error}");
        std::process::exit(1);
    }

    if result.is_err() {
        std::process::exit(1);
    }
}

fn handle_request() -> Result<Option<String>, String> {
    signals::restore_default(rustix::process::Signal::CHILD)
        .map_err(|error| format!("failed to configure SIGCHLD: {error}"))?;
    let mut input = Vec::with_capacity(MAX_REQUEST_BYTES + 1);
    io::stdin()
        .lock()
        .take((MAX_REQUEST_BYTES + 1) as u64)
        .read_to_end(&mut input)
        .map_err(|error| format!("failed to read service request: {error}"))?;
    let paths = HelperPaths::system();
    match parse_request(&input)? {
        OwnedHelperRequest::Activate {
            request_id,
            baseline,
            output,
        } => activate_request(
            &request_id,
            baseline,
            output,
            ActivationMode::Switch,
            &paths,
        ),
        OwnedHelperRequest::ActivateOnBoot {
            request_id,
            baseline,
            output,
        } => activate_request(&request_id, baseline, output, ActivationMode::Boot, &paths),
        OwnedHelperRequest::Analyze { request_id, output } => {
            analyze_request(&request_id, output, &paths).map(Some)
        }
        OwnedHelperRequest::Cleanup {
            request_id,
            nix,
            journals,
            keep_generations,
            journal_max_age,
        } => cleanup::run(
            &request_id,
            nix,
            journals,
            keep_generations,
            &journal_max_age,
            &paths,
        )
        .map(|()| None),
        OwnedHelperRequest::Cancel { request_id } => {
            cancellation::cancel(&request_id, &paths.cancellation_directory).map(|()| None)
        }
    }
}

fn switch_to(
    system: &Path,
    action: &str,
    timeout: Duration,
    cancellation: &AtomicBool,
) -> Result<Option<String>, String> {
    let label = "activation";
    let output = command::run_to_exit(
        Command::new(system.join("bin/switch-to-configuration")).arg(action),
        label,
        cancellation,
        timeout,
        OutputLimits {
            stdout: MAX_OUTPUT_BYTES,
            stderr: MAX_OUTPUT_BYTES,
        },
    )?;
    let detail = bounded_output(if output.stderr.is_empty() {
        &output.stdout
    } else {
        &output.stderr
    });
    let warning = match output.status.code() {
        Some(0) => None,
        Some(UNITS_FAILED) => Some(match failed_units(&detail) {
            Some(units) => format!("Some units failed: {units}\n{detail}"),
            None => format!("Some units failed\n{detail}"),
        }),
        Some(REBOOT_NEEDED) => Some(format!("Takes effect after a reboot\n{detail}")),
        _ => return Err(format!("{label} failed:\n{detail}")),
    };
    log_command_output(label, &output);
    Ok(warning)
}

fn failed_units(output: &str) -> Option<&str> {
    output
        .lines()
        .find_map(|line| line.split_once("the following units failed: "))
        .map(|(_, units)| units)
}

fn roll_back(prior: &Path, paths: &HelperPaths, cancellation: &AtomicBool) -> String {
    let deadline = Instant::now() + ROLLBACK_TIMEOUT;
    if let Err(error) = set_profile(
        &paths.nix_env,
        &paths.profile,
        prior,
        "restoring the prior system profile",
        ROLLBACK_TIMEOUT,
        cancellation,
    ) {
        eprintln!(
            "molt-helper: rollback outcome=failure target={} error={error}",
            prior.display()
        );
        return format!("rollback to {} failed: {error}", prior.display());
    }
    let restored = format!("restored prior system profile {}", prior.display());
    match switch_to(
        prior,
        ActivationMode::Boot.action(),
        deadline.saturating_duration_since(Instant::now()),
        cancellation,
    ) {
        Ok(_) => {
            eprintln!(
                "molt-helper: rollback outcome=success target={}",
                prior.display()
            );
            format!("{restored} and its boot entry")
        }
        Err(error) => {
            eprintln!(
                "molt-helper: rollback outcome=partial target={} error={error}",
                prior.display()
            );
            format!("{restored}, but cannot restore its boot entry: {error}")
        }
    }
}

fn activate_request(
    request_id: &str,
    baseline: PathBuf,
    requested: PathBuf,
    mode: ActivationMode,
    paths: &HelperPaths,
) -> Result<Option<String>, String> {
    let cancellation =
        cancellation::OperationCancellation::start(request_id, &paths.cancellation_directory)?;
    let closure = fs::canonicalize(&requested)
        .map_err(|error| format!("invalid system closure {}: {error}", requested.display()))?;
    validate_closure(&closure, &paths.store)?;
    if !is_store_path(&baseline, &paths.store) {
        return Err(format!(
            "{} is not a top-level Nix store path",
            baseline.display()
        ));
    }
    eprintln!(
        "molt-helper: mode={} baseline={} closure={}",
        mode.action(),
        baseline.display(),
        closure.display()
    );

    let _lock = acquire_activation_lock(&paths.lock)?;
    let prior = fs::canonicalize(&paths.profile)
        .map_err(|error| format!("failed to resolve prior system profile target: {error}"))?;
    // A profile already pointing at the requested closure was staged by applying it on reboot;
    // switching to it now changes nothing about the profile.
    if prior != baseline && prior != closure {
        return Err(format!(
            "active profile changed from {} to {}; rebuild before switching",
            baseline.display(),
            prior.display()
        ));
    }
    eprintln!("molt-helper: prior_profile_target={}", prior.display());
    if cancellation.flag.load(Ordering::Relaxed) {
        return Err(command::CANCELLED.to_owned());
    }
    let committed = AtomicBool::new(false);
    let deadline = Instant::now() + ACTIVATION_TIMEOUT;

    set_profile(
        &paths.nix_env,
        &paths.profile,
        &closure,
        "setting the requested system profile",
        deadline.saturating_duration_since(Instant::now()),
        &committed,
    )?;
    let warning = switch_to(
        &closure,
        mode.action(),
        deadline.saturating_duration_since(Instant::now()),
        &committed,
    )
    .map_err(|error| {
        eprintln!(
            "molt-helper: activation mode={} outcome=failure error={error}",
            mode.action()
        );
        format!("{error}; {}", roll_back(&prior, paths, &committed))
    })?;

    eprintln!(
        "molt-helper: activation mode={} outcome={}",
        mode.action(),
        if warning.is_some() {
            "warning"
        } else {
            "success"
        }
    );
    Ok(warning)
}

fn analyze_request(
    request_id: &str,
    requested: PathBuf,
    paths: &HelperPaths,
) -> Result<String, String> {
    let closure = fs::canonicalize(&requested)
        .map_err(|error| format!("invalid system closure {}: {error}", requested.display()))?;
    validate_closure(&closure, &paths.store)?;
    let cancellation =
        cancellation::OperationCancellation::start(request_id, &paths.cancellation_directory)?;
    let _lock = acquire_activation_lock(&paths.lock)?;
    let mut command = Command::new(closure.join("bin/switch-to-configuration"));
    command.arg("dry-activate");
    let output = run_command(
        &mut command,
        "dry activation",
        ROLLBACK_TIMEOUT,
        &cancellation.flag,
    )?;
    let mut detail = bounded_output(&output.stdout);
    let stderr = bounded_output(&output.stderr);
    if !stderr.is_empty() {
        if !detail.is_empty() {
            detail.push('\n');
        }
        detail.push_str(&stderr);
    }
    Ok(detail)
}

fn parse_request(input: &[u8]) -> Result<OwnedHelperRequest, String> {
    if input.len() > MAX_REQUEST_BYTES {
        return Err(format!(
            "service request exceeds {MAX_REQUEST_BYTES}-byte limit"
        ));
    }
    serde_json::from_slice(input).map_err(|error| format!("invalid service request: {error}"))
}

fn validate_closure(closure: &Path, store: &Path) -> Result<(), String> {
    if !is_store_path(closure, store) {
        return Err(format!(
            "{} is not a top-level Nix store path",
            closure.display()
        ));
    }

    let switch = closure.join("bin/switch-to-configuration");
    if !switch.is_file() {
        return Err(format!(
            "{} does not contain a regular bin/switch-to-configuration file",
            closure.display()
        ));
    }

    Ok(())
}

fn is_store_path(path: &Path, store: &Path) -> bool {
    let Ok(relative) = path.strip_prefix(store) else {
        return false;
    };
    let mut components = relative.components();
    matches!(components.next(), Some(std::path::Component::Normal(_)))
        && components.next().is_none()
}

fn acquire_activation_lock(path: &Path) -> Result<File, String> {
    let lock = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(path)
        .map_err(|error| format!("failed to open service lock: {error}"))?;

    match lock.try_lock() {
        Ok(()) => {}
        Err(fs::TryLockError::WouldBlock) => {
            return Err("another privileged Molt operation is already running".to_owned());
        }
        Err(fs::TryLockError::Error(error)) => {
            return Err(format!("failed to acquire service lock: {error}"));
        }
    }

    Ok(lock)
}

fn set_profile(
    nix_env: &Path,
    profile: &Path,
    target: &Path,
    label: &str,
    timeout: Duration,
    cancellation: &AtomicBool,
) -> Result<(), String> {
    let mut command = Command::new(nix_env);
    command.arg("-p").arg(profile).arg("--set").arg(target);
    run_command(&mut command, label, timeout, cancellation).map(|_| ())
}

fn run_command(
    command: &mut Command,
    label: &str,
    timeout: Duration,
    cancellation: &AtomicBool,
) -> Result<Output, String> {
    let output = command::run(
        command,
        label,
        cancellation,
        timeout,
        OutputLimits {
            stdout: MAX_OUTPUT_BYTES,
            stderr: MAX_OUTPUT_BYTES,
        },
        |_| {},
        bounded_output,
    )?;
    log_command_output(label, &output);
    eprintln!("molt-helper: operation={label:?} outcome=success");
    Ok(output)
}

fn log_command_output(label: &str, output: &Output) {
    if !output.stdout.is_empty() {
        eprintln!(
            "molt-helper: operation={label:?} stdout:\n{}",
            bounded_output(&output.stdout)
        );
    }
    if !output.stderr.is_empty() {
        eprintln!(
            "molt-helper: operation={label:?} stderr:\n{}",
            bounded_output(&output.stderr)
        );
    }
}

fn bounded_output(bytes: &[u8]) -> String {
    let limit = bytes.len().min(MAX_OUTPUT_BYTES);
    let mut output = String::from_utf8_lossy(&bytes[..limit])
        .trim_end()
        .to_owned();
    if bytes.len() > limit {
        output.push_str("\n[output truncated]");
    }
    output
}

#[cfg(test)]
#[path = "molt_helper/helper_test.rs"]
mod tests;
