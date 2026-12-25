use std::fmt::Write as _;

use super::{
    Ai,
    chat::Away,
    mascot,
    providers::logos,
    sessions::session::Activity,
    settings::Display,
    state::{Provider, Severity, State},
    usage::format,
    view::View,
};
use crate::{
    bar_widget::{BarWidget, Emphasis, Part},
    features::{Surface, WidgetCx},
    panel::SharedString,
    theme::{ACCENT, CRITICAL, GREEN, OVERLAY2, SUBTEXT1, YELLOW},
    time, units,
};

/// Jelly in the bar: a little larger than a glyph, as its face needs the room.
const JELLY: f32 = 22.0;
/// The chat's widget, beside the usage one.
pub(super) const CHAT: &str = "ai-chat";
const CHAT_PANEL: &str = "ai";
const CHAT_VIEW: &str = "chat";
/// How much of the question the chat's widget quotes in its tooltip, in characters.
const TIP_ASKED: usize = 60;

pub(super) fn tooltip(ai: &Ai, state: &State) -> String {
    let settings = ai.settings.get();
    if settings.sources.is_empty() {
        return "AI usage · disabled".to_owned();
    }
    let now = time::now_ms();
    let mut text = String::with_capacity(settings.sources.len() * 96);
    for &source in &settings.sources {
        for provider in state
            .providers
            .iter()
            .filter(|provider| provider.source == source && !provider.is_empty())
        {
            if !text.is_empty() {
                text.push('\n');
            }
            let _ = write!(text, "{} · {}", source.name(), provider.name);
            if !provider.account.is_empty() {
                let _ = write!(text, " · {}", provider.account);
            }
            let _ = write!(
                text,
                " · {} · Last success: {}",
                format::freshness(provider.freshness),
                format::ago(provider.fetched_at, now),
            );
            if provider.freshness.is_fresh() {
                if provider.limits.is_empty() {
                    text.push_str(" · saved resets");
                } else {
                    let _ = write!(text, " · {}", format::status(provider.severity()));
                }
                if let Some(saved) = format::saved_resets(provider) {
                    let _ = write!(text, "\n{saved}");
                }
            } else {
                for limit in &provider.limits {
                    if provider.freshness_of(limit).is_fresh() {
                        let _ = write!(
                            text,
                            "\n  {} · {}",
                            limit.label,
                            format::percent(limit.used),
                        );
                        continue;
                    }
                    let _ = write!(
                        text,
                        "\n  {} · {} last reported",
                        limit.label,
                        format::percent(limit.used),
                    );
                    if limit.resets_at.is_some_and(|at| at <= now) {
                        let _ = write!(
                            text,
                            " · {}",
                            format::reset(limit.resets_at, provider.freshness, now),
                        );
                    }
                }
            }
        }
        for issue in state.issues.iter().filter(|issue| issue.source == source) {
            if !text.is_empty() {
                text.push('\n');
            }
            let _ = write!(text, "{} · {}", source.name(), issue.message);
        }
    }
    if text.is_empty() {
        text.push_str(if state.refreshing {
            "AI usage · refreshing…"
        } else if !state.issues.is_empty() {
            "AI usage · unavailable"
        } else if state.attempted_at.is_none() {
            "AI usage · not refreshed yet"
        } else {
            "AI usage · no usage data"
        });
    }
    text
}

fn account_icon(provider: &Provider, tint: u32, w: &WidgetCx<'_>) -> Part {
    let key = format::glyph(provider);
    let glyph = if key == "ai" {
        None
    } else {
        w.glyph(key).or_else(|| logos::glyph(key))
    };
    match glyph {
        Some(path) => Part::glyph(path, tint),
        None => Part::plain(provider.name.chars().next().unwrap_or('A').to_string()),
    }
}

/// How many Claude Code requests wait on you, as a yellow count on a mark's corner; else a green
/// dot there while a reset is saved.
fn waiting(icon: Part, state: &State) -> Part {
    let count = state.requests.len();
    let saved = state.providers.iter().any(|provider| {
        provider.freshness.is_fresh()
            && provider
                .credits
                .as_ref()
                .is_some_and(|credits| credits.count > 0)
    });
    let badge = if count > 0 {
        Some((count.to_string().into(), YELLOW))
    } else {
        saved.then(|| (SharedString::default(), GREEN))
    };
    Part::Badged {
        part: Box::new(icon),
        badge,
    }
}

fn provider_badge(provider: &Provider, now: i64, state: Option<&State>, w: &WidgetCx<'_>) -> Part {
    let fresh = provider
        .headline()
        .map_or(provider.freshness, |limit| provider.freshness_of(limit));
    let tint = if !fresh.is_fresh() {
        OVERLAY2
    } else {
        format::color(provider.severity())
    };
    let icon = account_icon(provider, tint, w);
    let mut parts = vec![match state {
        Some(state) => waiting(icon, state),
        None => icon,
    }];
    parts.extend(provider.headline().map(|limit| {
        Part::plain(format::badge(
            limit,
            provider.freshness_of(limit),
            now,
            limit.severity == Severity::Exhausted,
        ))
    }));
    Part::Cluster { color: tint, parts }
}

