use std::{
    collections::HashMap,
    fs,
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
        mpsc::{self, Receiver, RecvTimeoutError, Sender},
    },
    time::{Duration, Instant, SystemTime},
};

use futures::channel::oneshot;
use tracing::{debug, info, warn};

use super::{
    engine::{self, Order},
    files, notices,
    queue::{AT_ONCE, Entry, Queue},
    settings::Settings,
    state::{Adding, Stage, State},
    store::{self, Store},
};
use crate::{
    control::{Report, Row, Shown},
    features::{
        Current, Feature, Feed,
        notice::{self, Reply},
    },
    paste, paths,
    running::{Running, Said},
    supervisor::{self, Ended},
    sync::{Watchers, Watching},
    time,
};

/// Between tries to open the database, which stays shut until the keyring is unlocked.
const REMEMBER_MIN: Duration = Duration::from_secs(4);
const REMEMBER_MAX: Duration = Duration::from_secs(60);

pub(super) type Answer = oneshot::Sender<Result<Report, String>>;

#[derive(Debug)]
pub(super) enum Request {
    /// A link checked before; one typed into the field has nobody waiting for the answer.
    Add(String, Option<Answer>),
    Pause(u64),
    Resume(u64),
    Retry(u64),
    /// Takes it off the list, stopping it first if it runs; only a finished file stays.
    Remove(u64),
    ClearFinished,
    Open(u64),
    Show(u64),
    Paste,
    /// The panel opened.
    Look,
}

enum Message {
    Request(Request),
    Reply(Reply),
    Pasted(Result<String, String>),
    Reloaded,
    /// From the engine of this number, running for this download.
    Said(u64, u64, Said),
}

pub struct Downloads {
    sender: Sender<Message>,
    settings: Current<Settings>,
    watchers: Watchers,
}

impl Downloads {
    pub(super) fn start(feed: Feed<State>) -> Self {
        let settings: Current<Settings> = feed.current();
        let watchers = Watchers::default();
        let (sender, receiver) = mpsc::channel();
        supervisor::forward(
            "island-download-replies",
            notice::listen(Self::NAME),
            sender.clone(),
            Message::Reply,
        );
        let (latest, watched, own) = (settings.clone(), watchers.clone(), sender.clone());
        feed.supervise(move |feed| {
            Worker {
                settings: latest.clone(),
                watchers: watched.clone(),
                sender: own.clone(),
                records: paths::state().map(|state| state.join("downloads")),
                runs: HashMap::new(),
                queue: Queue::default(),
                store: Store::default(),
                remembered: false,
                remember_at: Some(Instant::now()),
                remember_in: REMEMBER_MIN,
                adding: Adding::default(),
                pasted: None,
            }
            .run(feed, &receiver)
        });
        Self {
            sender,
            settings,
            watchers,
        }
    }

    pub(super) fn reload(&self, settings: Option<&toml::Value>) {
        self.settings.set(settings);
        let _ = self.sender.send(Message::Reloaded);
    }

    pub(super) fn request(&self, request: Request) {
        let _ = self.sender.send(Message::Request(request));
    }

    /// Held while the panel is open.
    pub(super) fn watch(&self) -> Watching {
        self.watchers.watch(|| {})
    }
}

/// One engine at work, stopped when let go of.
struct Run {
    number: u64,
    engine: Running,
    asked: bool,
    /// Taken off the list, so what it leaves is removed once it has ended.
    removed: Option<Entry>,
}

struct Worker {
    settings: Current<Settings>,
    watchers: Watchers,
    sender: Sender<Message>,
    /// A folder for each download's record, by its id.
    records: Option<PathBuf>,
    runs: HashMap<u64, Run>,
    queue: Queue,
    store: Store,
    /// What was there before island started is on the list.
    remembered: bool,
    /// When to try the database again.
    remember_at: Option<Instant>,
    remember_in: Duration,
    adding: Adding,
    pasted: Option<(u64, String)>,
}

impl Worker {
    fn run(mut self, feed: &Feed<State>, receiver: &Receiver<Message>) -> Ended {
        let mut last = None;
        loop {
            self.remember();
            self.start_waiting();
            let state = self.state();
            if last.as_ref() != Some(&state) {
                if !feed.publish(state.clone()) {
                    return Ended::Unwanted;
                }
                last = Some(state);
            }
            let message = match self.remember_at {
                Some(at) => receiver.recv_timeout(at.saturating_duration_since(Instant::now())),
                None => receiver.recv().map_err(|_| RecvTimeoutError::Disconnected),
            };
            match message {
                Ok(message) => self.take(message),
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return Ended::Unwanted,
            }
        }
    }

