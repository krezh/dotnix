use std::collections::BTreeMap;

use serde::Deserialize;

use crate::{features::parse_settings, palette};

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub(super) struct Settings {
    /// A color by name for each special workspace, such as `music = "peach"`; one left out takes
    /// the color its name always takes.
    pub(super) special_colors: BTreeMap<String, String>,
}

impl Settings {
    /// Each special workspace's color.
    pub(super) fn colors(&self) -> BTreeMap<String, u32> {
        self.special_colors
            .iter()
            .filter_map(|(name, color)| Some((name.clone(), palette::color(color)?)))
            .collect()
    }
}

pub(super) fn check(settings: &toml::Value) -> Result<(), String> {
    let settings: Settings = parse_settings(settings)?;
    for (name, color) in &settings.special_colors {
        if palette::color(color).is_none() {
            return Err(format!(
                "special workspace {name:?} has color {color:?}; pick one of {}",
                palette::NAMES.join(", ")
            ));
        }
    }
    Ok(())
}
