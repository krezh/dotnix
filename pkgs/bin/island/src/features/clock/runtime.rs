//! The clock's worker, reached through [`Clock`]: what the panel asks of it, and starting it.

use std::sync::mpsc::{self, Sender};

use super::{
    form::Changes,
    holidays,
    reminders::Remind,
    settings::Settings,
    state::State,
    view::{Add, View},
    worker,
};
use crate::{
    features::{Current, Feature, Feed, notice},
    online, resume, supervisor,
};

pub enum Request {
    /// A link pasted in the panel, checked before it is kept.
    Add {
        link: String,
        name: String,
        /// The one picked, if any.
        color: Option<&'static str>,
        /// Without one picked, and none said by the calendar itself.
        otherwise: &'static str,
    },
    /// Forgets the link being checked, and why the last one failed.
    StopAdding,
    /// A calendar added in the panel as it is to be, its link checked before that is kept.
    Edit(Changes),
    /// Forgets the change being checked, and why the last one failed.
    StopEditing,
    /// By its key; only a calendar added in the panel.
    Remove(String),
    Color(String, &'static str),
    Shown(String, bool),
    /// How a calendar reminds, by its key.
    Remind(String, Remind),
    /// This many minutes before a calendar's events picked, or no longer.
    RemindAt(String, u32),
    /// As [`Request::RemindAt`], for every calendar without its own.
    DefaultRemindAt(u32),
    Holidays(holidays::Ask),
    /// Every calendar fetched now.
    Sync,
    /// The clipboard's text, for the field being typed in.
    Paste,
}

#[derive(Clone)]
pub struct Clock {
    sender: Sender<worker::Message>,
    settings: Current<Settings>,
}

impl Clock {
    pub(super) fn reload(&self, settings: Option<&toml::Value>) {
        self.settings.set(settings);
        let _ = self.sender.send(worker::Message::Reloaded);
    }

    /// Gives up on a link when the card it was typed in was the one just closed.
    pub(super) fn add_closed(&self, before: Option<Add>) {
        if before == Some(Add::Calendar) {
            self.send(Request::StopAdding);
        }
    }

    /// Gives up on a change being checked when closing the row it was in ended it.
    pub(super) fn edit_closed(&self, before: bool, view: &View) {
        if before && !view.editing {
            self.send(Request::StopEditing);
        }
    }

    pub fn send(&self, request: Request) {
        let _ = self.sender.send(worker::Message::Request(request));
    }
}

pub(super) fn start(feed: Feed<State>) -> Clock {
    let settings: Current<Settings> = feed.current();
    let (sender, receiver) = mpsc::channel();
    let woke = sender.clone();
    resume::listen(move || {
        let _ = woke.send(worker::Message::Woke);
    });
    let online = sender.clone();
    online::listen(move || {
        let _ = online.send(worker::Message::Online);
    });
    supervisor::forward(
        "island-calendar-replies",
        notice::listen(Clock::NAME),
        sender.clone(),
        worker::Message::Reply,
    );
    let to_self = sender.clone();
    let latest = settings.clone();
    feed.supervise(move |feed| worker::run(feed, &latest, &to_self, &receiver));
    Clock { sender, settings }
}
