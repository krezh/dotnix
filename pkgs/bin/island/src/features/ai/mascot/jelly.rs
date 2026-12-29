//! Jelly, the panel's mascot: its mood from active sessions and the configured quota fleet, and
//! the header lead naming what the AI panel is doing across harnesses.

use super::body::{self, Activity, Mood, Work};
use crate::features::ai::{
    Ai,
    chat::conversation::Chat,
    providers::usage::overview,
    sessions::session::{Activity as SessionActivity, Live, Session, StepState},
    state::{Source, State},
    view::{Tab, View},
};
use crate::{
    features::PanelCx,
    panel::HeaderLead,
    theme::{
        GREEN, LAVENDER, MAUVE, OVERLAY1, OVERLAY2, PEACH, RED, SAPPHIRE, SKY, TEAL, YELLOW,
    },
    units::plural,
};

const LARGE: f32 = 52.0;
const TIRES_FROM: f64 = 60.0;

fn mix(from: u32, to: u32, t: f32) -> u32 {
    let at = |shift: u32| {
        let (a, b) = (
            ((from >> shift) & 0xff) as f32,
            ((to >> shift) & 0xff) as f32,
        );
        ((a + (b - a) * t).clamp(0.0, 255.0).round() as u32) << shift
    };
    at(16) | at(8) | at(0)
}

fn work_from_doing(doing: &str) -> Work {
    if doing.starts_with("Reading") || doing.starts_with("Fetching") {
        Work::Reading
    } else if doing.starts_with("Writing") || doing.starts_with("Editing") {
        Work::Writing
    } else if doing.starts_with("Searching") || doing.starts_with("Finding") {
        Work::Searching
    } else if doing.starts_with("Running an agent") {
        Work::Delegating
    } else if doing.starts_with("Running") {
        Work::Running
    } else {
        Work::Thinking
    }
}

fn session_work(session: &Session) -> Work {
    let current = session
        .history
        .last()
        .and_then(|exchange| {
            exchange
                .steps
                .iter()
                .rev()
                .find(|step| step.state == StepState::Now)
        });
    let Some(step) = current else {
        return work_from_doing(&session.doing);
    };
    match step.verb.as_str() {
        "Read" | "Fetch" => Work::Reading,
        "Write" | "Edit" => Work::Writing,
        "Search" | "Find" | "Search the web" => Work::Searching,
        "Agent" => Work::Delegating,
        "Run" | "" => Work::Running,
        other => match &step.live {
            Some(Live::Reading { .. }) => Work::Reading,
            Some(Live::Editing { .. }) => Work::Writing,
            Some(Live::Running { .. }) => Work::Running,
            None => {
                let lower = other.to_ascii_lowercase();
                if lower.contains("read") || lower.contains("fetch") || lower.contains("get") {
                    Work::Reading
                } else if lower.contains("write")
                    || lower.contains("edit")
                    || lower.contains("create")
                    || lower.contains("update")
                {
                    Work::Writing
                } else if lower.contains("search")
                    || lower.contains("find")
                    || lower.contains("grep")
                {
                    Work::Searching
                } else if lower.contains("agent") {
                    Work::Delegating
                } else {
                    Work::Running
                }
            }
        },
    }
}

fn chat_work(chat: &Chat) -> Work {
    match chat.activity.as_deref() {
        Some("reading a page") => Work::Reading,
        Some("searching the web") => Work::Searching,
        Some("writing a question") => Work::Writing,
        Some(_) => Work::Running,
        None => {
            if chat
                .lines
                .last()
                .is_some_and(|line| !line.mine && !line.text.is_empty())
            {
                Work::Writing
            } else {
                Work::Thinking
            }
        }
    }
}

pub(in crate::features::ai) fn activity(state: &State) -> Activity {
    if !state.requests.is_empty() || state.chat.waiting().is_some() {
        return Activity::Asking;
    }
    if let Some(session) = state
        .sessions
        .iter()
        .find(|session| session.activity == SessionActivity::Working)
    {
        return Activity::Busy(session_work(session));
    }
    if state.chat.busy {
        return Activity::Busy(chat_work(&state.chat));
    }
    let fleet = overview::all_fleet_counts(state);
    if fleet.with_limits > 0 && fleet.ready_with_limits == 0 {
        Activity::Asleep
    } else {
        Activity::Rest
    }
}

