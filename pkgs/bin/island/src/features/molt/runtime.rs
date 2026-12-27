//! Fetches every 15 minutes or when asked; in between, checks every minute against what was last
//! fetched, without the network, so the counts follow local changes such as a pull. Also runs
//! molt's screens while its panel is open: Home and its repository check and pull, and each tool's
//! work, such as a cleanup, which carries on with the panel closed.

use std::{
    collections::HashMap,
    panic,
    path::PathBuf,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, RecvTimeoutError, Sender},
    },
    thread,
    time::{Duration, Instant},
};

use molt_core::{
    build::{
        Target,
        failure::Failure,
        flow::{self as build, AfterBuild},
    },
    cleanup::flow as cleanup,
    config::load_config,
    home::flow::{self, Home, Msg},
    inputs::flow as inputs,
    protocol::ActivationMode,
    report::{Report as CoreReport, flow as review, notes},
    search::flow as search,
    watchlist::flow as watchlist,
};
use tracing::{debug, info, warn};

use molt_core::report::notes::Changelog;

use super::{
    cache::{self, Cache, now},
    check::check,
    format::IslandUnits,
    history::{self, Entry},
    pending,
    saved::{self, History},
    state::{Report, Updates, changing},
    view::Reviewed,
};
use crate::{
    components::input::{Edit, edit},
    features::Feed,
    key::Key,
    online,
    supervisor::Ended,
    sync::lock,
    time,
};

const INTERVAL: Duration = Duration::from_secs(15 * 60);
const TICK: Duration = Duration::from_secs(60);

enum Request {
    Fetch,
    Online,
    /// Without the network.
    Look,
    Checked(bool, Result<Report, String>),
    /// Reads Home afresh, as the panel opens.
    OpenHome,
    LoadedHome(Box<Home>, Option<flow::Effect>),
    Home(Msg),
    OpenInputs,
    Inputs(inputs::Msg),
    OpenWatchlist,
    Watchlist(watchlist::Msg),
    OpenSearch,
    Search(search::Msg),
    OpenCleanup,
    Cleanup(cleanup::Msg),
    StartBuild(Target, AfterBuild),
    Build(Box<build::Msg>),
    Review(review::Msg),
    Resumed(Box<CoreReport>, ActivationMode),
    OpenNotes(usize, Reviewed),
    Notes(notes::Msg),
    /// Reads the saved builds afresh, showing what was read before until they are.
    ReadHistory,
    /// Asks the keyring to unlock again, then reads the saved builds.
    Unlock,
    History(saved::Msg),
    /// The build's or switch's end was seen.
    Seen,
    ShowReview(Target),
    /// A key typed into one of the screens' fields, applied here in order so none is lost.
    Typed(Field, Key),
}

/// The fields typing can go to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Field {
    InputsFilter,
    InputsPin,
    WatchFilter,
    WatchTrack,
    SearchQuery,
    CleanupFilter,
    CleanupJournals,
    BuildFilter,
    ReviewFilter,
    HistoryFilter,
    SavedFilter,
}

/// What Clean up runs, sharing the flag that stops it.
struct Cleaning {
    cancel: Arc<AtomicBool>,
    armed_at: Option<Instant>,
}

const CONFIRM_AFTER: Duration = Duration::from_millis(500);

impl Cleaning {
    fn spawn(&self, effects: Vec<cleanup::Effect>, requests: &Sender<Request>) {
        for effect in effects {
            let requests = requests.clone();
            let cancel = Arc::clone(&self.cancel);
            thread::spawn(move || {
                cleanup::run(effect, &cancel, &|msg| {
                    let _ = requests.send(Request::Cleanup(msg));
                });
            });
        }
    }

    fn update(&mut self, state: &mut Updates, msg: cleanup::Msg, requests: &Sender<Request>) {
        let confirms = matches!(msg, cleanup::Msg::Act { armed: true, .. });
        if confirms && self.armed_at.is_some_and(|at| at.elapsed() < CONFIRM_AFTER) {
            return;
        }
        if let Some(screen) = changing(&mut state.cleanup) {
            let was_armed = screen.armed;
            let was_complete = screen.phase == cleanup::Phase::Complete;
            let effects = screen.update(msg);
            if was_complete && !effects.is_empty() {
                self.cancel = Arc::new(AtomicBool::new(false));
            }
            if screen.armed && !was_armed {
                self.armed_at = Some(Instant::now());
            }
            self.spawn(effects, requests);
        }
    }

