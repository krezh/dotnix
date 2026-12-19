use super::model::Notice;
use crate::features::ai::{Ai, state::State};
use crate::features::{
    Feature,
    notice::{self, Origin, Post},
};

/// What the notification center calls notices from here.
const SOURCE: &str = "AI";

/// The notices this feature has posted that the center still shows. One about a session holds
/// only while that session stays where it was when the notice went out: once it moves on or ends,
/// the notice is withdrawn.
#[derive(Default)]
pub(in crate::features::ai) struct Posted {
    /// Each key, with its session's step once known.
    keys: Vec<(String, Option<u64>)>,
}

fn session(key: &str) -> Option<&str> {
    key.strip_prefix("needs ")
        .or_else(|| key.strip_prefix("finished "))
}

impl Posted {
    /// Led by Jelly, which this feature lends under its name.
    pub(in crate::features::ai) fn send(&mut self, notices: Vec<Notice>) {
        for notice in notices {
            self.keys.retain(|(key, _)| *key != notice.key);
            self.keys.push((notice.key.clone(), None));
            let origin = Origin {
                feature: Ai::NAME.to_owned(),
                source: SOURCE.to_owned(),
                key: notice.key,
            };
            notice::post(Post::Show(notice::Notice {
                critical: notice.critical,
                lead: true,
                mood: Some(notice.feeling.name().to_owned()),
                ..notice::Notice::new(origin, notice.app, notice.title, notice.body)
            }));
        }
    }

    /// Withdraws those whose session has moved on since.
    pub(in crate::features::ai) fn keep(&mut self, state: &State) {
        let before = self.keys.len();
        self.keys.retain_mut(|(key, seen)| {
            let Some(id) = session(key) else {
                return true;
            };
            let Some(found) = state.sessions.iter().find(|known| known.id == id) else {
                return false;
            };
            *seen.get_or_insert(found.seq) == found.seq
        });
        if self.keys.len() != before {
            notice::post(Post::Keep {
                feature: Ai::NAME.to_owned(),
                keys: self.keys.iter().map(|(key, _)| key.clone()).collect(),
            });
        }
    }
}

#[cfg(test)]
#[path = "notify_test.rs"]
mod tests;