pub(in crate::features::ai) fn mood(state: &State, near: bool) -> Mood {
    let providers: Vec<_> = state
        .providers
        .iter()
        .filter(|provider| !provider.is_empty())
        .collect();
    let seen = overview::accounts(&providers);
    let with_limits: Vec<_> = seen
        .iter()
        .filter(|seen| !seen.provider.limits.is_empty())
        .collect();
    let tired = if with_limits.is_empty() {
        0.0
    } else {
        let sum: f32 = with_limits
            .iter()
            .map(|seen| {
                let peak = seen
                    .provider
                    .limits
                    .iter()
                    .map(|limit| limit.used)
                    .fold(0.0, f64::max);
                ((peak - TIRES_FROM) / (100.0 - TIRES_FROM)).clamp(0.0, 1.0) as f32
            })
            .sum();
        let any_out = with_limits.iter().any(|seen| {
            seen.provider.severity() == crate::features::ai::state::Severity::Exhausted
        });
        let avg = sum / with_limits.len() as f32;
        if any_out { avg.max(0.25) } else { avg }
    };
    let activity = activity(state);
    let loading = state.refreshing;
    let warning = !state.issues.is_empty() || state.chat.error.is_some();
    let color = match activity {
        Activity::Rest if loading => SAPPHIRE,
        Activity::Rest if warning => RED,
        Activity::Rest => LAVENDER,
        Activity::Busy(Work::Reading) => SKY,
        Activity::Busy(Work::Writing) => PEACH,
        Activity::Busy(Work::Running) => TEAL,
        Activity::Busy(Work::Searching) => SAPPHIRE,
        Activity::Busy(Work::Thinking) => MAUVE,
        Activity::Busy(Work::Delegating) => LAVENDER,
        Activity::Asking => YELLOW,
        Activity::Asleep => OVERLAY1,
    };
    Mood {
        activity,
        tired,
        color: if activity == Activity::Asleep {
            color
        } else {
            mix(color, OVERLAY2, tired * 0.5)
        },
        cheer_color: GREEN,
        near,
        loading,
        warning,
    }
}

pub(in crate::features::ai) fn overline(sources: &[Source]) -> String {
    let names: Vec<&str> = [Source::Claude, Source::Agy, Source::Codex]
        .into_iter()
        .filter(|source| sources.contains(source))
        .map(Source::name)
        .collect();
    match names.as_slice() {
        [] => "AI".to_owned(),
        [only] => format!("AI · {only}"),
        [head @ .., last] => format!("AI · {} & {last}", head.join(", ")),
    }
}

pub(in crate::features::ai) fn title(sources: &[Source], state: &State, tab: Tab) -> String {
    match activity(state) {
        Activity::Asking => match state.requests.first() {
            Some(request) => format!("Waiting on you · {}", request.project),
            None => "Waiting on you · Chat".to_owned(),
        },
        Activity::Busy(_) => state
            .sessions
            .iter()
            .find(|session| session.activity == SessionActivity::Working)
            .map_or_else(
                || {
                    if state.chat.busy {
                        let replying = state.chat.lines.last().is_some_and(|line| !line.mine);
                        let doing = state.chat.activity.as_deref().unwrap_or(if replying {
                            "writing"
                        } else {
                            "thinking"
                        });
                        format!("Chat · {doing}")
                    } else {
                        "Working".to_owned()
                    }
                },
                |session| {
                    if session.doing.is_empty() {
                        format!("Working · {}", session.project)
                    } else {
                        format!("Working · {}", session.doing)
                    }
                },
            ),
        Activity::Asleep | Activity::Rest if tab == Tab::Usage => {
            let fleet = overview::fleet_counts(sources, state);
            match fleet.total {
                0 if sources.is_empty() => "Sources disabled".to_owned(),
                0 if state.refreshing => "Fetching quotas…".to_owned(),
                0 if !state.issues.is_empty() => "Refresh failed".to_owned(),
                0 => "No quota data".to_owned(),
                1 if fleet.ready == 0 => "Limit reached".to_owned(),
                1 if fleet.hot > 0 => "1 pool pacing hot".to_owned(),
                1 => "Within quota".to_owned(),
                _ if fleet.ready == 0 => "All limits exhausted".to_owned(),
                total if fleet.ready == total && fleet.hot > 0 => {
                    format!("{total} ready · {} hot", fleet.hot)
                }
                total if fleet.ready == total => format!("{total} accounts ready"),
                total => format!("{} of {total} accounts ready", fleet.ready),
            }
        }
        Activity::Asleep if state.sessions.is_empty() => {
            let fleet = overview::fleet_counts(sources, state);
            if fleet.total > 1 {
                "All limits exhausted".to_owned()
            } else {
                "Limit reached".to_owned()
            }
        }
        Activity::Asleep | Activity::Rest => match state.sessions.len() {
            0 => "No sessions".to_owned(),
            count => plural(count, "session", "sessions"),
        },
    }
}

pub(in crate::features::ai) fn lead(
    ai: &Ai,
    state: &State,
    view: &View,
    p: &PanelCx<'_>,
) -> Option<HeaderLead> {
    let pose = view.pose()?;
    let settings = ai.settings.get();
    Some(HeaderLead {
        mark: body::mark(pose),
        size: LARGE,
        overline: overline(&settings.sources).into(),
        after: Vec::new(),
        title: title(&settings.sources, state, view.tab).into(),
        title_size: None,
        title_color: None,
        on_click: Some(p.on_local::<Ai>(|_, view| view.poke())),
        on_point: Some(p.on_point::<Ai>(|_, view, at| view.point(at))),
    })
}
