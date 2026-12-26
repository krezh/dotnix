use std::sync::mpsc::{self, Sender};

use futures::channel::oneshot;

use super::{
    commands::{self, Request},
    worker,
};
use crate::{
    control::{Reply, Report},
    features::{Feature, Feed, notice},
    resume, supervisor, time,
};

pub struct Reminders {
    messages: Sender<Message>,
}

pub(super) enum Message {
    Request(Request, oneshot::Sender<Result<Report, String>>),
    Reply(notice::Reply),
    Woke,
    Stop,
}

impl Drop for Reminders {
    fn drop(&mut self) {
        let _ = self.messages.send(Message::Stop);
    }
}

impl Reminders {
    pub(super) fn start(feed: Feed<()>) -> Self {
        let (messages, receiver) = mpsc::channel();
        supervisor::forward(
            "island-reminder-replies",
            notice::listen(Self::NAME),
            messages.clone(),
            Message::Reply,
        );
        let woke = messages.clone();
        resume::listen(move || {
            let _ = woke.send(Message::Woke);
        });
        feed.supervise(move |_| worker::run(&receiver));
        Self { messages }
    }

    pub(super) fn request(&self, args: &[&str]) -> Reply {
        let (send, answer) = oneshot::channel();
        match commands::parse(args, time::now_ms()) {
            Ok(request) => {
                let _ = self.messages.send(Message::Request(request, send));
            }
            Err(error) => {
                let _ = send.send(Err(error));
            }
        }
        Reply::Later(answer)
    }
}
