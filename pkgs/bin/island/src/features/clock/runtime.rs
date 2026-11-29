//! The clock's worker, reached through [`Clock`]: what the panel asks of it, and starting it.

use std::sync::mpsc::{self, Sender};

use super::{settings::Settings, state::State, worker};
use crate::{
    features::{Feature, Feed, notice},
    resume, supervisor,
};

pub enum Request {
    /// A link pasted in the panel, checked before it is kept.
    Add {
        link: String,
        name: String,
        color: &'static str,
    },
    /// By its key; only a calendar added in the panel.
    Remove(String),
    Color(String, &'static str),
    Shown(String, bool),
    /// Minutes before an event, or no reminders.
    Reminder(Option<u32>),
    /// Every calendar fetched now.
    Sync,
    /// The clipboard's text, for the field being typed in.
    Paste,
}

#[derive(Clone)]
pub struct Clock {
    sender: Sender<worker::Message>,
}

impl Clock {
    pub fn send(&self, request: Request) {
        let _ = self.sender.send(worker::Message::Request(request));
    }
}

pub(super) fn start(feed: Feed<State>) -> Clock {
    let settings: Settings = feed.settings();
    let (sender, receiver) = mpsc::channel();
    let woke = sender.clone();
    resume::listen(move || {
        let _ = woke.send(worker::Message::Woke);
    });
    if settings.enabled() {
        let replies = notice::listen(Clock::NAME);
        supervisor::forward(
            "island-calendar-replies",
            replies,
            sender.clone(),
            worker::Message::Reply,
        );
    }
    let to_self = sender.clone();
    feed.supervise(move |feed| worker::run(feed, &settings, &to_self, &receiver));
    Clock { sender }
}
