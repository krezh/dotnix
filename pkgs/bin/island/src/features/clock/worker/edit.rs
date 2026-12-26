use super::super::form::{Changes, SignIn};
use super::super::local;
use super::super::login::{Held, Login};
use super::super::state::{Fault, Setting};
use super::super::store;
use super::calendar::Worker;
use super::message::{Message, Task};
use super::source::{Link, Outcome, Parsed, retrieve};
use super::tracked::Tracked;
use crate::supervisor;
use std::time::{Duration, Instant};
use tracing::{info, warn};

impl Worker<'_> {
    pub(super) fn add(
        &mut self,
        link: &str,
        name: String,
        color: Option<&'static str>,
        otherwise: &'static str,
    ) {
        if !self.settings.allow_adding() || self.adding.busy {
            return;
        }
        let link = match Link::typed(link) {
            Ok(link) => link,
            Err(why) => {
                self.adding
                    .fail(Some(Fault::Link), format!("cannot use this link: {why}"));
                return;
            }
        };
        if self.tracked.iter().any(|each| each.link == link) {
            self.adding.fail(
                Some(Fault::Link),
                "cannot add this link: it is already a calendar".to_owned(),
            );
            return;
        }
        let number = self.adding.start();
        let task = Task::Add {
            name,
            color,
            otherwise,
        };
        self.check(number, link, None, task);
    }

    /// Changes a calendar added in the panel, once its link is found to lead to one.
    pub(super) fn edit(&mut self, changes: Changes) {
        if !self.settings.allow_adding() || self.editing.busy {
            return;
        }
        let Changes {
            key,
            name,
            link,
            every,
            sign_in,
        } = changes;
        let Some(each) = self
            .tracked
            .iter()
            .find(|each| each.key == key && each.added.is_some())
        else {
            return;
        };
        let link = match Link::typed(&link) {
            Ok(link) => link,
            Err(why) => return self.editing.fail(Some(Fault::Link), format!("{why}.")),
        };
        if self
            .tracked
            .iter()
            .any(|other| other.key != key && other.link == link)
        {
            return self.editing.fail(
                Some(Fault::Link),
                "cannot use this link: it is already a calendar".to_owned(),
            );
        }
        let login = match sign_in_with(sign_in, each.login.as_ref()) {
            Ok(Some(_)) if link.local().is_some() => {
                return self.editing.fail(
                    Some(Fault::Link),
                    "It is on this machine, so it takes no sign-in.".to_owned(),
                );
            }
            Ok(login) => login,
            Err((fault, why)) => return self.editing.fail(Some(fault), why.to_owned()),
        };
        let name = if name.is_empty() {
            each.name.clone()
        } else {
            name
        };
        let number = self.editing.start();
        let task = Task::Edit {
            key,
            name,
            every,
            login: login.clone(),
        };
        self.check(number, link, login, task);
    }

    fn check(&self, number: u64, link: Link, login: Option<Login>, task: Task) {
        let sender = self.sender.clone();
        supervisor::spawn("island-calendar-check", move || {
            let outcome = match retrieve(&link, login.as_ref(), None, None) {
                Outcome::Changed(parsed) => Ok(parsed),
                Outcome::Failed(failure) => Err(failure.words().to_owned()),
                Outcome::Unreadable(error) => Err(error),
                Outcome::Unchanged { .. } => Err("the server sent no calendar".to_owned()),
            };
            let _ = sender.send(Message::Checked {
                number,
                link,
                task,
                outcome,
            });
        });
    }

    /// Whether the answer was still waited for.
    pub(super) fn checked(
        &mut self,
        number: u64,
        link: Link,
        task: Task,
        outcome: Result<Parsed, String>,
    ) -> bool {
        let check = match &task {
            Task::Add { .. } => &mut self.adding,
            Task::Edit { .. } => &mut self.editing,
        };
        if !check.answered(number) {
            return false;
        }
        if !self.settings.allow_adding() {
            return true;
        }
        let outcome = outcome.map_err(|error| {
            if link.local().is_some() {
                error
            } else {
                format!("cannot fetch this link: {error}")
            }
        });
        match task {
            Task::Add {
                name,
                color,
                otherwise,
            } => match outcome {
                Ok(parsed) => self.added(link, &name, color, otherwise, parsed),
                Err(error) => self.adding.fail(Some(Fault::Link), error),
            },
            Task::Edit {
                key,
                name,
                every,
                login,
            } => self.edited(&key, name, link, every, login, outcome),
        }
        true
    }

    fn edited(
        &mut self,
        key: &str,
        name: String,
        link: Link,
        every: Option<u32>,
        login: Option<Login>,
        outcome: Result<Parsed, String>,
    ) {
        let Some(each) = self.tracked.iter_mut().find(|each| each.key == key) else {
            return;
        };
        let Some(id) = each.added else {
            return;
        };
        let moved = each.link != link || each.login != login;
        let parsed = match outcome {
            Ok(parsed) => Some(parsed),
            // The rest can change while what it was fetched from cannot be reached.
            Err(_) if !moved => None,
            Err(error) => return self.editing.fail(Some(Fault::Link), error),
        };
        if let Err(error) = store::edit(id, &name, &link.written(), every, login.as_ref()) {
            return self.editing.fail(None, error);
        }
        info!(calendar = name, "changed a calendar");
        each.name = name;
        each.fetch_every(every, &self.settings);
        if moved {
            if let Err(error) = store::forget_feed(key) {
                warn!("{error}");
            }
            each.move_to(link, login);
        }
        let now = Instant::now();
        match parsed {
            Some(parsed) => {
                each.listen(self.sender);
                each.take(parsed, now);
            }
            None => each.next = each.next.min(now + each.interval()),
        }
        self.editing.finish();
    }

    fn added(
        &mut self,
        link: Link,
        name: &str,
        color: Option<&'static str>,
        otherwise: &'static str,
        parsed: Parsed,
    ) {
        let name = Some(name.trim().to_owned())
            .filter(|name| !name.is_empty())
            .or_else(|| parsed.meta.name.clone())
            .or_else(|| local::name(link.local()?))
            .unwrap_or_else(|| link.place());
        let color = color.or(parsed.meta.color).unwrap_or(otherwise);
        let id = match store::add(&name, color, &link.written()) {
            Ok(id) => id,
            Err(error) => {
                self.adding.fail(None, error);
                return;
            }
        };
        let key = format!("added:{id}");
        info!(calendar = name, "added a calendar");
        let mut each = Tracked::new(
            key,
            name,
            link,
            Some(id),
            Setting::free(color),
            Setting::free(true),
            Duration::ZERO,
        );
        each.fetch_every(None, &self.settings);
        each.listen(self.sender);
        each.take(parsed, Instant::now());
        self.tracked.push(each);
        self.adding.finish();
    }
}

/// The login typed in the panel, its secret the one of `kept` unless another is typed.
fn sign_in_with(
    sign_in: SignIn,
    kept: Option<&Login>,
) -> Result<Option<Login>, (Fault, &'static str)> {
    Ok(match sign_in {
        SignIn::None => None,
        SignIn::Password(username, _) if username.is_empty() => {
            return Err((Fault::Username, "It needs a user name."));
        }
        SignIn::Password(username, typed) => {
            let kept = match kept {
                Some(Login::Password { password, .. }) => Some(password.clone()),
                _ => None,
            };
            let password = typed
                .map(Held::from)
                .or(kept)
                .ok_or((Fault::Secret, "It needs a password."))?;
            Some(Login::Password { username, password })
        }
        SignIn::Token(typed) => {
            let kept = match kept {
                Some(Login::Token(token)) => Some(token.clone()),
                _ => None,
            };
            let token = typed
                .map(Held::from)
                .or(kept)
                .ok_or((Fault::Secret, "It needs a token."))?;
            Some(Login::Token(token))
        }
    })
}

#[cfg(test)]
#[path = "edit_test.rs"]
mod tests;