    /// Opens Clean up afresh, unless a cleanup is under way, which it then shows.
    fn open(&mut self, state: &mut Updates, requests: &Sender<Request>) {
        if state
            .cleanup
            .as_ref()
            .is_some_and(|screen| screen.phase == cleanup::Phase::Cleaning)
        {
            return;
        }
        self.cancel.store(true, Ordering::Relaxed);
        self.cancel = Arc::new(AtomicBool::new(false));
        let policy = load_config()
            .map(|config| config.cleanup)
            .unwrap_or_default();
        let (screen, effect) = cleanup::Cleanup::open(policy);
        state.cleanup = Some(Arc::new(screen));
        self.spawn(vec![effect], requests);
    }
}

type CancelBuild = Arc<Mutex<Arc<AtomicBool>>>;

/// What builds, switches and release notes run, and what they keep between runs.
#[derive(Default)]
struct Building {
    generation: u64,
    cancel: CancelBuild,
    notes: HashMap<String, Changelog>,
}

/// Whether the reviewed build is now the running system, so Home no longer offers it.
fn switched(review: &review::Review) -> bool {
    review.done.contains(&ActivationMode::Switch)
}

fn resume(requests: Sender<Request>) {
    let Some(pending) = pending::left() else {
        return;
    };
    thread::spawn(move || {
        let entries = match history::read() {
            Ok(entries) => entries,
            Err(error) => {
                warn!(
                    ?error,
                    "cannot read the build whose switch restarted island"
                );
                pending::end();
                return;
            }
        };
        let report = entries.into_iter().find_map(|entry| match entry {
            Entry::Built(saved)
                if saved.report.target == pending.target
                    && saved.report.output == pending.output =>
            {
                Some(saved.report)
            }
            _ => None,
        });
        if let Some(report) = report {
            let shown = Box::new(report.clone());
            let _ = requests.send(Request::Resumed(shown, pending.mode()));
            let outcome = pending.outcome();
            if outcome.is_ok() {
                history::activated(&report, pending.mode());
            }
            let _ = requests.send(Request::Review(review::Msg::Activated(
                pending.mode(),
                outcome,
            )));
            let _ = requests.send(Request::History(saved::Msg::Read(history::read())));
        }
        pending::end();
    });
}

/// Sends `tick` every `every` until `done` is set.
fn ticker(
    every: Duration,
    done: Arc<AtomicBool>,
    requests: Sender<Request>,
    tick: fn() -> Request,
) {
    thread::spawn(move || {
        while !done.load(Ordering::Relaxed) {
            thread::sleep(every);
            if requests.send(tick()).is_err() {
                return;
            }
        }
    });
}

impl Building {
    fn start(
        &mut self,
        state: &mut Updates,
        target: Target,
        after: AfterBuild,
        requests: &Sender<Request>,
    ) {
        if state.build.as_deref().is_some_and(build::Build::running)
            || state
                .review
                .as_deref()
                .is_some_and(review::Review::activating)
        {
            return;
        }
        let config = match load_config() {
            Ok(config) => config,
            Err(error) => {
                warn!("cannot start a build: {error}");
                return;
            }
        };
        self.generation += 1;
        *lock(&self.cancel) = Arc::new(AtomicBool::new(false));
        let (screen, effect) = build::Build::start(config, target, after, self.generation);
        state.build = Some(Arc::new(screen));
        self.run_build(effect, requests);
    }

    fn run_build(&self, effect: build::Effect, requests: &Sender<Request>) {
        let cancel = Arc::clone(&lock(&self.cancel));
        let requests = requests.clone();
        thread::spawn(move || {
            build::run(effect, &cancel, &|msg| {
                let _ = requests.send(Request::Build(Box::new(msg)));
            });
        });
    }

