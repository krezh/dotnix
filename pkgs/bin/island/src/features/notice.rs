//! Notifications a feature hands the notification center itself, rather than sending island one
//! over D-Bus, and what the center tells the feature back about them.

use std::{
    collections::HashMap,
    sync::{
        Mutex, OnceLock,
        mpsc::{self, Receiver, Sender},
    },
    time::SystemTime,
};

use crate::sync::lock;

/// Who posted a notification: the feature, the name its source goes by in the panel, and the
/// feature's own name for it, which a later post under the same key replaces.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Origin {
    pub feature: String,
    pub source: String,
    pub key: String,
}

#[derive(Clone, Debug)]
pub struct Notice {
    pub origin: Origin,
    pub app: String,
    pub title: String,
    pub body: String,
    pub critical: bool,
    /// After the time in its overline, such as a priority.
    pub detail: Option<String>,
    /// Names its source in its overline, after the app.
    pub via: bool,
    /// Led by the mark its feature lends, rather than the app's letter.
    pub lead: bool,
    pub mood: Option<String>,
    pub icon: Option<String>,
    pub actions: Vec<NoticeAction>,
    pub received: SystemTime,
    /// There before island heard of it, such as messages waiting on a server: it waits with what
    /// was missed rather than popping up.
    pub quiet: bool,
    pub transient: bool,
}

/// The most of a notification's title and body island keeps, in bytes. Anyone on the bus or a
/// server can send one, and all of it would be parsed and shaped on the drawing thread; a card
/// shows far less than this.
pub const TITLE_MOST: usize = 1024;
pub const BODY_MOST: usize = 8 * 1024;

/// `text` cut to at most `most` bytes, at a character's edge.
pub fn bounded(mut text: String, most: usize) -> String {
    if text.len() > most {
        text.truncate(text.floor_char_boundary(most));
    }
    text
}

impl Notice {
    pub fn new(
        origin: Origin,
        app: impl Into<String>,
        title: impl Into<String>,
        body: impl Into<String>,
    ) -> Self {
        Self {
            origin,
            app: bounded(app.into(), TITLE_MOST),
            title: bounded(title.into(), TITLE_MOST),
            body: bounded(body.into(), BODY_MOST),
            critical: false,
            detail: None,
            via: false,
            lead: false,
            mood: None,
            icon: None,
            actions: Vec::new(),
            received: SystemTime::now(),
            quiet: false,
            transient: false,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NoticeAction {
    /// `default` is clicking the notification.
    pub key: String,
    pub label: String,
    /// A panel, by name, and its view, that it opens, such as the session it is about.
    pub opens: Option<(String, String)>,
    /// Lit, as the one most likely wanted.
    pub main: bool,
}

/// Why a source cannot deliver now: what is wrong, and more about it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Trouble {
    pub title: String,
    pub detail: String,
}

pub enum Post {
    Show(Notice),
    /// Every one the feature still has; the others go.
    Keep {
        feature: String,
        keys: Vec<String>,
    },
    /// Shown above the list, with a way to retry; `None` once it can deliver again.
    Trouble {
        feature: String,
        trouble: Option<Trouble>,
    },
}

pub enum Reply {
    /// Dismissed or cleared, so the feature can let go of it too.
    Dismissed(String),
    /// Its key and the action's.
    Action(String, String),
    /// The notification center opened, so a feature can check what it posted is still current.
    Looked,
    /// Asked to try again at once after a trouble.
    Retry,
}

struct Inbox {
    posts: Sender<Post>,
    unread: Mutex<Option<Receiver<Post>>>,
    replies: Mutex<HashMap<String, Sender<Reply>>>,
}

fn inbox() -> &'static Inbox {
    static INBOX: OnceLock<Inbox> = OnceLock::new();
    INBOX.get_or_init(|| {
        let (posts, unread) = mpsc::channel();
        Inbox {
            posts,
            unread: Mutex::new(Some(unread)),
            replies: Mutex::default(),
        }
    })
}

/// Kept until the center takes them, so one posted before it starts still arrives.
pub fn post(post: Post) {
    let _ = inbox().posts.send(post);
}

/// The center's, once.
pub fn take() -> Option<Receiver<Post>> {
    lock(&inbox().unread).take()
}

/// What the center tells `feature`; a later call replaces the earlier one.
pub fn listen(feature: &str) -> Receiver<Reply> {
    let (sender, replies) = mpsc::channel();
    lock(&inbox().replies).insert(feature.to_owned(), sender);
    replies
}

pub fn reply(feature: &str, reply: Reply) {
    if let Some(listener) = lock(&inbox().replies).get(feature) {
        let _ = listener.send(reply);
    }
}

pub fn looked() {
    for listener in lock(&inbox().replies).values() {
        let _ = listener.send(Reply::Looked);
    }
}
