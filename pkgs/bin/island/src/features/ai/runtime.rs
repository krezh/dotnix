use std::{
    cell::RefCell,
    collections::HashMap,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, RecvTimeoutError, Sender},
    },
    thread,
    time::{Duration, Instant},
};

use tracing::{debug, warn};

use super::{
    chat::{
        Away, Reply,
        conversation::{
            self, Chat, Conversation, MODELS, Programs, effort_index, model_backend, model_index,
        },
        converse::Streamed,
        wording,
    },
    providers::usage::{
        cache, format, history,
        model::{Notice, Tracker},
        notify::Posted,
        told::Told,
    },
    providers::{
        self, Failure,
        claude::hook::{self, Hook, server::Call},
    },
    sessions::{
        alerts::Alerts,
        requests::{self, Waiting},
        session::{Answer, Event},
    },
    settings::Settings,
    state::{Provider, Source, SourceReport, State},
};
use crate::{
    features::{Current, Feed},
    online, paths,
    supervisor::{self, Ended},
    time,
};

/// Claude's usage comes from Claude Code's status line while it runs, but for the limits that
/// leaves out; the usage API is asked for them all at the start, and then this often.
const CLAUDE_EVERY: Duration = Duration::from_secs(30 * 60);
/// How long to leave the usage API alone after it asks for that without saying how long: this
/// at first, doubling each time it asks again, up to `BACKOFF_MOST`.
const BACKOFF_FIRST: Duration = Duration::from_secs(5 * 60);
const BACKOFF_MOST: Duration = Duration::from_secs(30 * 60);
/// The longest a wait it names is kept to.
const WAIT_MOST: Duration = Duration::from_secs(60 * 60);
/// A session quiet this long without saying it ended, such as one whose terminal was closed, is
/// forgotten.
const STALE_MS: i64 = 6 * 60 * 60 * 1000;

enum Message {
    Refresh,
    Opened,
    /// A panel that opened has closed.
    Closed,
    /// What the chat finished while closed was dismissed without opening it.
    Seen,
    Snapshot(Option<String>, Option<Provider>),
    Read(Source, Result<SourceReport, Failure>),
    Call(Call),
    Answer(u64, Answer),
    /// The pointer came over an island, by its view's number, or left it.
    Hold(u64, bool),
    Chat(ChatMessage),
    /// Spend the reset Claude would use next for the provider with this id.
    Redeem(String),
    Redeemed(Result<(), String>),
    /// Forget why the last spend was refused.
    Unfail,
    /// The settings changed.
    Reloaded,
    Online,
}

enum ChatMessage {
    Send(String),
    Retry,
    Edit(usize, String),
    HandOff,
    /// What was picked for each question the reply asked under this id, or `None` to turn them
    /// down.
    Answer(String, Option<Vec<Vec<String>>>),
    Stop,
    New,
    Model(usize),
    Effort(usize),
    /// Asks for questions worded about these.
    Word(Vec<String>),
    /// The questions worded about these, in order.
    Worded(Vec<String>, Result<Vec<String>, String>),
    Streamed(u64, Streamed),
}

pub struct Ai {
    pub(super) settings: Current<Settings>,
    feed: Feed<State, Event>,
    requests: Sender<Message>,
    pending: Arc<AtomicBool>,
    /// Closing it stops the hook server.
    hooks: RefCell<Option<Sender<()>>>,
}

impl Ai {
    pub(super) fn reload(&self, settings: Option<&toml::Value>) {
        self.settings.set(settings);
        let mut hooks = self.hooks.borrow_mut();
        if !self.settings.get().sessions.enable {
            *hooks = None;
        } else if hooks.is_none() {
            *hooks = Some(serve_hooks(&self.feed, &self.requests));
        }
        let _ = self.requests.send(Message::Reloaded);
    }

    pub(super) fn refresh(&self) {
        if !self.pending.swap(true, Ordering::Relaxed) {
            let _ = self.requests.send(Message::Refresh);
        }
    }