    /// Cancelling stops nix and drops the build at once, so a new one can start.
    fn build(&mut self, state: &mut Updates, msg: build::Msg, requests: &Sender<Request>) {
        let Some(screen) = changing(&mut state.build) else {
            return;
        };
        if matches!(msg, build::Msg::Cancel) {
            if screen.running() {
                lock(&self.cancel).store(true, Ordering::Relaxed);
                state.build = None;
            }
            return;
        }
        let was_running = screen.running();
        if let Some(effect) = screen.update(msg, &IslandUnits) {
            match effect {
                build::Effect::Log(_) => {
                    let requests = requests.clone();
                    thread::spawn(move || {
                        build::run(effect, &Arc::new(AtomicBool::new(false)), &|msg| {
                            let _ = requests.send(Request::Build(Box::new(msg)));
                        });
                    });
                }
                effect => self.run_build(effect, requests),
            }
        }
        if was_running && let Some(mut failure) = Failure::of(screen) {
            let failed_at = time::now();
            let read = requests.clone();
            thread::spawn(move || {
                failure.read_log(&AtomicBool::new(false));
                history::save_failure(&failure, failed_at);
                let _ = read.send(Request::History(saved::Msg::Read(history::read())));
            });
        }
        if was_running && let build::Stage::Ready(report) = &screen.stage {
            let switch =
                screen.after == AfterBuild::Switch && !lock(&self.cancel).load(Ordering::Relaxed);
            let target = report.target;
            let saved = (**report).clone();
            let read = requests.clone();
            thread::spawn(move || {
                history::save(&saved);
                let _ = read.send(Request::History(saved::Msg::Read(history::read())));
            });
            state.review = Some(Arc::new(review::Review::open(
                (**report).clone(),
                molt_core::build::present::finished_steps(screen, &IslandUnits),
            )));
            if let Some(home) = changing(&mut state.home) {
                home.reviewed.retain(|reviewed| *reviewed != target);
                home.reviewed.push(target);
            }
            if switch {
                self.review(
                    state,
                    review::Msg::Activate(ActivationMode::Switch),
                    requests,
                );
            }
        }
    }

    fn review(&mut self, state: &mut Updates, msg: review::Msg, requests: &Sender<Request>) {
        let Some(screen) = changing(&mut state.review) else {
            return;
        };
        let effect = screen.update(msg);
        if switched(screen)
            && let Some(home) = changing(&mut state.home)
        {
            let target = screen.report.target;
            home.reviewed.retain(|reviewed| *reviewed != target);
        }
        let Some(effect) = effect else {
            return;
        };
        state.seen_activation = false;
        if let Some(build) = &state.build {
            state.seen_build = build.generation;
        }
        let done = Arc::new(AtomicBool::new(false));
        ticker(
            Duration::from_millis(100),
            Arc::clone(&done),
            requests.clone(),
            || Request::Review(review::Msg::Tick),
        );
        let requests = requests.clone();
        thread::spawn(move || {
            let review::Effect::Activate(mode, report) = &effect;
            let (mode, report) = (*mode, report.clone());
            pending::begin(&report, mode);
            let msg = review::run(effect, &AtomicBool::new(false));
            done.store(true, Ordering::Relaxed);
            let activated = matches!(msg, review::Msg::Activated(_, Ok(_)));
            let _ = requests.send(Request::Review(msg));
            if activated {
                history::activated(&report, mode);
                let _ = requests.send(Request::History(saved::Msg::Read(history::read())));
            }
            pending::end();
        });
    }

    fn open_notes(
        &mut self,
        state: &mut Updates,
        index: usize,
        reviewed: Reviewed,
        requests: &Sender<Request>,
    ) {
        let review = match reviewed {
            Reviewed::Build(_) => state.review.as_deref(),
            Reviewed::Saved => state.history.as_ref().and_then(|history| history.review()),
        };
        let Some(review) = review else {
            return;
        };
        let Some(change) = review.report.changes.get(index) else {
            return;
        };
        self.generation += 1;
        let probe = notes::Notes::open(change.clone(), &review.report, self.generation, None).0;
        let cached = self.notes.get(&probe.cache_key()).cloned();
        let (screen, effect) =
            notes::Notes::open(change.clone(), &review.report, self.generation, cached);
        state.notes = Some(Arc::new(screen));
        let Some(effect) = effect else {
            return;
        };
        let done = Arc::new(AtomicBool::new(false));
        ticker(
            Duration::from_secs(1),
            Arc::clone(&done),
            requests.clone(),
            || Request::Notes(notes::Msg::Tick),
        );
        let requests = requests.clone();
        thread::spawn(move || {
            notes::run(effect, &AtomicBool::new(false), &|msg| {
                let _ = requests.send(Request::Notes(msg));
            });
            done.store(true, Ordering::Relaxed);
        });
    }