/// The chat's own widget, a droplet only while a reply went on, or came, with the chat closed:
/// working on it, then done until the chat is opened again.
pub(super) fn chat(state: &State, w: &WidgetCx<'_>) -> Option<BarWidget> {
    let (color, words): (u32, SharedString) = match state.away {
        Away::Seen => return None,
        Away::Working => (
            ACCENT,
            state.chat.activity.as_deref().map_or_else(
                || "Thinking…".into(),
                |activity| format!("{}…", units::capitalise(activity)).into(),
            ),
        ),
        Away::Asking => (YELLOW, "Has a question".into()),
        Away::Done => (GREEN, "Done".into()),
        Away::Failed => (CRITICAL, "Cannot answer".into()),
    };
    let asked = state
        .chat
        .lines
        .iter()
        .rev()
        .find(|line| line.mine)
        .map(|line| units::truncate(line.text.trim(), TIP_ASKED));
    let tip = match (state.away, asked) {
        (Away::Working, Some(asked)) => format!("Answering · {asked}"),
        (_, Some(asked)) => format!("{words} · {asked}"),
        (_, None) => words.to_string(),
    };
    let glyph = match w.glyph("ai-chat") {
        Some(path) => Part::glyph(path, color),
        None => Part::plain("AI"),
    };
    Some(
        w.compact()
            .color(color)
            .tip(tip)
            .part(glyph)
            .part(Part::text(words, Emphasis::Label))
            .part(Part::Busy(state.away == Away::Working))
            .on_click(w.on_island::<Ai>(|_, _, ui| {
                ui.open_named(CHAT_PANEL, Some(CHAT_VIEW), false);
            }))
            .on_right(w.call(Ai::chat_seen))
            .droplet(),
    )
}

/// One mark for usage and Claude Code alike: a session at work runs the moving border, and
/// requests waiting on you show as a count on the mark.
pub(super) fn widget(ai: &Ai, state: &State, w: &WidgetCx<'_>) -> BarWidget {
    let settings = ai.settings.get();
    let now = time::now_ms();
    if let Some(after) = format::usage_next_change(&settings.sources, state, now) {
        w.redraw_in(after);
    }
    let working = state
        .sessions
        .iter()
        .any(|session| session.activity == Activity::Working);
    let mut base = w.compact().tip(tooltip(ai, state));
    let mut providers = state
        .providers
        .iter()
        .filter(|provider| !provider.is_empty())
        .peekable();
    // Jelly leads the widget when it is on, and carries the count of requests waiting.
    let jelly = w
        .local::<View>()
        .and_then(View::pose)
        .map(|pose| waiting(Part::Drawing(mascot::drawing(&pose, JELLY)), state));
    let counted = jelly.is_none();
    base = base.parts(jelly);
    if settings.widget.display == Display::Providers && providers.peek().is_some() {
        base = base.parts(providers.enumerate().map(|(index, provider)| {
            provider_badge(provider, now, (counted && index == 0).then_some(state), w)
        }));
    } else {
        let worst = state.worst();
        let tint = worst.map_or_else(
            || {
                if !state.issues.is_empty() {
                    CRITICAL
                } else if state.refreshing {
                    ACCENT
                } else {
                    SUBTEXT1
                }
            },
            |(provider, limit)| {
                if provider.freshness_of(limit).is_fresh() {
                    format::color(limit.severity)
                } else {
                    OVERLAY2
                }
            },
        );
        // Jelly stands in for the account's icon.
        if counted {
            let selected_icon = match worst {
                Some((provider, _)) => account_icon(provider, tint, w),
                None => match w.glyph("ai") {
                    Some(path) => Part::glyph(path, tint),
                    None => Part::plain("AI"),
                },
            };
            base = base.part(waiting(selected_icon, state));
        }
        base = base.color(tint);
        if settings.widget.show_badge {
            if let Some((provider, limit)) = worst {
                base = base.part(Part::plain(format::badge(
                    limit,
                    provider.freshness_of(limit),
                    now,
                    true,
                )));
            } else if counted && !state.issues.is_empty() {
                // Jelly wears the warning itself.
                base = base.part(Part::plain("!"));
            }
        }
    }
    // Jelly shows work and a refresh itself, so the energy border is only for the widget without it.
    if counted {
        base = base.part(Part::Busy(state.refreshing || working));
    }
    base.on_click(w.toggle(Ai::panel_handle()))
        .on_right(w.call(Ai::refresh))
}
