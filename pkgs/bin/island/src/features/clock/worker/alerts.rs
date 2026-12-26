use super::super::reminders::{self, JOIN, MAPS, Remind, Reminder};
use super::super::runtime::Clock;
use super::super::store;
use super::calendar::Worker;
use crate::features::Feature;
use crate::features::notice::{self, Post, Reply};
use crate::launch;
use crate::time;
use std::time::{Duration, Instant};
use tracing::{debug, warn};

/// How long a snoozed reminder waits for its calendar when that is not read yet.
const WAIT_SECONDS: i64 = 60;

impl Worker<'_> {
    pub(super) fn set_remind(&mut self, key: &str, change: impl FnOnce(&Remind) -> Remind) {
        let Some(each) = self.tracked.iter_mut().find(|each| each.key == key) else {
            return;
        };
        if each.reminders.fixed() {
            return;
        }
        let remind = change(&each.remind);
        match store::set_reminders(key, &remind) {
            Ok(()) => {
                each.remind = remind;
                self.passed_over = true;
            }
            Err(error) => warn!("{error}"),
        }
    }

    pub(super) fn default_remind_at(&mut self, minutes: u32) {
        let now = self
            .reminder
            .value
            .clone()
            .map_or(Remind::Off, Remind::Before);
        // Nothing is left to fall back on, so without any time there are no reminders.
        let (value, written) = match now.toggled(minutes) {
            Remind::Before(minutes) => (Some(minutes.clone()), Remind::Before(minutes).written()),
            Remind::Default | Remind::Off => (None, Remind::Off.written()),
        };
        self.reminder.change(value, |_| {
            store::set_pref(store::REMINDER, &written.unwrap_or_default())
        });
        self.passed_over = true;
    }

    pub(super) fn replied(&mut self, reply: Reply) {
        let Reply::Action(key, action) = reply else {
            return;
        };
        let Some(Reminder { event, .. }) = Reminder::find(&self.calendar.events, &key) else {
            return;
        };
        match action.as_str() {
            JOIN => {
                if let Some(link) = event.about.links.meeting() {
                    launch::open(link, "the event's meeting");
                }
            }
            MAPS => {
                if let Some(map) = self.calendar.map(event) {
                    launch::open(&map, "the event's location");
                }
            }
            action => {
                let Some(seconds) = reminders::snooze(action) else {
                    return;
                };
                let until = time::now() + seconds;
                if let Err(error) = store::snooze(&key, until) {
                    warn!("{error}");
                }
                self.snoozed.retain(|(_, snoozed)| *snoozed != key);
                self.snoozed.push((until, key));
                notice::post(Post::Keep {
                    feature: Clock::NAME.to_owned(),
                    keys: self.posted_keys(),
                });
            }
        }
    }

    /// The reminders still shown, so a snoozed one leaves the notification center.
    pub(super) fn posted_keys(&self) -> Vec<String> {
        self.reminded
            .iter()
            .filter(|key| !self.snoozed.iter().any(|(_, snoozed)| snoozed == *key))
            .cloned()
            .collect()
    }

    /// Whether the reminder is of a calendar still to be read since island started.
    fn waits_for(&self, key: &str) -> bool {
        self.tracked.iter().any(|each| {
            each.synced.is_none()
                && key
                    .strip_prefix(each.key.as_str())
                    .is_some_and(|rest| rest.starts_with('|'))
        })
    }

    pub(super) fn given(&mut self, key: String) {
        if let Err(error) = store::remind(&key) {
            debug!("{error}");
        }
        self.reminded.insert(key);
    }

    /// Gives every reminder due by now.
    pub(super) fn remind(&mut self) {
        let now = time::now();
        let calendar = self.calendar.clone();
        let mut due: Vec<Reminder<'_>> =
            reminders::due(&calendar.events, &self.leads, self.checked, now)
                .into_iter()
                .filter(|reminder| !self.reminded.contains(&reminder.key()))
                .collect();
        let passed_over = std::mem::take(&mut self.passed_over);
        let late = if self.read_again.is_none() {
            reminders::late(&calendar.events, &self.leads, now)
        } else {
            Vec::new()
        };
        for reminder in late {
            let key = reminder.key();
            if self.reminded.contains(&key)
                || due.contains(&reminder)
                || self.snoozed.iter().any(|(_, snoozed)| *snoozed == key)
            {
                continue;
            }
            if passed_over {
                self.given(key);
            } else {
                due.push(reminder);
            }
        }
        let (woken, waiting): (Vec<_>, Vec<_>) =
            self.snoozed.drain(..).partition(|(at, _)| *at <= now);
        self.snoozed = waiting;
        for (_, key) in woken {
            if self.waits_for(&key) {
                self.snoozed.push((now + WAIT_SECONDS, key));
                continue;
            }
            if let Err(error) = store::unsnooze(&key) {
                warn!("{error}");
            }
            if let Some(reminder) = Reminder::find(&calendar.events, &key)
                && reminder.stands(now)
            {
                due.push(reminder);
            }
        }
        self.checked = now;
        for reminder in due {
            self.given(reminder.key());
            let mut notice = reminders::notice(&reminder, &calendar, Clock::NAME, now);
            notice.quiet = !reminder.stands(now);
            notice::post(Post::Show(notice));
        }
    }

    pub(super) fn next_reminder(&self) -> Option<Instant> {
        let now = time::now();
        let next = reminders::next(&self.calendar.events, &self.leads, self.checked)
            .into_iter()
            .chain(self.snoozed.iter().map(|(at, _)| *at))
            .min()?;
        let wait = u64::try_from((next - now).max(0)).unwrap_or(0);
        Some(Instant::now() + Duration::from_secs(wait))
    }
}