    fn notes(&mut self, state: &mut Updates, msg: notes::Msg) {
        let Some(screen) = changing(&mut state.notes) else {
            return;
        };
        screen.update(msg);
        if let Some(Ok(changelog)) = &screen.result {
            self.notes
                .entry(screen.cache_key())
                .or_insert_with(|| changelog.clone());
        }
    }
}

fn typed(
    state: &mut Updates,
    cleaning: &mut Cleaning,
    building: &mut Building,
    field: Field,
    key: &Key,
    requests: &Sender<Request>,
) {
    let text = match field {
        Field::InputsFilter => state.inputs.as_ref().map(|screen| screen.query.clone()),
        Field::InputsPin => state.inputs.as_ref().and_then(|screen| screen.pin.clone()),
        Field::WatchFilter => state.watchlist.as_ref().map(|screen| screen.query.clone()),
        Field::WatchTrack => state.watchlist.as_ref().map(|screen| screen.track.clone()),
        Field::SearchQuery => state.search.as_ref().map(|screen| {
            if screen.restored {
                String::new()
            } else {
                screen.query.clone()
            }
        }),
        Field::CleanupFilter => state.cleanup.as_ref().map(|screen| screen.query.clone()),
        Field::CleanupJournals => state.cleanup.as_ref().map(|screen| screen.journals.clone()),
        Field::BuildFilter => state.build.as_ref().map(|screen| screen.query.clone()),
        Field::ReviewFilter => state.review.as_ref().map(|screen| screen.query.clone()),
        Field::HistoryFilter => state.history.as_ref().map(|screen| screen.query.clone()),
        Field::SavedFilter => state
            .history
            .as_ref()
            .and_then(|screen| screen.review())
            .map(|review| review.query.clone()),
    };
    let Some(mut text) = text else {
        return;
    };
    let edited = edit(&mut text, key);
    match (field, edited) {
        (_, Edit::Ignored) => {}
        (Field::InputsFilter, Edit::Changed) => {
            inputs_msg(state, inputs::Msg::Query(text), requests);
        }
        (Field::InputsFilter, Edit::Cancel) => {
            inputs_msg(state, inputs::Msg::Query(String::new()), requests);
        }
        (Field::InputsPin, Edit::Changed) => {
            inputs_msg(state, inputs::Msg::PinText(text), requests)
        }
        (Field::InputsPin, Edit::Send) => inputs_msg(state, inputs::Msg::ApplyPin, requests),
        (Field::InputsPin, Edit::Cancel) => inputs_msg(state, inputs::Msg::TogglePin, requests),
        (Field::WatchFilter, Edit::Changed) => {
            watchlist_msg(state, watchlist::Msg::Query(text), requests);
        }
        (Field::WatchFilter, Edit::Cancel) => {
            watchlist_msg(state, watchlist::Msg::Query(String::new()), requests);
        }
        (Field::WatchTrack, Edit::Changed) => {
            watchlist_msg(state, watchlist::Msg::TrackText(text), requests);
        }
        (Field::WatchTrack, Edit::Send) => watchlist_msg(state, watchlist::Msg::Track, requests),
        (Field::SearchQuery, Edit::Changed) => {
            search_msg(state, search::Msg::Query(text), requests)
        }
        (Field::SearchQuery, Edit::Cancel) => {
            search_msg(state, search::Msg::Query(String::new()), requests);
        }
        (Field::CleanupFilter, Edit::Changed) => {
            cleaning.update(state, cleanup::Msg::Query(text), requests);
        }
        (Field::CleanupFilter, Edit::Cancel) => {
            cleaning.update(state, cleanup::Msg::Query(String::new()), requests);
        }
        (Field::CleanupJournals, Edit::Changed) => {
            cleaning.update(state, cleanup::Msg::Journals(text), requests);
        }
        (Field::BuildFilter, Edit::Changed) => {
            building.build(state, build::Msg::Query(text), requests);
        }
        (Field::BuildFilter, Edit::Cancel) => {
            building.build(state, build::Msg::Query(String::new()), requests);
        }
        (Field::ReviewFilter, Edit::Changed) => {
            building.review(state, review::Msg::Query(text), requests);
        }
        (Field::ReviewFilter, Edit::Cancel) => {
            building.review(state, review::Msg::Query(String::new()), requests);
        }
        (Field::HistoryFilter, Edit::Changed) => history_msg(state, saved::Msg::Query(text)),
        (Field::HistoryFilter, Edit::Cancel) => {
            history_msg(state, saved::Msg::Query(String::new()));
        }
        (Field::SavedFilter, Edit::Changed) => {
            history_msg(state, saved::Msg::Review(review::Msg::Query(text)));
        }
        (Field::SavedFilter, Edit::Cancel) => {
            history_msg(state, saved::Msg::Review(review::Msg::Query(String::new())));
        }
        _ => {}
    }
}