    /// Its panel opened; it counts as open until the result is dropped.
    pub(super) fn opened(&self) -> Watched {
        let _ = self.requests.send(Message::Opened);
        Watched {
            requests: self.requests.clone(),
        }
    }

    /// Dismisses the chat's droplet saying a reply came while it was closed.
    pub(super) fn chat_seen(&self) {
        let _ = self.requests.send(Message::Seen);
    }

    pub(super) fn answer(&self, id: u64, answer: Answer) {
        let _ = self.requests.send(Message::Answer(id, answer));
    }

    /// Holds what waits on you while the pointer is over `island`, until the result is dropped.
    pub(super) fn hold(&self, island: u64) -> Held {
        let _ = self.requests.send(Message::Hold(island, true));
        Held {
            island,
            requests: self.requests.clone(),
        }
    }

    pub(super) fn chat_send(&self, text: String) {
        let _ = self.requests.send(Message::Chat(ChatMessage::Send(text)));
    }

    pub(super) fn chat_retry(&self) {
        let _ = self.requests.send(Message::Chat(ChatMessage::Retry));
    }

    pub(super) fn chat_edit(&self, index: usize, text: String) {
        let _ = self
            .requests
            .send(Message::Chat(ChatMessage::Edit(index, text)));
    }

    pub(super) fn chat_hand_off(&self) {
        let _ = self.requests.send(Message::Chat(ChatMessage::HandOff));
    }

    /// Answers what the chat's reply asked as `id`, or turns it down with `None`.
    pub(super) fn chat_answer(&self, id: String, picked: Option<Vec<Vec<String>>>) {
        let _ = self
            .requests
            .send(Message::Chat(ChatMessage::Answer(id, picked)));
    }

    pub(super) fn chat_stop(&self) {
        let _ = self.requests.send(Message::Chat(ChatMessage::Stop));
    }

    pub(super) fn chat_new(&self) {
        let _ = self.requests.send(Message::Chat(ChatMessage::New));
    }

    pub(super) fn chat_model(&self, model: usize) {
        let _ = self.requests.send(Message::Chat(ChatMessage::Model(model)));
    }

    /// Asks Haiku to word a question about each of `abouts`; each is asked about once.
    pub(super) fn chat_word(&self, abouts: Vec<String>) {
        let _ = self.requests.send(Message::Chat(ChatMessage::Word(abouts)));
    }

    pub(super) fn chat_effort(&self, effort: usize) {
        let _ = self
            .requests
            .send(Message::Chat(ChatMessage::Effort(effort)));
    }

    pub(super) fn redeem(&self, provider: String) {
        let _ = self.requests.send(Message::Redeem(provider));
    }

    pub(super) fn unfail(&self) {
        let _ = self.requests.send(Message::Unfail);
    }
}

fn redeem(state: &mut State, sender: &Sender<Message>, provider: &str) -> bool {
    if state.redeem.busy {
        return false;
    }
    let Some(grant) = state
        .providers
        .iter()
        .find(|known| known.source == Source::Claude && known.id == provider)
        .and_then(|known| known.credits.as_ref()?.next.clone())
    else {
        return false;
    };
    state.redeem.busy = true;
    state.redeem.failed = None;
    let replies = sender.clone();
    let provider = provider.to_owned();
    if let Err(error) = thread::Builder::new()
        .name("ai-redeem".to_owned())
        .spawn(move || {
            let _ = replies.send(Message::Redeemed(providers::redeem(&provider, &grant)));
        })
    {
        state.redeem.busy = false;
        state.redeem.failed = Some(format!("cannot use the reset: {error}"));
    }
    true
}

/// One island's hold on what waits on you. Dropping it lets go, also when the island goes while
/// the pointer is still over it, as when its monitor is unplugged.
pub(super) struct Held {
    island: u64,
    requests: Sender<Message>,
}

impl Drop for Held {
    fn drop(&mut self) {
        let _ = self.requests.send(Message::Hold(self.island, false));
    }
}

/// Held while its panel is open on an island.
pub(super) struct Watched {
    requests: Sender<Message>,
}

impl Drop for Watched {
    fn drop(&mut self) {
        let _ = self.requests.send(Message::Closed);
    }
}

