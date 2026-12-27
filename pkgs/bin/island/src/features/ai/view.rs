use std::{
    cell::Cell,
    collections::{HashMap, HashSet},
    rc::Rc,
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
    time::{Duration, Instant},
};

use super::{
    mascot::{Body, Mood, Pose, jelly},
    providers::{claude::hook, usage::model::sort_providers},
    questions::Asker,
    runtime::Held,
    sessions::session::{Activity, Question, Request},
    settings::Mascot,
    state::{Provider, Source, State},
};
use crate::{components::reveal, features::Local, spring::Spring, stage::SHAPE_SPRING};

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(super) struct Account {
    source: Source,
    id: String,
}

impl Account {
    pub(super) fn of(provider: &Provider) -> Self {
        Self {
            source: provider.source,
            id: provider.id.clone(),
        }
    }

    pub(super) fn matches(&self, provider: &Provider) -> bool {
        self.source == provider.source && self.id == provider.id
    }

    pub(super) fn element_id(&self) -> String {
        format!("ai-account-{}-{}", self.source.name(), self.id)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tab {
    Chat,
    #[default]
    Usage,
}

impl Tab {
    pub(super) const ALL: [Tab; 2] = [Tab::Chat, Tab::Usage];
    pub(super) fn glyph(self) -> &'static str {
        match self {
            Tab::Chat => "ai-chat",
            Tab::Usage => "ai-usage",
        }
    }

    pub(super) fn label(self) -> &'static str {
        match self {
            Tab::Chat => "Chat",
            Tab::Usage => "Usage",
        }
    }
}

/// How far into the questions asked you are, and what you picked or typed for each.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Picks {
    pub(super) step: usize,
    answers: Vec<Given>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Given {
    chosen: Vec<usize>,
    typed: Option<String>,
}

impl Picks {
    fn given(&mut self, step: usize) -> &mut Given {
        if self.answers.len() <= step {
            self.answers.resize_with(step + 1, Given::default);
        }
        &mut self.answers[step]
    }

    /// Picks `option` of question `step`; one of a single choice replaces the last answer.
    pub(super) fn pick(&mut self, step: usize, option: usize, multi: bool) {
        let given = self.given(step);
        if !multi {
            given.chosen = vec![option];
            given.typed = None;
        } else if let Some(at) = given.chosen.iter().position(|picked| *picked == option) {
            given.chosen.remove(at);
        } else {
            given.chosen.push(option);
        }
    }

    /// Answers question `step` in your own words, in place of what was picked for a single choice.
    pub(super) fn write(&mut self, step: usize, text: String, multi: bool) {
        let given = self.given(step);
        given.typed = Some(text);
        if !multi {
            given.chosen.clear();
        }
    }

    /// Takes back your own words for question `step`.
    pub(super) fn erase(&mut self, step: usize) {
        self.given(step).typed = None;
    }

    pub(super) fn has(&self, step: usize, option: usize) -> bool {
        self.answers
            .get(step)
            .is_some_and(|given| given.chosen.contains(&option))
    }

    pub(super) fn typed(&self, step: usize) -> Option<&str> {
        self.answers.get(step)?.typed.as_deref()
    }

    /// How many answers question `step` has.
    pub(super) fn count(&self, step: usize) -> usize {
        self.answers.get(step).map_or(0, |given| {
            given.chosen.len() + usize::from(given.typed.is_some())
        })
    }

    /// Whether any question has an answer.
    pub(super) fn answered(&self) -> bool {
        (0..self.answers.len()).any(|step| self.count(step) > 0)
    }

    /// The labels picked for each of `questions`, as they are listed, then your own words.
    pub(super) fn answers(&self, questions: &[Question]) -> Vec<Vec<String>> {
        questions
            .iter()
            .enumerate()
            .map(|(step, question)| {
                question
                    .options
                    .iter()
                    .enumerate()
                    .filter(|(option, _)| self.has(step, *option))
                    .map(|(_, (label, _))| label.clone())
                    .chain(self.typed(step).map(str::to_owned))
                    .collect()
            })
            .collect()
    }
}

/// Tells one island's view from another's, as the pointer holds requests over it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Number(pub(super) u64);

impl Default for Number {
    fn default() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        Self(NEXT.fetch_add(1, Ordering::Relaxed))
    }
}

/// The tab being left and how far across the picked one has come, 0 to 1.
pub(super) struct Passing {
    pub(super) from: Option<Tab>,
    pub(super) at: Spring,
    pub(super) width: Rc<Cell<Option<f32>>>,
}

