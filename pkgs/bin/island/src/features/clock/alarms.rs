//! The alarms an event carries itself (`VALARM`): when each goes off and what it says.

use std::sync::Arc;

use icalendar::{Component, Event as Raw, Property};

use super::{
    events::{Occurrence, duration, plain},
    values::parameter,
    zones::{self, Zones, tzid},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Trigger {
    /// Seconds from the event's start, negative before it.
    Start(i64),
    /// Seconds from the event's end, negative before it.
    End(i64),
    /// An instant, whenever the event is.
    At(i64),
    Never,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Alarm {
    pub trigger: Trigger,
    pub description: Option<String>,
}

fn trigger(property: &Property, zones: &Zones) -> Option<Trigger> {
    let value = property.value().trim();
    if let Some(offset) = duration(value) {
        let from_end = parameter(property, "RELATED")
            .is_some_and(|related| related.eq_ignore_ascii_case("END"));
        return Some(if from_end {
            Trigger::End(offset)
        } else {
            Trigger::Start(offset)
        });
    }
    let wall = zones::wall(value)?;
    Some(Trigger::At(if value.ends_with('Z') {
        wall.and_utc().timestamp()
    } else {
        tzid(property)
            .map_or_else(|| zones.floating().clone(), |name| zones.get(name))
            .instant(wall)
    }))
}

/// Every alarm of the event, in the feed's order.
pub fn of(event: &Raw, zones: &Zones) -> Arc<[Alarm]> {
    event
        .components()
        .iter()
        .filter(|child| child.component_kind() == "VALARM")
        .filter_map(|alarm| {
            // Apple's way of saying an event has no alarm, with a trigger long past.
            let none = alarm
                .property_value("ACTION")
                .is_some_and(|action| action.trim().eq_ignore_ascii_case("NONE"));
            Some(Alarm {
                trigger: if none {
                    Trigger::Never
                } else {
                    trigger(alarm.properties().get("TRIGGER")?, zones)?
                },
                description: alarm
                    .get_description()
                    .map(plain)
                    .filter(|text| !text.is_empty()),
            })
        })
        .collect()
}

/// Leaves an alarm set to an instant with only one of a repeating event's times: the first to start
/// from then on, or else the last.
pub fn once(series: &mut [Occurrence]) {
    let mut instants: Vec<i64> = series
        .iter()
        .flat_map(|each| each.alarms.iter())
        .filter_map(|alarm| match alarm.trigger {
            Trigger::At(at) => Some(at),
            _ => None,
        })
        .collect();
    instants.sort_unstable();
    instants.dedup();
    for at in instants {
        let set = |alarm: &Alarm| alarm.trigger == Trigger::At(at);
        let mut holders: Vec<(i64, usize)> = series
            .iter()
            .enumerate()
            .filter(|(_, each)| each.alarms.iter().any(set))
            .map(|(index, each)| (each.when.starts(), index))
            .collect();
        holders.sort_unstable();
        let keeper = holders
            .iter()
            .find(|(starts, _)| *starts >= at)
            .or(holders.last())
            .copied();
        for holder in holders {
            if Some(holder) != keeper {
                let alarms = &mut series[holder.1].alarms;
                *alarms = alarms.iter().filter(|alarm| !set(alarm)).cloned().collect();
            }
        }
    }
}

#[cfg(test)]
#[path = "alarms_test.rs"]
mod tests;