/// A chat left alone this long is cleared, as one closed and walked away from.
const CHAT_IDLE: Duration = Duration::from_secs(10 * 60);

fn chat(
    state: &mut State,
    conversation: &mut Conversation,
    settings: &Settings,
    sender: &Sender<Message>,
    message: ChatMessage,
) -> bool {
    let chat = Arc::make_mut(&mut state.chat);
    let programs = Programs {
        claude: &settings.claude,
        agy: &settings.agy,
    };
    let replies = || {
        let replies = sender.clone();
        move |run: u64, streamed: Streamed| {
            let _ = replies.send(Message::Chat(ChatMessage::Streamed(run, streamed)));
        }
    };
    match message {
        ChatMessage::Send(text) => {
            conversation.send(chat, programs, text, replies());
            true
        }
        ChatMessage::Retry => {
            conversation.retry(chat, programs, replies());
            true
        }
        ChatMessage::Edit(index, text) => {
            conversation.edit(chat, programs, index, text, replies());
            true
        }
        ChatMessage::HandOff => {
            conversation.hand_off(chat, programs, &settings.chat.terminal);
            true
        }
        ChatMessage::Answer(id, picked) => conversation.answer(chat, &id, picked),
        ChatMessage::Stop => {
            conversation.stop(chat);
            true
        }
        ChatMessage::New => {
            conversation.clear(chat, programs);
            true
        }
        ChatMessage::Model(model) => {
            chat.model = model.min(MODELS.len() - 1);
            chat.effort = chat.effort.min(MODELS[chat.model].efforts - 1);
            true
        }
        ChatMessage::Effort(effort) => {
            let model = chat.model.min(MODELS.len() - 1);
            chat.effort = effort.min(MODELS[model].efforts - 1);
            true
        }
        ChatMessage::Word(abouts) => {
            let fresh = conversation.to_word(abouts);
            if fresh.is_empty() {
                return false;
            }
            let replies = sender.clone();
            let backend = model_backend(chat.model);
            let program = programs.for_backend(backend).to_owned();
            let _ = thread::Builder::new()
                .name("ai-wording".to_owned())
                .spawn(move || {
                    let worded = wording::word(backend, &program, &conversation::folder(), &fresh);
                    let _ = replies.send(Message::Chat(ChatMessage::Worded(fresh, worded)));
                });
            false
        }
        ChatMessage::Worded(abouts, worded) => match worded {
            Ok(questions) => {
                conversation.worded(chat, abouts, questions);
                true
            }
            Err(error) => {
                debug!("cannot word the chat's suggestions: {error}");
                false
            }
        },
        ChatMessage::Streamed(run, streamed) => conversation.streamed(chat, run, streamed),
    }
}

fn begin(
    state: &mut State,
    settings: &Settings,
    sources: &[Source],
    sender: &Sender<Message>,
) -> usize {
    state.attempted_at = Some(time::now_ms());
    state.refreshing = !sources.is_empty();
    for &source in sources {
        let replies = sender.clone();
        let program = settings.command(source).to_owned();
        if let Err(error) = thread::Builder::new()
            .name(format!("ai-{}", source.name()))
            .spawn(move || {
                let result = providers::fetch(source, &program, |identity, snapshot| {
                    let _ = replies.send(Message::Snapshot(identity, snapshot));
                });
                let _ = replies.send(Message::Read(source, result));
            })
        {
            let _ = sender.send(Message::Read(
                source,
                Err(format!("cannot start usage collection: {error}").into()),
            ));
        }
    }
    sources.len()
}

/// Keeps what a new reading shows of each limit's window, and sends what it alerts to.
fn settle(state: &mut State, posted: &mut Posted, notices: Vec<Notice>) {
    for window in history::record(state) {
        if let Err(error) = cache::keep(&window) {
            warn!("{error}");
        }
    }
    posted.send(notices);
}