fn history_msg(state: &mut Updates, msg: saved::Msg) {
    if let Some(screen) = changing(&mut state.history) {
        screen.update(msg);
    }
}

/// Reads the saved builds on a thread of their own, as the keyring may ask to unlock.
fn read_history(state: &mut Updates, requests: &Sender<Request>) {
    if state.history.is_none() {
        let host = review::current_hostname().unwrap_or_default();
        state.history = Some(Arc::new(History::open(host)));
    }
    let requests = requests.clone();
    thread::spawn(move || {
        let _ = requests.send(Request::History(saved::Msg::Read(history::read())));
    });
}

fn spawn_search(effects: Vec<search::Effect>, requests: &Sender<Request>) {
    for effect in effects {
        let requests = requests.clone();
        thread::spawn(move || {
            let config = load_config().ok();
            let msg = search::run(effect, config.as_ref(), &AtomicBool::new(false));
            let _ = requests.send(Request::Search(msg));
        });
    }
}

fn search_msg(state: &mut Updates, msg: search::Msg, requests: &Sender<Request>) {
    if let Some(screen) = changing(&mut state.search) {
        spawn_search(screen.update(msg), requests);
    }
}

fn watchlist_msg(state: &mut Updates, msg: watchlist::Msg, requests: &Sender<Request>) {
    let Some(screen) = changing(&mut state.watchlist) else {
        return;
    };
    if let Some(effect) = screen.update(msg) {
        let requests = requests.clone();
        thread::spawn(move || {
            let msg = watchlist::run(effect, &AtomicBool::new(false));
            let _ = requests.send(Request::Watchlist(msg));
        });
    }
}

/// Runs what Inputs asks for on a thread of its own, its fetch progress and result coming back as
/// requests.
fn spawn_inputs(effect: inputs::Effect, directory: PathBuf, requests: Sender<Request>) {
    thread::spawn(move || {
        let progress = requests.clone();
        let msg = inputs::run(
            effect,
            &directory,
            &AtomicBool::new(false),
            move |fetched| {
                let _ = progress.send(Request::Inputs(inputs::Msg::Progress(fetched)));
            },
        );
        let _ = requests.send(Request::Inputs(msg));
    });
}

fn open_inputs(state: &mut Updates, requests: &Sender<Request>) {
    let before = state.inputs.as_deref();
    if before.is_some_and(|screen| screen.busy.is_some()) {
        return;
    }
    let undo = before.and_then(|screen| screen.undo.clone());
    let generation = before.map_or(0, |screen| screen.history_generation);
    let opened = match load_config() {
        Ok(config) => {
            let (screen, effect) = inputs::Inputs::open(
                config.flake_dir,
                config.home_flake.is_some(),
                undo,
                generation,
            );
            if let Some(effect) = effect {
                spawn_inputs(effect, screen.directory.clone(), requests.clone());
            }
            screen
        }
        Err(error) => {
            let (mut screen, _) = inputs::Inputs::open(PathBuf::new(), false, undo, generation);
            screen.load_error = Some(error);
            screen
        }
    };
    state.inputs = Some(Arc::new(opened));
}

