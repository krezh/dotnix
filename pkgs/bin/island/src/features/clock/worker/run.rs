use super::super::holidays;
use super::super::runtime::Request;
use super::super::settings::Settings;
use super::super::state::State;
use super::super::store;
use super::calendar::{READ_AGAIN, Worker};
use super::message::Message;
use crate::features::{Current, Feed};
use crate::paste;
use crate::supervisor::{self, Ended};
use chrono::Local;
use chrono::Timelike;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender};
use std::time::{Duration, Instant};
use tracing::{debug, warn};

/// How long after the minute turns the clock moves, so it never shows the minute before.
const LATE: Duration = Duration::from_millis(5);

fn until_next_minute() -> Duration {
    let now = Local::now();
    let into = Duration::from_secs(now.second().into())
        + Duration::from_nanos(now.nanosecond().min(999_999_999).into());
    Duration::from_secs(60).saturating_sub(into) + LATE
}

impl Worker<'_> {
    fn request(&mut self, request: Request) {
        match request {
            Request::Add {
                link,
                name,
                color,
                otherwise,
            } => self.add(&link, name, color, otherwise),
            Request::StopAdding => self.adding.stop(),
            Request::Edit(changes) => self.edit(changes),
            Request::StopEditing => self.editing.stop(),
            Request::Remove(key) => {
                let Some(index) = self.tracked.iter().position(|each| each.key == key) else {
                    return;
                };
                let Some(id) = self.tracked[index].added else {
                    return;
                };
                match store::remove(id, &key) {
                    Ok(()) => {
                        self.tracked.remove(index);
                    }
                    Err(error) => warn!("{error}"),
                }
            }
            Request::Color(key, color) => {
                let Some(each) = self.tracked.iter_mut().find(|each| each.key == key) else {
                    return;
                };
                let added = each.added;
                each.default_color = None;
                each.color.change(color, |color| match added {
                    Some(id) => store::set_added_color(id, color),
                    None => store::set_color(&key, color),
                });
            }
            Request::Shown(key, shown) => {
                let Some(each) = self.tracked.iter_mut().find(|each| each.key == key) else {
                    return;
                };
                each.shown
                    .change(shown, |shown| store::set_shown(&key, *shown));
            }
            Request::Remind(key, remind) => self.set_remind(&key, |_| remind),
            Request::RemindAt(key, minutes) => self.set_remind(&key, |now| now.toggled(minutes)),
            Request::DefaultRemindAt(minutes) => self.default_remind_at(minutes),
            Request::Holidays(ask) => holidays::ask(&mut self.holidays, ask),
            Request::Sync => self.sync_now(),
            Request::Paste => {
                let sender = self.sender.clone();
                supervisor::spawn("island-paste", move || {
                    let _ = sender.send(Message::Pasted(paste::text()));
                });
            }
        }
    }
}

pub fn run(
    feed: &Feed<State>,
    settings: &Current<Settings>,
    sender: &Sender<Message>,
    receiver: &Receiver<Message>,
) -> Ended {
    let mut worker = Worker::new(settings.get(), sender);
    if !feed.publish(worker.state()) {
        return Ended::Unwanted;
    }
    let mut next_minute = Instant::now() + until_next_minute();
    loop {
        let calendars = worker.settings.enabled();
        if calendars {
            worker.start_due();
        }
        let deadline = [
            Some(next_minute),
            calendars.then(|| worker.next_fetch()).flatten(),
            calendars.then(|| worker.next_reminder()).flatten(),
            calendars.then_some(worker.read_again).flatten(),
        ]
        .into_iter()
        .flatten()
        .min()
        .unwrap_or(next_minute);
        let message =
            match receiver.recv_timeout(deadline.saturating_duration_since(Instant::now())) {
                Ok(message) => Some(message),
                Err(RecvTimeoutError::Timeout) => None,
                Err(RecvTimeoutError::Disconnected) => return Ended::Unwanted,
            };
        let before = worker.calendar.clone();
        let mut changed = false;
        match message {
            None => {}
            Some(Message::Woke) => {
                next_minute = Instant::now();
                worker.sync_now();
            }
            Some(Message::Online) => worker.sync_unreachable(),
            Some(Message::Reloaded) => {
                worker.reload(settings.get());
                changed = true;
            }
            Some(message) if !calendars => drop(message),
            Some(Message::Request(request)) => {
                worker.request(request);
                changed = true;
            }
            Some(Message::Fetched {
                key,
                generation,
                outcome,
            }) => {
                worker.fetched(&key, generation, outcome);
                changed = true;
            }
            Some(Message::Checked {
                number,
                link,
                task,
                outcome,
            }) => {
                changed = worker.checked(number, link, task, outcome);
            }
            Some(Message::Touched(key)) => worker.touched(&key),
            Some(Message::Pasted(text)) => match text {
                Ok(text) => {
                    let number = worker.pasted.as_ref().map_or(1, |(number, _)| number + 1);
                    worker.pasted = Some((number, text));
                    changed = true;
                }
                Err(error) => debug!("cannot paste: {error}"),
            },
            Some(Message::Reply(reply)) => worker.replied(reply),
        }
        if calendars && worker.read_again.is_some_and(|at| at <= Instant::now()) {
            if store::choices().is_ok() {
                worker.reload(worker.settings.clone());
                changed = true;
            } else {
                worker.read_again = Some(Instant::now() + READ_AGAIN);
            }
        }
        if changed {
            worker.rebuild();
        }
        if worker.settings.enabled() {
            worker.remind();
        }
        let ticked = Instant::now() >= next_minute;
        if ticked {
            next_minute = Instant::now() + until_next_minute();
        }
        if (ticked || worker.calendar != before) && !feed.publish(worker.state()) {
            return Ended::Unwanted;
        }
    }
}