impl Default for Passing {
    fn default() -> Self {
        Self {
            from: None,
            at: Spring::new(1.0, SHAPE_SPRING, 0.001),
            width: Rc::default(),
        }
    }
}

const STEADY: Duration = Duration::from_millis(300);

#[derive(Default)]
pub struct View {
    pub(super) number: Number,
    order: Vec<Account>,
    seen: Option<Arc<Vec<Provider>>>,
    widget_providers: Arc<Vec<Provider>>,
    open: bool,
    pub(super) tab: Tab,
    pub(super) passing: Passing,
    expanded: HashSet<Account>,
    toggled_accounts: HashSet<Account>,
    /// The chat's turns as the panel opened: what came before is history, shown still; only what
    /// arrives while it shows moves in.
    pub(super) seen_lines: usize,
    /// Requests waiting now, which keep the pop-up showing.
    pending: Vec<u64>,
    picks: HashMap<u64, Picks>,
    /// The same for what the chat asks, by the question's own id, kept while the panel is closed.
    chat_picks: Option<(String, Picks)>,
    pub(super) draft: String,
    /// The chat's model list is open.
    pub(super) picking_model: bool,
    /// The chat's effort list is open.
    pub(super) picking_effort: bool,
    /// Your question at this line is in the field to be asked again; what follows it is faded.
    pub(super) editing: Option<usize>,
    /// Your question at this line had the pointer last, so its actions show.
    pub(super) hovered_mine: Option<usize>,
    /// How many times the panel opened, so the starters show other examples each time.
    pub(super) opens: usize,
    /// A suggestion picked then is typing itself into the field.
    pub(super) typing: Option<Instant>,
    /// The requests as last seen, to tell which went.
    known: Vec<Request>,
    /// Until when each one just gone is still on its way out.
    leaving: Vec<Instant>,
    moved: Option<Instant>,
    /// This island's Jelly, unless the mascot is off.
    jelly: Option<Body>,
    /// The pointer is over the island.
    near: bool,
    /// What waits on you is held while the pointer is over the island.
    pub(super) held: Option<Held>,
    /// Sessions at work as last seen, to cheer when one finishes.
    working: HashSet<String>,
    /// The chat was answering as last seen, to cheer when the answer is in.
    chatting: bool,
    /// The account whose saved reset the card asks about.
    pub(super) resetting: Option<Account>,
    /// Resets spent as last seen, to put the card away once one is.
    spent: u32,
}

impl View {
    /// Slides to `tab`, turning back from wherever it is if that is the one being left.
    pub(super) fn pick_tab(&mut self, tab: Tab) {
        if tab == self.tab {
            return;
        }
        let back = self.passing.from == Some(tab);
        let at = if back {
            1.0 - self.passing.at.value()
        } else {
            0.0
        };
        self.picking_model = false;
        self.picking_effort = false;
        self.passing.from = Some(self.tab);
        self.passing.width.set(None);
        self.tab = tab;
        self.passing.at.reset(at);
        self.passing.at.retarget(1.0, SHAPE_SPRING);
    }

    pub(super) fn sync(&mut self, state: &State, open: bool) {
        // One answered or timed out takes a moment to go, and presses wait for it.
        let now = Instant::now();
        for _ in self
            .known
            .iter()
            .filter(|known| !state.requests.iter().any(|request| request.id == known.id))
        {
            self.leaving.push(now + reveal::LEAVE);
            self.moved = Some(now);
        }
        if state
            .requests
            .iter()
            .any(|request| !self.known.iter().any(|known| known.id == request.id))
        {
            self.moved = Some(now);
        }
        self.known = state.requests.to_vec();
        self.sync_jelly(state, now);
        if open && !self.open {
            self.seen_lines = state.chat.lines.len();
            self.opens += 1;
        }
        if self
            .chat_picks
            .as_ref()
            .is_some_and(|(id, _)| state.chat.waiting().is_none_or(|asked| asked.id != *id))
        {
            self.chat_picks = None;
        }
        let lines = &state.chat.lines;
        if self
            .editing
            .is_some_and(|index| state.chat.busy || !lines.get(index).is_some_and(|line| line.mine))
        {
            self.editing = None;
            self.draft.clear();
        }
        if self.hovered_mine.is_some_and(|index| index >= lines.len()) {
            self.hovered_mine = None;
        }
        if !open || self.spent != state.redeem.done {
            self.resetting = None;
        }
        self.spent = state.redeem.done;
        if !self.has_providers(state) {
            self.widget_providers = widget_providers(state);
            self.seen = Some(state.providers.clone());
        } else if self.open == open {
            return;
        }
        self.open = open;
        if !open {
            self.order.clear();
        } else {
            self.order.retain(|account| {
                state
                    .providers
                    .iter()
                    .any(|provider| !provider.is_empty() && account.matches(provider))
            });
        }
        for provider in state
            .providers
            .iter()
            .filter(|provider| !provider.is_empty())
        {
            if !self.order.iter().any(|account| account.matches(provider)) {
                self.order.push(Account::of(provider));
            }
        }
    }

