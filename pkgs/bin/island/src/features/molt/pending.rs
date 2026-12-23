//! The switch under way, on disk, as switching can restart island: the next one then follows it to
//! its end and shows and keeps how it went.

use std::{
    fs,
    path::{Path, PathBuf},
    thread,
    time::{Duration, Instant},
};

use molt_core::{
    build::{Target, active_profile, profile_target},
    protocol::ActivationMode,
    report::Report,
};
use serde::{Deserialize, Serialize};
use tracing::warn;

use crate::paths;

const HELPER: &str = "molt-helper";
const LOOK_EVERY: Duration = Duration::from_secs(1);
const LONGEST: Duration = Duration::from_secs(37 * 60);

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct Pending {
    pub target: Target,
    pub output: PathBuf,
    boot: bool,
}

fn path() -> Option<PathBuf> {
    paths::state().map(|state| state.join("switching.json"))
}

fn write(path: &Path, pending: &Pending) -> Result<(), String> {
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder).map_err(|error| error.to_string())?;
    }
    let raw = serde_json::to_string(pending).map_err(|error| error.to_string())?;
    fs::write(path, raw).map_err(|error| error.to_string())
}

fn read(path: &Path) -> Option<Pending> {
    serde_json::from_str(&fs::read_to_string(path).ok()?).ok()
}

pub(super) fn begin(report: &Report, mode: ActivationMode) {
    let pending = Pending {
        target: report.target,
        output: report.output.clone(),
        boot: mode == ActivationMode::Boot,
    };
    if let Some(path) = path()
        && let Err(error) = write(&path, &pending)
    {
        warn!("cannot keep note of the switch under way: {error}");
    }
}

pub(super) fn left() -> Option<Pending> {
    read(&path()?)
}

pub(super) fn end() {
    if let Some(path) = path() {
        let _ = fs::remove_file(path);
    }
}

fn helper_runs() -> bool {
    let Ok(processes) = fs::read_dir("/proc") else {
        return false;
    };
    processes.filter_map(Result::ok).any(|process| {
        fs::read_to_string(process.path().join("comm")).is_ok_and(|name| name.contains(HELPER))
    })
}

impl Pending {
    pub(super) const fn mode(&self) -> ActivationMode {
        if self.boot {
            ActivationMode::Boot
        } else {
            ActivationMode::Switch
        }
    }

    pub(super) fn outcome(&self) -> Result<Option<String>, String> {
        let started = Instant::now();
        while helper_runs() && started.elapsed() < LONGEST {
            thread::sleep(LOOK_EVERY);
        }
        self.judge(
            active_profile(self.target).ok().as_deref(),
            profile_target(self.target).ok().as_deref(),
        )
    }

    fn judge(
        &self,
        running: Option<&Path>,
        profile: Option<&Path>,
    ) -> Result<Option<String>, String> {
        let output = Some(self.output.as_path());
        if (self.boot || running == output) && profile == output {
            Ok(None)
        } else {
            Err("cannot tell why the switch did not finish, as it restarted island; the system journal has its output".to_owned())
        }
    }
}

#[cfg(test)]
#[path = "pending_test.rs"]
mod tests;
