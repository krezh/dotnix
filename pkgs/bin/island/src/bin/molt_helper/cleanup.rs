use std::process::Command;

use super::{
    ACTIVATION_TIMEOUT, HelperPaths, ROLLBACK_TIMEOUT, acquire_activation_lock, cancellation,
    run_command,
};

pub(super) fn run(
    request_id: &str,
    nix: bool,
    journals: bool,
    keep_generations: usize,
    journal_max_age: &str,
    paths: &HelperPaths,
) -> Result<(), String> {
    if !nix && !journals {
        return Err("cleanup request did not select any system work".to_owned());
    }
    if keep_generations > 100 {
        return Err("cleanup generation retention must be between 0 and 100".to_owned());
    }
    if !valid_journal_max_age(journal_max_age) {
        return Err("cleanup journal retention is invalid".to_owned());
    }
    let cancellation =
        cancellation::OperationCancellation::start(request_id, &paths.cancellation_directory)?;
    let _lock = acquire_activation_lock(&paths.lock)?;
    let mut errors = Vec::new();

    if journals {
        let mut command = Command::new(&paths.journalctl);
        let vacuum = if journal_max_age == "0" {
            "--vacuum-size=1".to_owned()
        } else {
            format!("--vacuum-time={journal_max_age}")
        };
        command.args(["--rotate", &vacuum]);
        if let Err(error) = run_command(
            &mut command,
            "rotating and vacuuming journals",
            ROLLBACK_TIMEOUT,
            &cancellation.flag,
        ) {
            errors.push(error);
        }
    }

    if nix {
        let mut generations = Command::new(&paths.nix_env);
        let retention = generation_retention(keep_generations);
        generations
            .arg("--profile")
            .arg(&paths.profile)
            .args(["--delete-generations", &retention]);
        if let Err(error) = run_command(
            &mut generations,
            "deleting old NixOS generations",
            ACTIVATION_TIMEOUT,
            &cancellation.flag,
        ) {
            errors.push(error);
        }

        let mut garbage = Command::new(&paths.nix);
        garbage.args(["store", "gc"]);
        if let Err(error) = run_command(
            &mut garbage,
            "collecting the Nix store",
            ACTIVATION_TIMEOUT,
            &cancellation.flag,
        ) {
            errors.push(error);
        }
    }

    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors.join("; "))
    }
}

/// `nix-env --delete-generations` argument keeping the newest `keep_generations` up to and
/// including the current one, and every generation newer than it. Nix rejects `+0`, and the
/// current generation is always kept, so zero retention means `+1`.
fn generation_retention(keep_generations: usize) -> String {
    format!("+{}", keep_generations.max(1))
}

fn valid_journal_max_age(value: &str) -> bool {
    if value == "0" {
        return true;
    }
    let Some(unit_start) = value.find(|character: char| !character.is_ascii_digit()) else {
        return false;
    };
    let (amount, unit) = value.split_at(unit_start);
    !amount.is_empty()
        && amount.parse::<u64>().is_ok_and(|amount| amount > 0)
        && matches!(unit, "s" | "min" | "h" | "d" | "w" | "month" | "y")
}

#[cfg(test)]
#[path = "cleanup_test.rs"]
mod tests;