    fn has_providers(&self, state: &State) -> bool {
        self.seen
            .as_ref()
            .is_some_and(|seen| Arc::ptr_eq(seen, &state.providers))
    }

    pub(super) fn widget_state(view: Option<&Self>, state: &State) -> State {
        let providers = match view {
            Some(view) if view.has_providers(state) => view.widget_providers.clone(),
            _ => widget_providers(state),
        };
        State {
            providers,
            ..state.clone()
        }
    }

    pub(super) fn ordered<'a>(&self, state: &'a State) -> Vec<&'a Provider> {
        if self.order.is_empty() {
            return state
                .providers
                .iter()
                .filter(|provider| !provider.is_empty())
                .collect();
        }
        self.order
            .iter()
            .filter_map(|account| {
                state
                    .providers
                    .iter()
                    .find(|provider| !provider.is_empty() && account.matches(provider))
            })
            .collect()
    }
}

impl View {
    fn sync_jelly(&mut self, state: &State, now: Instant) {
        if state.mascot == Mascot::Off {
            self.jelly = None;
            return;
        }
        let mood = jelly::mood(state, self.near);
        let seed = self.number.0;
        let lively = state.mascot == Mascot::Lively;
        let body = self
            .jelly
            .get_or_insert_with(|| Body::new(lively, mood, now, seed));
        body.set_lively(lively);
        body.set(mood, now);
        let working: HashSet<String> = state
            .sessions
            .iter()
            .filter(|session| session.activity == Activity::Working)
            .map(|session| session.id.clone())
            .collect();
        // A session that stopped working and now waits for your next prompt has finished.
        let finished = self
            .working
            .iter()
            .filter(|id| {
                state.sessions.iter().any(|session| {
                    session.id == **id
                        && session.activity == Activity::Idle
                        && !hook::halted(session)
                })
            })
            .count();
        let answered = self.chatting
            && !state.chat.busy
            && state.chat.error.is_none()
            && state.chat.lines.last().is_some_and(|line| !line.mine);
        let done = finished + usize::from(answered);
        if done > 0 && state.requests.is_empty() {
            body.cheer(now, done as u32);
        }
        self.working = working;
        self.chatting = state.chat.busy;
    }

    pub(super) fn pose(&self) -> Option<Pose> {
        self.jelly.as_ref().map(|body| body.pose(Instant::now()))
    }

    pub(super) fn poke(&mut self) {
        if let Some(body) = &mut self.jelly {
            body.poke(Instant::now());
        }
    }

    pub(super) fn point(&mut self, at: Option<(f32, f32)>) {
        if let Some(body) = &mut self.jelly {
            body.point(at, Instant::now());
        }
    }

    pub(super) fn set_pending(&mut self, ids: Vec<u64>) {
        self.picks.retain(|id, _| ids.contains(id));
        self.pending = ids;
    }

    pub(super) fn picks(&self, asker: &Asker) -> Picks {
        match asker {
            Asker::Session(id) => self.picks.get(id),
            Asker::Chat(id) => self
                .chat_picks
                .as_ref()
                .filter(|(known, _)| known == id)
                .map(|(_, picks)| picks),
        }
        .cloned()
        .unwrap_or_default()
    }

    pub(super) fn picks_mut(&mut self, asker: &Asker) -> &mut Picks {
        match asker {
            Asker::Session(id) => self.picks.entry(*id).or_default(),
            Asker::Chat(id) => {
                let kept = self.chat_picks.take().filter(|(known, _)| known == id);
                &mut self
                    .chat_picks
                    .insert(kept.unwrap_or_else(|| (id.clone(), Picks::default())))
                    .1
            }
        }
    }

