//! Picking how long before its events a calendar reminds, and the default for those without
//! their own.

use super::{
    parts::{config_chip, group, hint, labelled, said, section},
    reminders::Remind,
    runtime::{Clock, Request},
    state::{Calendar, Source},
    words,
};
use crate::{
    features::PanelCx,
    panel::{Block, Handler, Heading, Pick, Picks, Share, SharedString},
    theme::OVERLAY1,
};

/// In minutes, the shortest first.
const TIMES: [u32; 8] = [5, 10, 15, 30, 60, 120, 1_440, 10_080];
const PAD: f32 = 12.0;
const GAP: f32 = 8.0;

fn picks(picks: Vec<Pick>) -> Block {
    Block::Picks(Picks {
        share: Share::Even,
        picks,
    })
}

fn times(picked: &[u32], pick: impl Fn(u32) -> Handler) -> Block {
    picks(
        TIMES
            .iter()
            .map(|&minutes| Pick {
                label: words::lead(minutes).into(),
                detail: SharedString::default(),
                picked: picked.contains(&minutes),
                on_click: pick(minutes),
            })
            .collect(),
    )
}

/// How a calendar reminds, at the end of its row.
pub fn state(remind: &Remind) -> String {
    match remind {
        Remind::Default => "Default".to_owned(),
        Remind::Off => "No reminders".to_owned(),
        Remind::Before(minutes) => format!("{} before", words::leads(minutes)),
    }
}

/// How one calendar reminds, in its open row.
pub fn calendar(source: &Source, calendar: &Calendar, p: &PanelCx<'_>) -> Block {
    let remind = &source.reminders.value;
    if source.reminders.fixed {
        let words = match remind {
            Remind::Before(_) => state(remind),
            Remind::Default | Remind::Off => "None".to_owned(),
        };
        return labelled(
            "Reminders",
            vec![said(
                format!("calendar-remind-{}", source.key),
                format!("{words}, set in your config"),
            )],
        );
    }
    let whole = |label: &'static str, detail: String, to: Remind| {
        let key = source.key.clone();
        Pick {
            label: label.into(),
            detail: detail.into(),
            picked: *remind == to,
            on_click: p.call::<Clock>(move |clock| {
                clock.send(Request::Remind(key.clone(), to.clone()));
            }),
        }
    };
    let default = calendar
        .reminder
        .value
        .as_deref()
        .map_or_else(|| "off".to_owned(), words::leads);
    let own: &[u32] = match remind {
        Remind::Before(minutes) => minutes,
        Remind::Default | Remind::Off => &[],
    };
    labelled(
        "Reminders",
        vec![
            picks(vec![
                whole("Default", default, Remind::Default),
                whole("Off", String::new(), Remind::Off),
            ]),
            times(own, |minutes| {
                let key = source.key.clone();
                p.call::<Clock>(move |clock| {
                    clock.send(Request::RemindAt(key.clone(), minutes));
                })
            }),
        ],
    )
}

/// The default, for every calendar without its own.
pub fn defaults(calendar: &Calendar, p: &PanelCx<'_>) -> Block {
    let set = calendar.reminder.value.as_deref();
    let fixed = calendar.reminder.fixed;
    let control = if fixed {
        let words = set.map_or_else(
            || "Off".to_owned(),
            |minutes| format!("{} before", words::leads(minutes)),
        );
        said("calendar-remind-default".to_owned(), words)
    } else {
        times(set.unwrap_or_default(), |minutes| {
            p.call::<Clock>(move |clock| clock.send(Request::DefaultRemindAt(minutes)))
        })
    };
    let about = if set.is_some() {
        "An event's own alarms are used when it has any."
    } else {
        "Nothing picked, so no reminders by default."
    };
    section(
        Heading {
            chip: fixed.then(config_chip),
            ..Heading::new("Default reminders")
        },
        vec![group(
            "calendar-remind-defaults",
            PAD,
            GAP,
            vec![control, hint("calendar-remind-about", about, OVERLAY1)],
        )],
    )
}