    fn state(&self) -> State {
        State {
            enabled: self.settings.get().is_enabled(),
            downloads: Arc::new(self.queue.downloads()),
            adding: self.adding.clone(),
            pasted: self.pasted.clone(),
        }
    }

    /// Reads the list once, and then writes what changed in it. Downloads work without it, and
    /// are then only forgotten when island ends.
    fn remember(&mut self) {
        if self.remember_at.is_some_and(|at| Instant::now() < at) {
            return;
        }
        let done = if self.remembered {
            Ok(())
        } else {
            self.store.load().map(|kept| {
                self.queue.restore(kept);
                self.queue.look();
                self.remembered = true;
                self.forget_strays();
            })
        };
        if self.remembered {
            for id in store::surplus(&self.queue.entries) {
                self.queue.remove(id);
            }
        }
        match done.and_then(|()| self.store.save(&self.queue.entries)) {
            Ok(()) => {
                self.remember_at = None;
                self.remember_in = REMEMBER_MIN;
            }
            Err(error) => {
                if self.remember_in == REMEMBER_MIN {
                    warn!("cannot remember downloads yet: {error}");
                }
                self.remember_at = Some(Instant::now() + self.remember_in);
                self.remember_in = (self.remember_in * 2).min(REMEMBER_MAX);
            }
        }
    }

    fn record(&self, id: u64) -> Option<PathBuf> {
        self.records.as_ref().map(|all| all.join(id.to_string()))
    }

    /// Records no download on the list needs, as island leaves them when it is killed.
    fn forget_strays(&self) {
        let Some(found) = self.records.as_ref().and_then(|all| fs::read_dir(all).ok()) else {
            return;
        };
        for folder in found.flatten() {
            let id = folder.file_name().to_str().and_then(|id| id.parse().ok());
            if let Some(id) = id
                && !self.runs.contains_key(&id)
                && self
                    .queue
                    .find(id)
                    .is_none_or(|entry| entry.shown.is_finished())
            {
                engine::forget(&folder.path());
            }
        }
    }

    fn start_waiting(&mut self) {
        let settings = self.settings.get();
        if !settings.is_enabled() {
            return;
        }
        while self.runs.len() < AT_ONCE
            && let Some(id) = self.queue.next(|id| !self.runs.contains_key(&id))
        {
            self.start(id, &settings);
        }
    }

    fn start(&mut self, id: u64, settings: &Settings) {
        static NUMBER: AtomicU64 = AtomicU64::new(0);
        let Some(record) = self.record(id) else {
            return;
        };
        let Some(entry) = self.queue.find_mut(id) else {
            return;
        };
        let number = NUMBER.fetch_add(1, Ordering::Relaxed);
        let sender = self.sender.clone();
        let order = Order {
            link: &entry.link,
            dir: &entry.dir,
            record: &record,
            start: entry.start(engine::has_record(&record)),
        };
        let started = engine::start(&settings.command, &order, move |said| {
            let _ = sender.send(Message::Said(id, number, said));
        });
        match started {
            Ok(engine) => {
                info!(id, "download started");
                entry.started();
                self.runs.insert(
                    id,
                    Run {
                        number,
                        engine,
                        asked: false,
                        removed: None,
                    },
                );
            }
            Err(error) => {
                warn!(id, "cannot start a download: {error}");
                entry.shown.stage = Stage::Failed(error);
            }
        }
    }

    fn stop(&mut self, id: u64) {
        if let Some(run) = self.runs.get_mut(&id) {
            run.asked = true;
            run.engine.stop();
        }
    }

    fn take(&mut self, message: Message) {
        match message {
            Message::Request(request) => self.request(request),
            Message::Reply(Reply::Action(key, action)) => {
                let Ok(id) = key.parse() else {
                    return;
                };
                match action.as_str() {
                    notices::DEFAULT | notices::OPEN => self.request(Request::Open(id)),
                    notices::SHOW => self.request(Request::Show(id)),
                    notices::RETRY => self.request(Request::Retry(id)),
                    _ => {}
                }
            }
            Message::Reply(_) => {}
            Message::Pasted(Ok(text)) => {
                let number = self.pasted.as_ref().map_or(1, |(number, _)| number + 1);
                self.pasted = Some((number, text));
            }
            Message::Pasted(Err(error)) => debug!("cannot paste: {error}"),
            Message::Reloaded => {
                // What runs goes on once downloads are turned on again.
                if !self.settings.get().is_enabled() {
                    let all: Vec<u64> = self.runs.keys().copied().collect();
                    for id in all {
                        self.stop(id);
                    }
                }
            }
            Message::Said(id, number, said) => {
                if self.runs.get(&id).is_some_and(|run| run.number == number) {
                    self.hear(id, said);
                }
            }
        }
    }

