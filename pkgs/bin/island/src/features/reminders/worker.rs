//! One worker serializes commands and alarms, including reminders missed while island was stopped.

use std::{
    collections::HashSet,
    sync::mpsc::{Receiver, RecvTimeoutError},
    time::Duration,
};

use rusqlite::Connection;
use tracing::warn;

use super::{
    Reminders,
    commands::Request,
    runtime::Message,
    store::{self, DB},
};
use crate::{
    control::{Report, Row},
    features::{
        Feature,
        notice::{self, Post, Reply},
    },
    supervisor::Ended,
    time,
};

// Posting only queues a notice in memory. Keep the durable row until dismissal
// and suppress repeat pop-ups for the same reminder within this session.
#[derive(Default)]
pub(super) struct Worker {
    shown: HashSet<i64>,
    dismissed: Vec<i64>,
}

impl Worker {
    fn answer(&mut self, request: Request) -> Result<Report, String> {
        match request {
            Request::Add { due_ms, message } => {
                let reminder = DB.with("save reminder", |db| store::add(db, due_ms, message))?;
                Ok(Report::did(reminder.row()))
            }
            Request::Cancel(id) => {
                if !DB.with("cancel reminder", |db| store::remove(db, id))? {
                    return Err(format!("no pending reminder {id}"));
                }
                if self.shown.remove(&id) {
                    notice::post(Post::Keep {
                        feature: Reminders::NAME.into(),
                        keys: self.shown.iter().map(i64::to_string).collect(),
                    });
                }
                Ok(Report::did(Row::said(format!("Cancelled reminder {id}"))))
            }
            Request::List => {
                let pending = DB.with("list reminders", store::list)?;
                let mut rows: Vec<_> = pending
                    .iter()
                    .filter(|reminder| !self.dismissed.contains(&reminder.id))
                    .map(|reminder| reminder.row())
                    .collect();
                if rows.is_empty() {
                    rows.push(Row::said("No pending reminders"));
                }
                Ok(Report::shows(rows))
            }
        }
    }

    pub(super) fn dismiss(&mut self, key: &str) {
        if let Ok(id) = key.parse()
            && self.shown.contains(&id)
            && !self.dismissed.contains(&id)
        {
            self.dismissed.push(id);
        }
    }

    pub(super) fn check(
        &mut self,
        db: &Connection,
        now: i64,
        mut post: impl FnMut(Post),
    ) -> rusqlite::Result<Option<i64>> {
        let next = store::due(db, now, |reminder| {
            if self.shown.insert(reminder.id) {
                post(Post::Show(reminder.notice()));
            }
        })?;
        while let Some(&id) = self.dismissed.last() {
            store::remove(db, id)?;
            self.dismissed.pop();
            self.shown.remove(&id);
        }
        Ok(next)
    }
}

// Resume wakes us directly. Recheck the wall clock for manual changes without polling storage.
fn wait(messages: &Receiver<Message>, due: Option<i64>) -> Result<Message, RecvTimeoutError> {
    let Some(due) = due else {
        return messages.recv().map_err(|_| RecvTimeoutError::Disconnected);
    };
    loop {
        let left = due.saturating_sub(time::now_ms());
        if left <= 0 {
            return Err(RecvTimeoutError::Timeout);
        }
        match messages.recv_timeout(Duration::from_millis(left.min(60_000) as u64)) {
            Err(RecvTimeoutError::Timeout) => continue,
            result => return result,
        }
    }
}

pub(super) fn run(messages: &Receiver<Message>) -> Ended {
    let mut worker = Worker::default();
    loop {
        let next = DB.with("check reminders", |db| {
            worker.check(db, time::now_ms(), notice::post)
        });
        let message = match next {
            Ok(due) => wait(messages, due),
            Err(error) => {
                warn!("{error}");
                messages.recv_timeout(Duration::from_secs(30))
            }
        };
        match message {
            Ok(Message::Request(request, answer_to)) => {
                let _ = answer_to.send(worker.answer(request));
            }
            Ok(Message::Reply(Reply::Dismissed(key))) => worker.dismiss(&key),
            Ok(Message::Reply(_) | Message::Woke) | Err(RecvTimeoutError::Timeout) => {}
            Ok(Message::Stop) | Err(RecvTimeoutError::Disconnected) => return Ended::Unwanted,
        }
    }
}
