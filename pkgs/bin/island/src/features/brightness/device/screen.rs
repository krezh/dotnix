use super::{
    backlight::{self, Backlight},
    connector::connectors,
    ddc::{self, Monitor},
};
pub(in crate::features::brightness) struct Screen {
    pub(in crate::features::brightness) name: String,
    /// Such as the monitor's model; may be empty.
    pub(in crate::features::brightness) model: String,
    pub(super) output: Output,
}

pub(super) enum Output {
    Backlight(Backlight),
    Ddc(Monitor),
}

impl Screen {
    pub(in crate::features::brightness) fn read(&mut self) -> Option<f32> {
        match &mut self.output {
            Output::Backlight(panel) => panel.read(),
            Output::Ddc(monitor) => monitor.read(&self.name),
        }
    }

    pub(in crate::features::brightness) fn write(&mut self, level: f32) -> Option<f32> {
        match &mut self.output {
            Output::Backlight(panel) => panel.write(level),
            Output::Ddc(monitor) => monitor.write(&self.name, level),
        }
    }
    pub(in crate::features::brightness) fn is_backlight(&self) -> bool {
        matches!(self.output, Output::Backlight(_))
    }
}

/// Every screen there is, the backlight first. Slow with monitors, which answer DDC/CI slowly.
pub(in crate::features::brightness) fn find() -> Vec<Screen> {
    let connectors = connectors();
    backlight::find(&connectors)
        .into_iter()
        .chain(ddc::find(&connectors))
        .collect()
}