/// True when it changed what is waiting on you.
fn call(
    state: &mut State,
    waiting: &mut Waiting,
    alerts: &mut Alerts,
    posted: &mut Posted,
    settings: &Settings,
    call: Call,
) -> bool {
    let at = time::now_ms();
    match call {
        Call::Tell(hook, told_at) => {
            posted.send(alerts.tell(state, &hook, at).into_iter().collect());
            let settled = requests::settle(state, waiting, &hook, told_at);
            hook::apply(Arc::make_mut(&mut state.sessions), &hook, at);
            settled
        }
        Call::Ask(hook, asked_at, reply) => {
            alerts.asked(&hook.from().session);
            let wait_ms =
                i64::try_from(settings.sessions.answer_seconds * 1000).unwrap_or(i64::MAX);
            waiting.ask(state, &hook, reply, asked_at.min(at), wait_ms);
            true
        }
    }
}

/// The model a new chat starts with, and how hard it thinks.
fn starting(settings: &Settings) -> (usize, usize) {
    let model = model_index(&settings.chat.model);
    let effort = effort_index(&settings.chat.effort).min(MODELS[model].efforts - 1);
    (model, effort)
}

/// Whether the settings ask for other usage, or for it to be read differently.
fn usage_changed(before: &Settings, after: &Settings) -> bool {
    before.sources != after.sources
        || before.alerts != after.alerts
        || before.claude != after.claude
        || before.agy != after.agy
        || before.codex != after.codex
}

