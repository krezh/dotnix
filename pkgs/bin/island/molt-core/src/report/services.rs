//! The services a switch would touch, parsed from `switch-to-configuration dry-activate` output.

use crate::units::Hue;

/// What `switch-to-configuration dry-activate` says it would do to a unit.
///
/// Declaration order is display order and indexes `ALL`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ServiceAction {
    Restart,
    Start,
    Stop,
    Reload,
    /// Changed units the switch deliberately keeps running (`would NOT stop …`).
    LeftRunning,
}

impl ServiceAction {
    pub const ALL: [Self; 5] = [
        Self::Restart,
        Self::Start,
        Self::Stop,
        Self::Reload,
        Self::LeftRunning,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Restart => "Restart",
            Self::Start => "Start",
            Self::Stop => "Stop",
            Self::Reload => "Reload",
            Self::LeftRunning => "Left running",
        }
    }

    /// The colour this action's header and unit chips are drawn in.
    pub const fn hue(self) -> Hue {
        match self {
            Self::Restart => Hue::Yellow,
            Self::Start => Hue::Green,
            Self::Stop => Hue::Red,
            Self::Reload => Hue::Blue,
            Self::LeftRunning => Hue::Overlay,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ServiceUnit {
    pub name: String,
    pub user: bool,
}

impl ServiceUnit {
    pub fn display_name(&self) -> &str {
        self.name.strip_suffix(".service").unwrap_or(&self.name)
    }
}

#[derive(Debug, PartialEq, Eq)]
pub struct ServiceGroup {
    pub action: ServiceAction,
    pub units: Vec<ServiceUnit>,
}

/// Groups dry-activate output by action, in `ServiceAction::ALL` order, omitting empty groups.
/// Lines that name no units (activation script output, notices) are ignored.
pub fn service_impact(lines: &[String]) -> Vec<ServiceGroup> {
    let mut groups = ServiceAction::ALL.map(|action| ServiceGroup {
        action,
        units: Vec::new(),
    });
    for line in lines {
        let Some((action, units)) = service_line(line) else {
            continue;
        };
        let group = &mut groups[action as usize];
        for unit in units {
            if !group.units.contains(&unit) {
                group.units.push(unit);
            }
        }
    }
    groups
        .into_iter()
        .filter(|group| !group.units.is_empty())
        .collect()
}

fn service_line(line: &str) -> Option<(ServiceAction, Vec<ServiceUnit>)> {
    let rest = line.trim().strip_prefix("would ")?;
    if rest.trim_end_matches('.') == "restart systemd" {
        let unit = ServiceUnit {
            name: "systemd".to_owned(),
            user: false,
        };
        return Some((ServiceAction::Restart, vec![unit]));
    }
    let (action, rest) = [
        ("NOT stop ", ServiceAction::LeftRunning),
        ("NOT restart ", ServiceAction::LeftRunning),
        ("stop ", ServiceAction::Stop),
        ("restart ", ServiceAction::Restart),
        ("reload ", ServiceAction::Reload),
        ("start ", ServiceAction::Start),
    ]
    .into_iter()
    .find_map(|(prefix, action)| rest.strip_prefix(prefix).map(|rest| (action, rest)))?;
    let (kind, units) = rest.strip_prefix("the following ")?.split_once(':')?;
    let mut words = kind.split_whitespace();
    if !words.clone().any(|word| word == "units") {
        return None;
    }
    let user = words.any(|word| word == "user");
    let units = units
        .split(',')
        .map(str::trim)
        .filter(|unit| !unit.is_empty())
        .map(|unit| ServiceUnit {
            name: unit.to_owned(),
            user,
        })
        .collect::<Vec<_>>();
    (!units.is_empty()).then_some((action, units))
}

#[cfg(test)]
#[path = "services_test.rs"]
mod tests;