fn inputs_msg(state: &mut Updates, msg: inputs::Msg, requests: &Sender<Request>) {
    let Some(screen) = changing(&mut state.inputs) else {
        return;
    };
    let (effect, outcome) = screen.update(msg);
    if let Some(effect) = effect {
        spawn_inputs(effect, screen.directory.clone(), requests.clone());
    }
    if outcome.forget_reports {
        state.forget_review();
    }
}

/// Hands `msg` to Home, and runs on a thread of its own whatever Home asks for, its result coming
/// back as another request.
fn home(state: &mut Updates, msg: Msg, requests: &Sender<Request>) {
    let Some(home) = changing(&mut state.home) else {
        return;
    };
    if let Some(effect) = home.update(msg) {
        spawn(effect, home.clone(), requests.clone());
    }
}

fn spawn(effect: flow::Effect, home: Home, requests: Sender<Request>) {
    thread::spawn(move || {
        let msg = flow::run(effect, &home, &AtomicBool::new(false));
        let _ = requests.send(Request::Home(msg));
    });
}

/// Publishes `state`, which then is what was last published. Its screens are shared, not copied.
fn publish(feed: &Feed<Updates>, state: &Updates, published: &mut Updates) -> bool {
    *published = state.clone();
    feed.publish(state.clone())
}

#[derive(Default)]
struct Checking {
    running: Option<bool>,
    next: Option<bool>,
}

impl Checking {
    fn ask(
        &mut self,
        forced: bool,
        state: &mut Updates,
        cache: &mut Cache,
        requests: &Sender<Request>,
    ) {
        match self.running {
            Some(true) if forced => {
                state.refreshing = true;
                return;
            }
            Some(_) => {
                self.next = Some(forced || self.next.unwrap_or(false));
                return;
            }
            None => {}
        }
        let fetch = forced || now().saturating_sub(cache.attempted_at) >= INTERVAL.as_secs();
        if fetch {
            state.checking = true;
            state.refreshing = forced;
            cache.attempted_at = now();
            state.checked_at = Some(cache.attempted_at);
        }
        debug!(forced, fetch, "checking for updates");
        self.running = Some(fetch);
        let requests = requests.clone();
        thread::spawn(move || {
            let checked = panic::catch_unwind(|| check(fetch))
                .unwrap_or_else(|_| Err("cannot finish the update check".to_owned()));
            let _ = requests.send(Request::Checked(fetch, checked));
        });
    }

    fn done(
        &mut self,
        fetch: bool,
        checked: Result<Report, String>,
        state: &mut Updates,
        cache: &mut Cache,
        requests: &Sender<Request>,
    ) {
        self.running = None;
        let changed = match checked {
            Ok(report) => {
                if fetch {
                    info!(incoming = report.incoming, "update check finished");
                }
                let changed = state.report.as_ref() != Some(&report) || state.error.is_some();
                cache.report = Some(report.clone());
                state.report = Some(report);
                state.error = None;
                changed
            }
            Err(error) => {
                let changed = state.error.as_ref() != Some(&error);
                if (fetch || changed) && online::now() {
                    warn!(fetch, "update check failed: {error}");
                } else {
                    debug!(fetch, "update check failed: {error}");
                }
                state.error = Some(error);
                changed
            }
        };
        if fetch {
            state.checking = false;
            state.refreshing = false;
        }
        if fetch || changed {
            cache::save(cache);
        }
        if let Some(forced) = self.next.take() {
            self.ask(forced, state, cache, requests);
        }
    }
}

fn load_home(requests: &Sender<Request>) {
    let requests = requests.clone();
    thread::spawn(move || {
        let (home, effect) = Home::load(Vec::new());
        let _ = requests.send(Request::LoadedHome(Box::new(home), effect));
    });
}