fn work(
    feed: &Feed<State, Event>,
    latest: &Current<Settings>,
    requests: &Receiver<Message>,
    sender: &Sender<Message>,
    pending: &AtomicBool,
) -> Ended {
    let mut settings = latest.get();
    let mut interval = Duration::from_secs(settings.refresh_minutes * 60);
    let started = time::now_ms();
    let windows = cache::windows(started).unwrap_or_else(|error| {
        warn!("{error}");
        Vec::new()
    });
    let (initial_model, initial_effort) = starting(&settings);
    let mut state = State {
        mascot: settings.mascot,
        windows: Arc::new(windows),
        chat: Arc::new(Chat {
            model: initial_model,
            effort: initial_effort,
            ..Chat::default()
        }),
        ..State::default()
    };
    let mut tracker = Tracker::default();
    let mut waiting = Waiting::default();
    let mut alerts = Alerts::default();
    let mut posted = Posted::default();
    let mut told = Told::open(paths::state().map(|state| state.join("ai-failures.json")));
    let mut conversation = Conversation::open(
        paths::state().map(|state| state.join("chats.json")),
        Programs {
            claude: &settings.claude,
            agy: &settings.agy,
        },
    );
    let mut chatted = Instant::now();
    let mut in_flight = begin(&mut state, &settings, &settings.sources, sender);
    let mut next_poll = Instant::now() + interval;
    let mut queued = false;
    // Refresh asked for by hand, which asks the usage API whenever it allows.
    let mut by_hand = false;
    let mut fetched = Instant::now();
    let mut claude_asked = fetched;
    let mut claude_said: HashMap<String, Vec<hook::Reading>> = HashMap::new();
    // The status line's latest reading of each window, and when it came.
    let mut claude_live: Vec<(Instant, hook::Reading)> = Vec::new();
    // While the usage API asked to be left alone.
    let mut claude_wait: Option<Instant> = None;
    // The latest passed reset the usage API was asked about, so each reset asks it only once.
    let mut claude_reset: Option<i64> = None;
    let mut claude_again: Option<Instant> = None;
    let mut backoff = BACKOFF_FIRST;
    // How many islands have its panel open.
    let mut watched = 0usize;
    if !feed.publish(state.clone()) {
        return Ended::Unwanted;
    }
    loop {
        let stale = state
            .sessions
            .iter()
            .map(|session| session.active_at + STALE_MS)
            .min();
        let due = waiting
            .next_due(&state)
            .into_iter()
            .chain(alerts.next_due())
            .chain(stale)
            .min()
            .map(|at| {
                Instant::now()
                    + Duration::from_millis(u64::try_from(at - time::now_ms()).unwrap_or(0))
            });
        // A reply waiting to be seen is kept however long that takes.
        let idle_chat = (!state.chat.busy
            && !state.chat.lines.is_empty()
            && (!state.away.waits() || conversation.can_rest())
            && watched == 0)
            .then_some(chatted + CHAT_IDLE);
        let timeout = due
            .into_iter()
            .chain(idle_chat)
            .chain([next_poll])
            .chain(claude_again.filter(|_| in_flight == 0))
            .min()
            .unwrap_or(next_poll)
            .saturating_duration_since(Instant::now());
        let mut changed = false;
        let mut asked = false;
        match requests.recv_timeout(timeout) {
            Ok(Message::Refresh) => {
                pending.store(false, Ordering::Relaxed);
                queued = true;
                by_hand = true;
            }
            Ok(Message::Opened) => {
                watched += 1;
                if fetched.elapsed() >= interval {
                    queued = true;
                }
            }
            Ok(Message::Closed) => {
                watched = watched.saturating_sub(1);
                chatted = Instant::now();
            }
            Ok(Message::Seen) => {
                if !state.chat.busy && state.away.waits() {
                    state.away = Away::Seen;
                    chatted = Instant::now();
                    changed = true;
                }
            }
            Ok(Message::Reloaded) => {
                let before = std::mem::replace(&mut settings, latest.get());
                interval = Duration::from_secs(settings.refresh_minutes * 60);
                next_poll = next_poll.min(Instant::now() + interval);
                state.mascot = settings.mascot;
                let start = starting(&settings);
                if start != starting(&before) && state.chat.lines.is_empty() && !state.chat.busy {
                    let chat = Arc::make_mut(&mut state.chat);
                    (chat.model, chat.effort) = start;
                }
                if usage_changed(&before, &settings) {
                    tracker.keep_wanted(&mut state, &settings);
                    queued = true;
                    by_hand = true;
                }
                if !settings.sessions.enable {
                    asked = waiting.give_back(&mut state);
                    Arc::make_mut(&mut state.sessions).clear();
                }
                changed = true;
            }
            // From a source or hooks turned off while they were still at it.
            Ok(Message::Snapshot(..)) if !settings.sources.contains(&Source::Claude) => {}
            Ok(Message::Read(source, _)) if !settings.sources.contains(&source) => {
                in_flight = in_flight.saturating_sub(1);
                state.refreshing = in_flight > 0;
                changed = true;
            }
            Ok(Message::Call(_)) if !settings.sessions.enable => {}
            Ok(Message::Snapshot(identity, snapshot)) => {
                tracker.restore_claude(&mut state, identity.as_deref(), snapshot, &settings);
                changed = true;
            }
            Ok(Message::Read(source, mut result)) => {
                if let (Source::Claude, Ok(report)) = (source, &mut result) {
                    let live: Vec<hook::Reading> = claude_live
                        .iter()
                        .filter(|(heard, _)| heard.elapsed() < CLAUDE_EVERY)
                        .map(|(_, reading)| reading.clone())
                        .collect();
                    providers::claude::live::keep_live(report, &live);
                }
                match &result {
                    Ok(report) => {
                        told.forget(source.name());
                        debug!(
                            source = source.name(),
                            providers = report.providers.len(),
                            issues = report.issues.len(),
                            "AI usage refreshed"
                        );
                    }
                    Err(failure) => {
                        if online::now() && told.is_news(source.name(), &failure.message) {
                            warn!(
                                source = source.name(),
                                "AI usage refresh failed: {}", failure.message
                            );
                        } else {
                            debug!(
                                source = source.name(),
                                "AI usage refresh failed: {}", failure.message
                            );
                        }
                    }
                }
                // Asked to slow down: nothing asks again until the wait is over.
                let slowed = match &result {
                    Err(Failure {
                        wait: Some(asked), ..
                    }) => {
                        let wait = asked.unwrap_or(backoff).min(WAIT_MOST);
                        backoff = (backoff * 2).min(BACKOFF_MOST);
                        claude_wait = Some(Instant::now() + wait);
                        claude_again = claude_wait;
                        Some(wait)
                    }
                    Ok(_) if source == Source::Claude => {
                        backoff = BACKOFF_FIRST;
                        claude_wait = None;
                        claude_again = None;
                        None
                    }
                    Err(_) if source == Source::Claude => {
                        claude_again = Some(Instant::now() + interval);
                        None
                    }
                    _ => None,
                };
                let notices = tracker.apply(
                    &mut state,
                    source,
                    result.map_err(|failure| failure.message),
                    &settings,
                );
                if let Some(wait) = slowed {
                    let at = time::now_ms();
                    let again = at + i64::try_from(wait.as_millis()).unwrap_or(i64::MAX / 2);
                    if let Some(issue) = Arc::make_mut(&mut state.issues)
                        .iter_mut()
                        .find(|issue| issue.source == source)
                    {
                        issue.message = format!(
                            "The usage API asked island to slow down; it asks again at {}",
                            format::clock(again)
                        );
                    }
                }
                settle(&mut state, &mut posted, notices);
                in_flight = in_flight.saturating_sub(1);
                state.refreshing = in_flight > 0;
                changed = true;
            }
            Ok(Message::Call(Call::Tell(Hook::Usage { from, readings }, _))) => {
                let now = time::now_ms();
                let readings =
                    providers::claude::live::news(&mut claude_said, from.session, readings);
                if let Some(report) = providers::claude::live::status_line(&state, &readings, now) {
                    let claude_heard = Instant::now();
                    for reading in readings
                        .iter()
                        .filter(|reading| reading.resets_at.is_none_or(|at| at > now))
                    {
                        claude_live.retain(|(_, kept)| kept.id != reading.id);
                        claude_live.push((claude_heard, reading.clone()));
                    }
                    let notices = tracker.apply(&mut state, Source::Claude, Ok(report), &settings);
                    settle(&mut state, &mut posted, notices);
                    changed = true;
                }
            }
            Ok(Message::Call(hook_call)) => {
                asked = call(
                    &mut state,
                    &mut waiting,
                    &mut alerts,
                    &mut posted,
                    &settings,
                    hook_call,
                );
                changed = true;
            }
            Ok(Message::Answer(id, answer)) => {
                asked = waiting.answer(&mut state, id, &answer);
                changed = asked;
            }
            Ok(Message::Hold(island, over)) => {
                changed = waiting.hold(&mut state, island, over, time::now_ms());
            }
            Ok(Message::Chat(message)) => {
                chatted = Instant::now();
                changed = chat(&mut state, &mut conversation, &settings, sender, message);
            }
            Ok(Message::Redeem(provider)) => {
                changed = redeem(&mut state, sender, &provider);
            }
            Ok(Message::Redeemed(result)) => {
                state.redeem.busy = false;
                match result {
                    Ok(()) => {
                        state.redeem.done = state.redeem.done.wrapping_add(1);
                        for provider in Arc::make_mut(&mut state.providers)
                            .iter_mut()
                            .filter(|provider| provider.source == Source::Claude)
                        {
                            if let Some(credits) = &mut provider.credits
                                && credits.next.take().is_some()
                            {
                                credits.count = credits.count.saturating_sub(1);
                            }
                        }
                        claude_wait = None;
                        queued = true;
                        by_hand = true;
                    }
                    Err(error) => {
                        warn!("{error}");
                        state.redeem.failed = Some(error);
                    }
                }
                changed = true;
            }
            Ok(Message::Online) => {
                if claude_wait.is_none_or(|until| Instant::now() >= until) && claude_again.is_some()
                {
                    claude_again = Some(Instant::now());
                }
                queued |= !state.issues.is_empty();
            }
            Ok(Message::Unfail) => {
                changed = state.redeem.failed.take().is_some();
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return Ended::Unwanted,
        }
        let at = time::now_ms();
        if waiting.expire(&mut state, at) {
            asked = true;
            changed = true;
        }
        posted.send(alerts.due(&state, at));
        let instant = Instant::now();
        let claude_allowed = claude_wait.is_none_or(|until| instant >= until);
        // A reset that has passed leaves the last reading out of date, and the status line
        // repeats it until Claude Code asks again, so the usage API is asked for the new window.
        let reset = providers::claude::live::passed_reset(&state, at)
            .filter(|reset| claude_reset.is_none_or(|asked| *reset > asked));
        let retry = claude_again.is_some_and(|again| instant >= again);
        if (reset.is_some() || retry) && claude_allowed {
            queued = true;
        }
        if in_flight == 0 && (queued || instant >= next_poll) {
            // Claude's usage API only when it allows, and when it is due, a reset has passed or a
            // refresh was asked for by hand.
            let claude = claude_allowed
                && (by_hand
                    || reset.is_some()
                    || retry
                    || instant.duration_since(claude_asked) >= CLAUDE_EVERY);
            let asking: Vec<Source> = settings
                .sources
                .iter()
                .copied()
                .filter(|source| *source != Source::Claude || claude)
                .collect();
            if claude || !settings.sources.contains(&Source::Claude) {
                claude_again = None;
            }
            if asking.contains(&Source::Claude) {
                claude_asked = instant;
                claude_reset = reset.or(claude_reset);
            }
            in_flight = begin(&mut state, &settings, &asking, sender);
            next_poll = instant + interval;
            queued = false;
            by_hand = false;
            fetched = instant;
            changed = true;
        } else if in_flight > 0 && instant >= next_poll {
            next_poll = instant + interval;
        }
        if state
            .sessions
            .iter()
            .any(|session| at - session.active_at >= STALE_MS)
        {
            Arc::make_mut(&mut state.sessions).retain(|session| at - session.active_at < STALE_MS);
            changed = true;
        }
        if !state.chat.busy
            && !state.chat.lines.is_empty()
            && watched == 0
            && instant >= chatted + CHAT_IDLE
        {
            if !state.away.waits() {
                let programs = Programs {
                    claude: &settings.claude,
                    agy: &settings.agy,
                };
                conversation.clear(Arc::make_mut(&mut state.chat), programs);
                changed = true;
            } else if conversation.can_rest() {
                debug!("stopping the chat's process until its reply is seen");
                conversation.rest();
            }
        }
        let away = state.away.next(
            Reply {
                busy: state.chat.busy,
                asking: state.chat.waiting().is_some(),
                failed: state.chat.error.is_some(),
            },
            watched > 0,
        );
        if away != state.away {
            debug!(?away, "chat away changed");
            state.away = away;
            changed = true;
        }
        posted.keep(&state);
        if changed && !feed.publish(state.clone()) {
            return Ended::Unwanted;
        }
        if asked {
            feed.send(Event::Requests(Waiting::ids(&state)));
        }
    }
}

/// Forwards hook calls from the bus to the worker.
fn relay(sender: Sender<Message>) -> Sender<Call> {
    let (calls, incoming) = mpsc::channel::<Call>();
    supervisor::forward("ai-hooks-relay", incoming, sender, Message::Call);
    calls
}

/// Answers Claude Code's hooks until the result is dropped.
fn serve_hooks(feed: &Feed<State, Event>, requests: &Sender<Message>) -> Sender<()> {
    let (stop, stopped) = mpsc::channel::<()>();
    let calls = relay(requests.clone());
    feed.clone()
        .supervise(move |_| hook::server::serve(calls.clone(), &stopped));
    stop
}

pub(super) fn start(feed: Feed<State, Event>) -> Ai {
    let settings: Current<Settings> = feed.current();
    let (requests, incoming) = mpsc::channel();
    let pending = Arc::new(AtomicBool::new(false));
    let hooks = settings
        .get()
        .sessions
        .enable
        .then(|| serve_hooks(&feed, &requests));
    let kept = feed.clone();
    let back = requests.clone();
    online::listen(move || {
        let _ = back.send(Message::Online);
    });
    let worker_sender = requests.clone();
    let worker_settings = settings.clone();
    let worker_pending = pending.clone();
    feed.supervise(move |feed| {
        work(
            feed,
            &worker_settings,
            &incoming,
            &worker_sender,
            &worker_pending,
        )
    });
    Ai {
        settings,
        feed: kept,
        requests,
        pending,
        hooks: RefCell::new(hooks),
    }
}
