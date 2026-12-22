//! How `island ctl idle` lays itself out in a terminal: the steps with a bar as long as each wait,
//! then what keeps the screen awake.

use super::state::{Awake, By, State};
use crate::{
    cli::{Line, Tone},
    units,
};

const BAR: usize = 15;

/// The app's own name, without the reverse domain some give, as `com.feralinteractive.GameMode`.
pub fn short(who: &str) -> &str {
    if who.contains(' ') || who.matches('.').count() < 2 {
        return who;
    }
    who.rsplit('.')
        .next()
        .filter(|name| !name.is_empty())
        .unwrap_or(who)
}

fn plural(count: usize, one: &str, many: &str) -> String {
    if count == 1 {
        format!("1 {one}")
    } else {
        format!("{count} {many}")
    }
}

fn holders(awake: &[Awake]) -> String {
    let count = awake.len();
    let keep = if count == 1 { "keeps" } else { "keep" };
    let who = if awake.iter().all(|awake| awake.by == By::App) {
        plural(count, "app", "apps")
    } else if awake.iter().all(|awake| awake.by == By::System) {
        plural(count, "system lock", "system locks")
    } else {
        plural(count, "thing", "things")
    };
    format!(" — {who} {keep} the screen awake")
}

fn header(state: &State) -> Line {
    let line = Line::new()
        .plain("  ")
        .push(Tone::Strong, "Idle")
        .plain("  ");
    if !state.minding {
        return line.push(Tone::Faint, "not minded");
    }
    if state.awake.is_empty() {
        line.push(Tone::Good, "watching")
            .push(Tone::Faint, " — nothing keeps the screen awake")
    } else {
        line.push(Tone::Warning, "paused")
            .push(Tone::Faint, holders(&state.awake))
    }
}

fn steps(state: &State) -> Vec<Line> {
    let longest = state
        .steps
        .iter()
        .map(|(_, after)| *after)
        .max()
        .unwrap_or_default();
    let times: Vec<String> = state
        .steps
        .iter()
        .map(|(_, after)| units::running(after.as_secs()))
        .collect();
    let time_width = times
        .iter()
        .map(|time| time.chars().count())
        .max()
        .unwrap_or(0);
    let label_width = state
        .steps
        .iter()
        .map(|(step, _)| step.label().chars().count())
        .max()
        .unwrap_or(0);
    let mut lines = vec![
        Line::new()
            .plain("  ")
            .push(Tone::Heading, "When nothing is touched"),
    ];
    for ((step, after), time) in state.steps.iter().zip(&times) {
        let filled = if longest.is_zero() {
            0
        } else {
            (after.as_secs_f64() / longest.as_secs_f64() * BAR as f64).round() as usize
        };
        let line = Line::new()
            .plain("    ")
            .plain(" ".repeat(time_width - time.chars().count()))
            .push(Tone::Command, time.clone())
            .plain("  ")
            .plain(step.label())
            .plain(" ".repeat(label_width - step.label().chars().count() + 3))
            .push(Tone::Command, "━".repeat(filled))
            .push(Tone::Track, "━".repeat(BAR - filled));
        let grace = (*step == super::step::Step::Lock && !state.grace.is_zero())
            .then(|| format!("{}s grace", state.grace.as_secs_f32()));
        lines.push(match grace {
            Some(grace) => line.plain("  ").push(Tone::Faint, grace),
            None => line,
        });
    }
    lines
}

fn awake(state: &State) -> Vec<Line> {
    let who_width = state
        .awake
        .iter()
        .map(|awake| short(&awake.who).chars().count())
        .max()
        .unwrap_or(0);
    let why_width = state
        .awake
        .iter()
        .map(|awake| awake.why.chars().count())
        .max()
        .unwrap_or(0);
    let mut lines = vec![Line::new().plain("  ").push(Tone::Heading, "Kept awake by")];
    for awake in &state.awake {
        let who = short(&awake.who);
        let by = match awake.by {
            By::App => "app",
            By::System => "system",
            By::Island => "island",
        };
        lines.push(
            Line::new()
                .plain("    ")
                .push(Tone::Good, "●")
                .plain(" ")
                .plain(who)
                .plain(" ".repeat(who_width - who.chars().count() + 3))
                .push(Tone::Muted, awake.why.clone())
                .plain(" ".repeat(why_width - awake.why.chars().count() + 3))
                .push(Tone::Faint, by),
        );
    }
    lines
}

pub fn lines(state: &State) -> Vec<Line> {
    let mut lines = vec![header(state)];
    if let Some(unheard) = &state.unheard {
        lines.push(Line::new().plain("  ").push(Tone::Warning, unheard.clone()));
    }
    if !state.minding {
        return lines;
    }
    if !state.steps.is_empty() {
        lines.push(Line::new());
        lines.extend(steps(state));
    }
    if !state.awake.is_empty() {
        lines.push(Line::new());
        lines.extend(awake(state));
    }
    lines
}

#[cfg(test)]
#[path = "view_test.rs"]
mod tests;
