use std::{collections::BTreeMap, fs, path::PathBuf};

use tracing::{debug, warn};

use super::{filter::Spec, hub::HUB, wire::Home};

fn path() -> Option<PathBuf> {
    crate::paths::runtime().map(|runtime| runtime.join("log-levels.json"))
}

pub fn write(spec: &Spec) {
    let Some(path) = path() else {
        return;
    };
    let part = path.with_extension("part");
    let written = serde_json::to_string(&spec.levels())
        .map_err(std::io::Error::from)
        .and_then(|text| fs::write(&part, text))
        .and_then(|()| fs::rename(&part, &path));
    if let Err(error) = written {
        debug!("cannot tell the lock and the others what to log: {error}");
    }
}

pub fn read() -> Option<Spec> {
    let text = fs::read_to_string(path()?).ok()?;
    let levels: BTreeMap<String, String> = serde_json::from_str(&text).ok()?;
    Spec::exactly(&levels)
}

pub fn follow_config(spec: &str) {
    if HUB.levels().home == Home::Config
        && read().is_none()
        && let Err(error) = HUB.set(spec)
    {
        warn!(spec, "ignoring [log] level: {error}");
    }
}