fn work(
    feed: &Feed<Updates>,
    incoming: &mpsc::Receiver<Request>,
    requests: &Sender<Request>,
    cancel: CancelBuild,
) -> Ended {
    let mut cache = cache::load();
    let mut state = Updates {
        report: cache.report.clone(),
        checked_at: (cache.attempted_at > 0).then_some(cache.attempted_at),
        ..Updates::default()
    };
    let mut published = Updates::default();
    let mut cleaning = Cleaning {
        cancel: Arc::new(AtomicBool::new(false)),
        armed_at: None,
    };
    let mut building = Building {
        cancel,
        ..Building::default()
    };
    let mut checking = Checking::default();
    resume(requests.clone());
    // Warm the local cards without fetching the repository or unlocking history.
    load_home(requests);
    let mut loading_home = true;
    let mut check_home = false;
    checking.ask(false, &mut state, &mut cache, requests);
    if !publish(feed, &state, &mut published) {
        return Ended::Unwanted;
    }
    let mut due = Instant::now() + TICK;
    loop {
        match incoming.recv_timeout(due.saturating_duration_since(Instant::now())) {
            Ok(Request::Fetch) => checking.ask(true, &mut state, &mut cache, requests),
            Ok(Request::Online) => {
                if state.error.is_some() {
                    cache.attempted_at = 0;
                    checking.ask(false, &mut state, &mut cache, requests);
                }
            }
            Ok(Request::Look) | Err(RecvTimeoutError::Timeout) => {
                checking.ask(false, &mut state, &mut cache, requests);
                due = Instant::now() + TICK;
            }
            Ok(Request::Checked(fetch, checked)) => {
                checking.done(fetch, checked, &mut state, &mut cache, requests);
            }
            Ok(Request::OpenHome) => {
                if !loading_home {
                    load_home(requests);
                    loading_home = true;
                }
                check_home = true;
                read_history(&mut state, requests);
            }
            Ok(Request::LoadedHome(mut opened, effect)) => {
                loading_home = false;
                opened.reviewed = state
                    .review
                    .iter()
                    .filter(|review| !switched(review))
                    .map(|review| review.report.target)
                    .collect();
                let pulling = state.home.as_deref().and_then(Home::pulling);
                if let Some(pulling) = pulling {
                    opened.repository = pulling;
                } else if check_home && let Some(effect) = effect {
                    spawn(effect, (*opened).clone(), requests.clone());
                }
                check_home = false;
                state.home = Some(Arc::from(opened));
            }
            Ok(Request::ReadHistory) => read_history(&mut state, requests),
            Ok(Request::Unlock) => {
                crate::db::ask_again();
                history_msg(&mut state, saved::Msg::Reading);
                read_history(&mut state, requests);
            }
            Ok(Request::History(msg)) => history_msg(&mut state, msg),
            Ok(Request::OpenInputs) => open_inputs(&mut state, requests),
            Ok(Request::OpenWatchlist) => {
                state.watchlist = Some(Arc::new(watchlist::Watchlist::open()));
            }
            Ok(Request::Watchlist(msg)) => watchlist_msg(&mut state, msg, requests),
            Ok(Request::OpenSearch) => {
                let (screen, effects) = search::Search::open(load_config().ok());
                state.search = Some(Arc::new(screen));
                spawn_search(effects, requests);
            }
            Ok(Request::Search(msg)) => search_msg(&mut state, msg, requests),
            Ok(Request::OpenCleanup) => cleaning.open(&mut state, requests),
            Ok(Request::Cleanup(msg)) => cleaning.update(&mut state, msg, requests),
            Ok(Request::StartBuild(target, after)) => {
                building.start(&mut state, target, after, requests);
            }
            Ok(Request::Build(msg)) => building.build(&mut state, *msg, requests),
            Ok(Request::Review(msg)) => building.review(&mut state, msg, requests),
            Ok(Request::Resumed(report, mode)) if state.review.is_none() => {
                state.review = Some(Arc::new(review::Review::resumed(*report, mode)));
                state.seen_activation = false;
            }
            Ok(Request::Resumed(..)) => {}
            Ok(Request::OpenNotes(index, reviewed)) => {
                building.open_notes(&mut state, index, reviewed, requests);
            }
            Ok(Request::Notes(msg)) => building.notes(&mut state, msg),
            Ok(Request::ShowReview(target)) => {
                if state
                    .build
                    .as_deref()
                    .is_some_and(|build| build.target == target && !build.running())
                {
                    state.build = None;
                }
            }
            Ok(Request::Seen) => {
                if let Some(build) = &state.build
                    && !build.running()
                {
                    state.seen_build = build.generation;
                }
                if state
                    .review
                    .as_ref()
                    .is_some_and(|review| !review.activating())
                {
                    state.seen_activation = true;
                }
            }
            Ok(Request::Typed(field, key)) => {
                typed(
                    &mut state,
                    &mut cleaning,
                    &mut building,
                    field,
                    &key,
                    requests,
                );
            }
            Ok(Request::Inputs(msg)) => inputs_msg(&mut state, msg, requests),
            Ok(Request::Home(msg)) => {
                let pulled = matches!(msg, Msg::Pulled(Ok(_)));
                home(&mut state, msg, requests);
                if pulled {
                    checking.ask(false, &mut state, &mut cache, requests);
                }
            }
            Err(RecvTimeoutError::Disconnected) => return Ended::Unwanted,
        }
        if !state.unchanged(&published) && !publish(feed, &state, &mut published) {
            return Ended::Unwanted;
        }
    }
}