    /// Puts `text` in the field, typing itself in.
    pub(super) fn fill(&mut self, text: String) {
        self.editing = None;
        self.draft = text;
        self.typing = Some(Instant::now());
    }

    /// Puts your question at `index` in the field to ask it again.
    pub(super) fn edit(&mut self, index: usize, text: String) {
        self.editing = Some(index);
        self.draft = text;
    }

    /// Puts back what an edit took out of the field; false when nothing was being edited.
    pub(super) fn cancel_edit(&mut self) -> bool {
        let editing = self.editing.take().is_some();
        if editing {
            self.draft.clear();
        }
        editing
    }

    pub(super) fn is_expanded(&self, account: &Account) -> bool {
        self.expanded.contains(account)
    }

    pub(super) fn was_toggled(&self, account: &Account) -> bool {
        self.toggled_accounts.contains(account)
    }

    pub(super) fn toggle_account(&mut self, account: Account) {
        if !self.expanded.remove(&account) {
            self.expanded.insert(account.clone());
        }
        self.toggled_accounts.insert(account);
    }
    /// With nothing picked, this skips the question.
    pub(super) fn next_question(&mut self, asker: &Asker) {
        if self.steady() {
            self.picks_mut(asker).step += 1;
            self.moved = Some(Instant::now());
        }
    }

    pub(super) fn steady(&self) -> bool {
        self.leaving.is_empty() && self.moved.is_none_or(|at| at.elapsed() >= STEADY)
    }
}

fn widget_providers(state: &State) -> Arc<Vec<Provider>> {
    // agy reports Claude and GPT together in the same third-party quota pool.
    let mut providers = state.providers.clone();
    if providers
        .iter()
        .any(|provider| provider.source == Source::Agy)
    {
        let visible = Arc::make_mut(&mut providers);
        for provider in visible.iter_mut().filter(|p| p.source == Source::Agy) {
            provider.limits.retain(|limit| !limit.id.starts_with("3p-"));
        }
        visible.retain(|provider| !provider.is_empty());
        sort_providers(visible);
    }
    providers
}

impl Local for View {
    fn panel_closed(&mut self) {
        self.order.clear();
        self.expanded.clear();
        self.toggled_accounts.clear();
        self.seen = None;
        self.open = false;
        self.picking_model = false;
        self.picking_effort = false;
        self.passing = Passing::default();
        self.point(None);
    }

    fn popup(&self) -> bool {
        !self.pending.is_empty()
    }

    /// Only the chat is typed into.
    fn keyboard(&self) -> bool {
        self.tab == Tab::Chat
    }

    fn show(&mut self, view: &str) {
        if let Some(tab) = Tab::ALL
            .into_iter()
            .find(|tab| tab.label().eq_ignore_ascii_case(view))
        {
            self.tab = tab;
        }
    }

    fn due(&self) -> Option<Instant> {
        self.leaving
            .iter()
            .copied()
            .chain(self.jelly.as_ref().and_then(Body::due))
            .min()
    }

    fn advance(&mut self, dt: f32, now: Instant) {
        self.passing.at.advance(dt, now);
        if self.passing.at.is_settled() {
            self.passing.from = None;
        }
        if let Some(body) = &mut self.jelly {
            body.step(dt, now);
        }
    }

    fn is_settled(&self) -> bool {
        self.passing.at.is_settled() && self.jelly.as_ref().is_none_or(Body::is_settled)
    }

    fn is_drifting(&self) -> bool {
        self.jelly.as_ref().is_some_and(|body| {
            body.is_drifting() || (body.is_working() && self.passing.at.is_settled())
        })
    }

    fn is_brisk(&self) -> bool {
        self.passing.at.is_settled()
    }

    fn pointer(&mut self, over: bool) {
        self.near = over;
        if let Some(body) = &mut self.jelly {
            let mood = body.mood();
            body.set(Mood { near: over, ..mood }, Instant::now());
        }
    }
}

impl View {
    /// Lets go of the requests that have gone, and wakes Jelly for what is due.
    pub(super) fn settle(&mut self) {
        let now = Instant::now();
        let before = self.leaving.len();
        self.leaving.retain(|until| *until > now);
        if self.leaving.len() != before {
            self.moved = Some(now);
        }
        if let Some(body) = &mut self.jelly {
            body.wake(now);
        }
    }
}

#[cfg(test)]
#[path = "view_test.rs"]
mod tests;