    fn hear(&mut self, id: u64, said: Said) {
        let code = match said {
            Said::Line(line) => {
                if let Some(news) = engine::read(&line) {
                    let removed = self.runs.get_mut(&id).and_then(|run| run.removed.as_mut());
                    if let Some(entry) = removed.or_else(|| self.queue.find_mut(id)) {
                        entry.hear(news);
                    }
                }
                return;
            }
            Said::Ended(code) => code,
        };
        let Some(run) = self.runs.remove(&id) else {
            return;
        };
        if let Some(mut entry) = run.removed {
            entry.ended(code, true, time::now());
            self.clean_up(&entry);
            return;
        }
        let Some(entry) = self.queue.find_mut(id) else {
            return;
        };
        let news = entry.ended(code, run.asked, time::now());
        info!(
            id,
            code,
            finished = entry.shown.is_finished(),
            "download stopped"
        );
        let entry = entry.clone();
        if entry.shown.is_finished()
            && let Some(record) = self.record(id)
        {
            engine::forget(&record);
        }
        // With the panel open, it shows there.
        if news && !self.watchers.watching() {
            notices::tell(&entry);
        }
    }

    fn request(&mut self, request: Request) {
        match request {
            Request::Add(link, answer) => self.add(link, answer),
            Request::Pause(id) => {
                if let Some(entry) = self.queue.find_mut(id) {
                    entry.pause();
                    if entry.paused {
                        self.stop(id);
                    }
                }
            }
            Request::Resume(id) | Request::Retry(id) => {
                if let Some(entry) = self.queue.find_mut(id) {
                    entry.go_on();
                }
            }
            Request::Remove(id) => self.remove(id),
            Request::ClearFinished => self
                .queue
                .entries
                .retain(|entry| !entry.shown.is_finished()),
            Request::Open(id) => self.with_file(id, |path| files::open(&path)),
            Request::Show(id) => self.with_file(id, files::show),
            Request::Paste => {
                let sender = self.sender.clone();
                supervisor::spawn("island-paste", move || {
                    let _ = sender.send(Message::Pasted(paste::text()));
                });
            }
            Request::Look => self.queue.look(),
        }
    }

    fn add(&mut self, link: String, answer: Option<Answer>) {
        let said = self.begin(link);
        match (answer, said) {
            (Some(answer), said) => {
                let said = said
                    .map(|name| Report::did(Row::new("Downloading", Shown::Text(name))))
                    .map_err(|why| format!("Cannot download: {why}"));
                let _ = answer.send(said);
            }
            (None, Ok(_)) => self.adding.added += 1,
            (None, Err(why)) => {
                self.adding.refused += 1;
                self.adding.reason = format!("Cannot download: {why}");
            }
        }
    }

    /// The name it goes by until the engine says.
    fn begin(&mut self, link: String) -> Result<String, String> {
        let settings = self.settings.get();
        if !settings.is_enabled() {
            return Err("downloads are not set up".to_owned());
        }
        let dir = settings.directory().ok_or("there is no home folder")?;
        let id = self.queue.next_id(time::millis(SystemTime::now()));
        self.queue.add(Entry::new(id, link, dir));
        self.start_waiting();
        let Some(entry) = self.queue.find(id) else {
            return Ok(String::new());
        };
        // One that cannot even start goes back to whoever asked instead of onto the list.
        if let Stage::Failed(why) = &entry.shown.stage {
            let why = why.clone();
            self.queue.remove(id);
            return Err(why);
        }
        Ok(entry.shown.name.clone())
    }

    fn remove(&mut self, id: u64) {
        let Some(entry) = self.queue.remove(id) else {
            return;
        };
        if self.runs.contains_key(&id) {
            self.stop(id);
            if let Some(run) = self.runs.get_mut(&id) {
                run.removed = Some(entry);
            }
        } else {
            self.clean_up(&entry);
        }
    }

    /// Removes what one taken off the list leaves: its record, and its file unless it finished.
    fn clean_up(&self, entry: &Entry) {
        if !entry.shown.is_finished()
            && let Some(path) = entry.unfinished()
        {
            files::discard(path, &entry.dir);
        }
        if let Some(record) = self.record(entry.shown.id) {
            engine::forget(&record);
        }
    }

    /// For one that finished and is still where it was put.
    fn with_file(&mut self, id: u64, action: impl FnOnce(PathBuf)) {
        self.queue.look();
        let path = self
            .queue
            .find(id)
            .filter(|entry| matches!(entry.shown.stage, Stage::Finished { gone: false, .. }))
            .and_then(|entry| entry.path.clone());
        if let Some(path) = path {
            action(path);
        }
    }
}