pub struct Molt {
    requests: Sender<Request>,
    cancel: CancelBuild,
}

impl Molt {
    pub(super) fn start(feed: Feed<Updates>) -> Self {
        molt_core::build::release_abandoned();
        let (requests, incoming) = mpsc::channel();
        let own = requests.clone();
        let online = requests.clone();
        online::listen(move || {
            let _ = online.send(Request::Online);
        });
        let cancel = CancelBuild::default();
        let cancelled = cancel.clone();
        feed.supervise(move |feed| work(feed, &incoming, &own, cancelled.clone()));
        Self { requests, cancel }
    }

    pub(super) fn refresh(&self) {
        let _ = self.requests.send(Request::Fetch);
    }

    pub(super) fn look(&self) {
        let _ = self.requests.send(Request::Look);
    }

    pub(super) fn open_home(&self) {
        let _ = self.requests.send(Request::OpenHome);
    }

    pub(super) fn home(&self, msg: Msg) {
        let _ = self.requests.send(Request::Home(msg));
    }

    pub(super) fn open_inputs(&self) {
        let _ = self.requests.send(Request::OpenInputs);
    }

    pub(super) fn inputs(&self, msg: inputs::Msg) {
        let _ = self.requests.send(Request::Inputs(msg));
    }

    pub(super) fn open_watchlist(&self) {
        let _ = self.requests.send(Request::OpenWatchlist);
    }

    pub(super) fn watchlist(&self, msg: watchlist::Msg) {
        let _ = self.requests.send(Request::Watchlist(msg));
    }

    pub(super) fn typed(&self, field: Field, key: &Key) {
        let _ = self.requests.send(Request::Typed(field, key.clone()));
    }

    pub(super) fn open_search(&self) {
        let _ = self.requests.send(Request::OpenSearch);
    }

    pub(super) fn search(&self, msg: search::Msg) {
        let _ = self.requests.send(Request::Search(msg));
    }

    pub(super) fn open_cleanup(&self) {
        let _ = self.requests.send(Request::OpenCleanup);
    }

    pub(super) fn cleanup(&self, msg: cleanup::Msg) {
        let _ = self.requests.send(Request::Cleanup(msg));
    }

    pub(super) fn start_build(&self, target: Target, after: AfterBuild) {
        let _ = self.requests.send(Request::StartBuild(target, after));
    }

    pub(super) fn build(&self, msg: build::Msg) {
        if matches!(msg, build::Msg::Cancel) {
            lock(&self.cancel).store(true, Ordering::Relaxed);
        }
        let _ = self.requests.send(Request::Build(Box::new(msg)));
    }

    pub(super) fn review(&self, msg: review::Msg) {
        let _ = self.requests.send(Request::Review(msg));
    }

    pub(super) fn open_notes(&self, index: usize, reviewed: Reviewed) {
        let _ = self.requests.send(Request::OpenNotes(index, reviewed));
    }

    pub(super) fn read_history(&self) {
        let _ = self.requests.send(Request::ReadHistory);
    }

    pub(super) fn unlock(&self) {
        let _ = self.requests.send(Request::Unlock);
    }

    pub(super) fn history(&self, msg: saved::Msg) {
        let _ = self.requests.send(Request::History(msg));
    }

    pub(super) fn show_review(&self, target: Target) {
        let _ = self.requests.send(Request::ShowReview(target));
    }

    pub(super) fn seen(&self) {
        let _ = self.requests.send(Request::Seen);
    }
}
