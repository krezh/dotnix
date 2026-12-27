//! The build screen as it is shown: every word on it, for any front end to lay out.

use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use crate::build::evaluation::InputState;
use crate::build::flow::{AfterBuild, Build, Stage};
use crate::build::rows::{GroupSpec, INPUT_GROUPS, RowContent, WORK_GROUPS, activity_name};
use crate::build::work::{download_bytes, remaining_estimate};
use crate::build::{BuildPhase, Target};
use crate::report::Report;
use crate::report::services::service_impact;
use crate::units::{Hue, Units};

/// Lines of a build log shown at once; longer logs show their end, which is where builds fail.
pub const LOG_LINES: usize = 5_000;
/// Warnings shown before Show all.
const WARNING_PREVIEW: usize = 3;
pub const STEP_NAMES: [&str; 3] = ["Evaluate", "Build", "Compare"];
/// Comparing's parts in the order they run; Home Manager has no services to inspect.
const COMPARE_PARTS: [&str; 3] = ["Closures", "Configuration files", "Services"];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StepState {
    Done,
    Now,
    Failed,
    Waiting,
    /// Never ran, since a step before it failed.
    Skipped,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum StepProgress {
    Empty,
    /// Shares of the whole finished and under way.
    Share {
        done: f32,
        running: f32,
    },
    /// Under way with no way to say how far.
    Unknown,
    /// A notch for each part, `done` of them passed.
    Notches {
        done: usize,
        total: usize,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StepAction {
    /// A finished step's list in place of the current one, or the current one again.
    View(Option<BuildPhase>),
    ShowLog,
    HideLog,
}

/// One step of a build or its switch, as its card shows it.
#[derive(Clone, Debug, PartialEq)]
pub struct Step {
    pub name: &'static str,
    pub state: StepState,
    /// How long it took or has taken; `—` before it starts.
    pub time: String,
    /// `~1m left`, while that can be said.
    pub left: String,
    pub detail: String,
    pub progress: StepProgress,
    /// New warnings it raised.
    pub warnings: usize,
    /// When it ran, and what it did.
    pub tip: Option<String>,
    pub action: Option<StepAction>,
    /// Its list or log is the one shown.
    pub selected: bool,
}

impl Step {
    fn waiting(name: &'static str, state: StepState, detail: &str) -> Self {
        Self {
            name,
            state,
            time: "—".to_owned(),
            left: String::new(),
            detail: if state == StepState::Skipped {
                "Skipped".to_owned()
            } else {
                detail.to_owned()
            },
            progress: StepProgress::Empty,
            warnings: 0,
            tip: None,
            action: None,
            selected: false,
        }
    }

    /// How much of it to fill where there is room only for a bar.
    pub fn fill(&self) -> f32 {
        match (self.state, self.progress) {
            (StepState::Done, _) => 1.0,
            (StepState::Waiting | StepState::Skipped, _) => 0.0,
            (_, StepProgress::Share { done, .. }) => done,
            (_, StepProgress::Notches { done, total }) => done as f32 / total.max(1) as f32,
            (_, StepProgress::Empty | StepProgress::Unknown) => 0.0,
        }
    }
}

/// How long the whole has run, after a few words saying how it stands.
pub struct Status {
    pub label: &'static str,
    pub figure: String,
    pub busy: bool,
}

/// What the last step is called for a target.
pub const fn switch_name(target: Target) -> &'static str {
    match target {
        Target::NixOs => "Switch",
        Target::HomeManager => "Activate",
    }
}

/// `at` in unix seconds, reckoned back from `now`.
fn unix_at(at: Instant, now: Instant) -> i64 {
    SystemTime::now()
        .checked_sub(now.saturating_duration_since(at))
        .and_then(|wall| wall.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |since| since.as_secs() as i64)
}

/// `Build · 14:02:41 → 14:05:52` over `3m · 340 built`, or since when it runs.
pub fn step_tip(
    name: &str,
    from: Instant,
    to: Option<Instant>,
    now: Instant,
    summary: &str,
    units: &dyn Units,
) -> String {
    let start = units.clock(unix_at(from, now));
    let (span, took) = match to {
        Some(to) => (
            format!("{start} → {}", units.clock(unix_at(to, now))),
            to.saturating_duration_since(from),
        ),
        None => (
            format!("since {start}"),
            now.saturating_duration_since(from),
        ),
    };
    let mut lines = format!("{name} · {span}\n{}", units.elapsed(took));
    if !summary.is_empty() {
        lines.push_str(" · ");
        lines.push_str(summary);
    }
    lines
}

pub fn left_text(left: Duration, units: &dyn Units) -> String {
    format!("~{} left", units.elapsed(left))
}

fn count(count: usize, one: &str, many: &str) -> String {
    format!("{count} {}", if count == 1 { one } else { many })
}

fn failure_line(build: &Build) -> String {
    match &build.stage {
        Stage::Failed { error, .. } => error_summary(error)
            .lines()
            .next()
            .unwrap_or_default()
            .to_owned(),
        _ => String::new(),
    }
}

/// What comparing found, such as `62 changes · 3 services`.
pub fn compare_summary(report: &Report) -> String {
    let mut summary = count(report.changes.len(), "change", "changes");
    if report.target == Target::NixOs
        && let Ok(lines) = &report.operational_impact
    {
        let services: usize = service_impact(lines)
            .iter()
            .map(|group| group.units.len())
            .sum();
        if services > 0 {
            summary.push_str(" · ");
            summary.push_str(&count(services, "service", "services"));
        }
    }
    summary
}

pub struct Group {
    pub name: &'static str,
    pub hue: Hue,
    /// `Fetched · 1`.
    pub heading: String,
    pub rows: Vec<RowContent>,
}

pub struct ListView {
    /// `Flake inputs · 40`.
    pub title: String,
    /// `All` and how many rows, then each group shown and how many it has.
    pub tabs: Vec<(&'static str, usize)>,
    pub tab: usize,
    pub query: String,
    pub placeholder: &'static str,
    pub groups: Vec<Group>,
    /// In place of the rows when there are none.
    pub empty: Option<&'static str>,
    /// How many more match than are listed, said.
    pub more: Option<String>,
}

pub struct LogView {
    pub back: &'static str,
    /// `Build log · molt-0.1.0`.
    pub title: String,
    pub derivation: String,
    /// While nix fetches it, or why there is none.
    pub status: Option<(String, bool)>,
    pub note: Option<String>,
    pub text: Option<String>,
    pub copy: &'static str,
}

pub struct EvaluationCard {
    pub title: &'static str,
    pub elapsed: String,
    pub estimate: String,
    /// How far along the estimate; `None` when it cannot say.
    pub fraction: Option<f32>,
    pub note: &'static str,
    pub inputs_label: &'static str,
    pub inputs: String,
}

pub struct DownloadsCard {
    pub title: &'static str,
    pub done: String,
    pub total: String,
    pub rate: String,
    /// Bytes a second, oldest first.
    pub history: Vec<f64>,
}

pub struct ErrorCard {
    pub title: &'static str,
    pub derivation: Option<(String, String)>,
    pub message: String,
    pub copy: &'static str,
    pub view_log: Option<&'static str>,
}

pub struct WarningsCard {
    /// `Warnings · 3`.
    pub title: String,
    pub shown: Vec<String>,
    pub empty: Option<&'static str>,
    pub toggle: Option<&'static str>,
    pub more: Option<String>,
    /// The button's label and every warning, one per line; `None` while there are none.
    pub copy: Option<(&'static str, String)>,
}

pub enum Side {
    Evaluation(EvaluationCard),
    Building(DownloadsCard),
    Failed(ErrorCard),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ActionId {
    Minimize,
    Cancel,
    Retry,
}

pub struct Action {
    pub id: ActionId,
    pub label: &'static str,
    pub primary: bool,
    pub tooltip: Option<String>,
}

/// What a closed panel shows of the build: a ring, its title and a note.
pub struct Mini {
    pub step: &'static str,
    pub title: String,
    /// A few words beside the title where there is little room, such as `13 / 33`; empty when
    /// the time alone says enough.
    pub brief: String,
    pub note: String,
    pub elapsed: Duration,
    pub progress: Option<f32>,
    pub failed: bool,
    pub ready: bool,
    /// Each step's state and how much of it is filled.
    pub steps: Vec<(StepState, f32)>,
}

pub struct BuildView {
    pub title: String,
    pub failed: bool,
    pub subtitle: String,
    pub status: Status,
    pub steps: Vec<Step>,
    pub list: ListView,
    pub log: Option<LogView>,
    pub side: Side,
    pub warnings: WarningsCard,
    pub hint: Option<&'static str>,
    pub actions: Vec<Action>,
}

pub fn phase_title(phase: BuildPhase, target: Target) -> String {
    let verb = match phase {
        BuildPhase::Evaluate => "Evaluating",
        BuildPhase::Build => "Building",
        BuildPhase::Compare => "Comparing",
    };
    format!("{verb} {}", target.name())
}

pub const fn failed_title(phase: BuildPhase) -> &'static str {
    match phase {
        BuildPhase::Evaluate => "Evaluation failed",
        BuildPhase::Build => "Build failed",
        BuildPhase::Compare => "Comparison failed",
    }
}

/// The error without the `nix build failed:` line Molt puts above nix's own message.
pub fn error_summary(error: &str) -> &str {
    match error.split_once('\n') {
        Some((first, rest)) if first.ends_with(" failed:") && !rest.trim().is_empty() => {
            rest.trim()
        }
        _ => error.trim(),
    }
}

/// The last `max_lines` lines of `log`, and how many lines came before them.
pub fn log_tail(log: &str, max_lines: usize) -> (&str, usize) {
    let log = log.trim_end();
    let total = log.lines().count();
    if total <= max_lines {
        return (log, 0);
    }
    let skipped = total - max_lines;
    let start = log
        .match_indices('\n')
        .nth(skipped - 1)
        .map_or(0, |(index, _)| index + 1);
    (&log[start..], skipped)
}

/// `~/dotnix` for a folder under home.
fn home_relative(path: &std::path::Path) -> String {
    match std::env::var_os("HOME").map(std::path::PathBuf::from) {
        Some(home) if !home.as_os_str().is_empty() => match path.strip_prefix(&home) {
            Ok(rest) if rest.as_os_str().is_empty() => "~".to_owned(),
            Ok(rest) => format!("~/{}", rest.display()),
            Err(_) => path.display().to_string(),
        },
        _ => path.display().to_string(),
    }
}

const FULL: StepProgress = StepProgress::Share {
    done: 1.0,
    running: 0.0,
};

fn evaluate_step(build: &Build, state: StepState, now: Instant, units: &dyn Units) -> Step {
    let from = build.started;
    let to = build
        .evaluation_done
        .or_else(|| build.took.map(|took| build.started + took));
    let took = to.unwrap_or(now).saturating_duration_since(from);
    let rows = build.input_rows();
    let inputs = count(rows.len(), "input", "inputs");
    let estimate = build
        .evaluation_estimate
        .filter(|estimate| state == StepState::Now && took < *estimate);
    let (detail, progress) = match state {
        StepState::Now => (
            rows.iter()
                .find(|row| matches!(row.state, InputState::Fetching(_)))
                .map_or_else(
                    || inputs.clone(),
                    |row| format!("Fetching {} · {inputs}", row.name),
                ),
            estimate.map_or(StepProgress::Unknown, |estimate| StepProgress::Share {
                done: (took.as_secs_f64() / estimate.as_secs_f64()) as f32,
                running: 0.0,
            }),
        ),
        StepState::Failed => (failure_line(build), FULL),
        _ => (inputs.clone(), FULL),
    };
    let viewed = build.viewing == Some(BuildPhase::Evaluate);
    Step {
        name: STEP_NAMES[0],
        state,
        time: units.elapsed(took),
        left: estimate
            .map(|estimate| left_text(estimate - took, units))
            .unwrap_or_default(),
        detail,
        progress,
        warnings: build.step_warnings[0],
        tip: Some(step_tip(STEP_NAMES[0], from, to, now, &inputs, units)),
        action: (state == StepState::Done)
            .then_some(StepAction::View((!viewed).then_some(BuildPhase::Evaluate))),
        selected: state == StepState::Done && viewed,
    }
}

fn build_step(build: &Build, state: StepState, now: Instant, units: &dyn Units) -> Step {
    let Some(from) = build
        .evaluation_done
        .filter(|_| !matches!(state, StepState::Waiting | StepState::Skipped))
    else {
        return Step::waiting(STEP_NAMES[1], state, "Waiting");
    };
    let end = build.took.map(|took| build.started + took);
    let to = build.compare_started.or(end);
    let took = to.unwrap_or(now).saturating_duration_since(from);
    let summary = build.plan.summary();
    let finished = summary.done + summary.failed;
    let share = |part: usize| {
        if summary.total == 0 {
            0.0
        } else {
            part as f32 / summary.total as f32
        }
    };
    let (downloaded, expected) = download_bytes(&build.progress);
    let built = build.plan.built();
    let made = match (built, downloaded) {
        (0, 0) => "Nothing to build".to_owned(),
        (built, 0) => format!("{built} built"),
        (0, fetched) => format!("{} fetched", units.amount(fetched)),
        (built, fetched) => format!("{built} built · {} fetched", units.amount(fetched)),
    };
    let reached = format!("{finished} of {}", summary.total);
    let (detail, progress, left) = match state {
        StepState::Now if summary.total == 0 => (
            "Waiting for nix to plan the build".to_owned(),
            StepProgress::Unknown,
            String::new(),
        ),
        StepState::Now => (
            match build.plan.newest_building() {
                Some(path) => format!("{reached} · building {}", activity_name(path)),
                None if expected > 0 => format!(
                    "{reached} · {} of {}",
                    units.amount(downloaded),
                    units.amount(expected)
                ),
                None => reached.clone(),
            },
            StepProgress::Share {
                done: share(finished),
                running: share(summary.in_flight),
            },
            remaining_estimate(&summary)
                .map(|left| left_text(left, units))
                .unwrap_or_default(),
        ),
        StepState::Failed => (
            match &build.stage {
                Stage::Failed { derivations, .. } if !derivations.is_empty() => {
                    format!("{} failed · {reached}", activity_name(&derivations[0]))
                }
                _ => failure_line(build),
            },
            StepProgress::Share {
                done: share(finished),
                running: 0.0,
            },
            String::new(),
        ),
        _ => (made.clone(), FULL, String::new()),
    };
    let viewing_inputs = build.viewing == Some(BuildPhase::Evaluate);
    let has_log =
        matches!(&build.stage, Stage::Failed { derivations, .. } if !derivations.is_empty());
    let action = match state {
        StepState::Failed if build.log.is_some() => Some(StepAction::HideLog),
        StepState::Failed if has_log => Some(StepAction::ShowLog),
        _ if viewing_inputs => Some(StepAction::View(None)),
        _ => None,
    };
    Step {
        name: STEP_NAMES[1],
        state,
        time: units.elapsed(took),
        left,
        detail,
        progress,
        warnings: build.step_warnings[1],
        tip: Some(step_tip(
            STEP_NAMES[1],
            from,
            to,
            now,
            if state == StepState::Done {
                &made
            } else {
                &reached
            },
            units,
        )),
        action,
        selected: state == StepState::Failed && build.log.is_some(),
    }
}

fn compare_step(build: &Build, state: StepState, now: Instant, units: &dyn Units) -> Step {
    let Some(from) = build
        .compare_started
        .filter(|_| !matches!(state, StepState::Waiting | StepState::Skipped))
    else {
        return Step::waiting(STEP_NAMES[2], state, "Waiting");
    };
    let to = build.took.map(|took| build.started + took);
    let took = to.unwrap_or(now).saturating_duration_since(from);
    let total = match build.target {
        Target::NixOs => COMPARE_PARTS.len(),
        Target::HomeManager => COMPARE_PARTS.len() - 1,
    };
    let part = build.compare_part.clamp(1, total);
    let (detail, progress) = match (&build.stage, state) {
        (Stage::Ready(report), _) => (compare_summary(report), FULL),
        (_, StepState::Failed) => (
            failure_line(build),
            StepProgress::Notches {
                done: part - 1,
                total,
            },
        ),
        _ => (
            format!("{} · {part} of {total}", COMPARE_PARTS[part - 1]),
            StepProgress::Notches {
                done: part - 1,
                total,
            },
        ),
    };
    Step {
        name: STEP_NAMES[2],
        state,
        time: units.elapsed(took),
        left: String::new(),
        tip: Some(step_tip(STEP_NAMES[2], from, to, now, &detail, units)),
        detail,
        progress,
        warnings: build.step_warnings[2],
        action: (build.viewing == Some(BuildPhase::Evaluate)).then_some(StepAction::View(None)),
        selected: false,
    }
}

fn steps(build: &Build, now: Instant, units: &dyn Units) -> Vec<Step> {
    let at = build.phase.index();
    let failed = matches!(build.stage, Stage::Failed { .. });
    let ready = matches!(build.stage, Stage::Ready(_));
    let state = |index: usize| {
        if ready || index < at {
            StepState::Done
        } else if index == at && failed {
            StepState::Failed
        } else if index == at {
            StepState::Now
        } else if failed {
            StepState::Skipped
        } else {
            StepState::Waiting
        }
    };
    let after = match build.after {
        AfterBuild::Review => "After review",
        AfterBuild::Switch => "Right after the build",
    };
    vec![
        evaluate_step(build, state(0), now, units),
        build_step(build, state(1), now, units),
        compare_step(build, state(2), now, units),
        Step::waiting(
            switch_name(build.target),
            if failed {
                StepState::Skipped
            } else {
                StepState::Waiting
            },
            after,
        ),
    ]
}

/// A resumed switch has a completed report but no individual phase timings.
pub fn restored_steps() -> Vec<Step> {
    STEP_NAMES
        .into_iter()
        .map(|name| Step::waiting(name, StepState::Done, "Done"))
        .collect()
}

/// The build's three steps once it is done, as the review that follows shows them.
pub fn finished_steps(build: &Build, units: &dyn Units) -> Vec<Step> {
    let mut steps = steps(build, Instant::now(), units);
    steps.truncate(STEP_NAMES.len());
    for step in &mut steps {
        step.action = None;
        step.selected = false;
    }
    steps
}

fn status(build: &Build, now: Instant, units: &dyn Units) -> Status {
    let took = build
        .took
        .unwrap_or_else(|| now.saturating_duration_since(build.started));
    let (label, busy) = match build.stage {
        Stage::Running => ("", true),
        Stage::Failed { .. } => ("After", false),
        Stage::Ready(_) => ("Built in", false),
    };
    Status {
        label,
        figure: units.elapsed(took),
        busy,
    }
}

fn list(build: &Build, limit: usize, now: Instant, units: &dyn Units) -> ListView {
    let inputs = build.lists_inputs();
    let (title, specs, empty): (&str, &[GroupSpec], &str) = if inputs {
        ("Flake inputs", INPUT_GROUPS, "No flake inputs to fetch")
    } else {
        ("Activity", WORK_GROUPS, "Waiting for nix to plan the build")
    };
    let rows = build.rows(now, units);
    let mut counts = vec![0_usize; specs.len()];
    for (_, row) in &rows {
        if let Some(count) = counts.get_mut(row.group) {
            *count += 1;
        }
    }
    let shown_groups: Vec<usize> = (0..specs.len())
        .filter(|group| !specs[*group].optional || counts[*group] > 0)
        .collect();
    let mut tabs = vec![("All", rows.len())];
    tabs.extend(
        shown_groups
            .iter()
            .map(|group| (specs[*group].name, counts[*group])),
    );
    let tab = build.tab.min(tabs.len() - 1);
    let only = (tab > 0).then(|| shown_groups[tab - 1]);
    let query = build.query.trim().to_lowercase();
    let matching: Vec<&RowContent> = rows
        .iter()
        .map(|(_, row)| row)
        .filter(|row| only.is_none_or(|group| row.group == group))
        .filter(|row| query.is_empty() || row.search_text().contains(&query))
        .collect();
    let more = matching.len().saturating_sub(limit);
    let mut groups: Vec<Group> = Vec::new();
    for row in matching.iter().take(limit) {
        let Some(spec) = specs.get(row.group) else {
            continue;
        };
        if groups.last().is_none_or(|group| group.name != spec.name) {
            let count = matching
                .iter()
                .filter(|other| other.group == row.group)
                .count();
            groups.push(Group {
                name: spec.name,
                hue: spec.hue,
                heading: format!("{} · {count}", spec.name),
                rows: Vec::new(),
            });
        }
        if let Some(group) = groups.last_mut() {
            group.rows.push((*row).clone());
        }
    }
    ListView {
        title: title.to_owned(),
        tabs,
        tab,
        query: build.query.clone(),
        placeholder: "Filter",
        empty: groups.is_empty().then_some(if rows.is_empty() {
            empty
        } else {
            "Nothing matches the filter"
        }),
        groups,
        more: (more > 0).then(|| format!("{more} more not listed · filter to find them")),
    }
}

fn log(build: &Build, lines: usize) -> Option<LogView> {
    let log = build.log.as_ref()?;
    let name = activity_name(&log.derivation);
    let (status, note, text) = match &log.text {
        None => (
            Some(("Fetching the build log from nix…".to_owned(), false)),
            None,
            None,
        ),
        Some(Ok(text)) if text.trim().is_empty() => (
            Some(("Nix kept no build log for this derivation".to_owned(), true)),
            None,
            None,
        ),
        Some(Ok(text)) => {
            let (shown, skipped) = log_tail(text, lines);
            let note = (skipped > 0).then(|| {
                format!("Showing the last {lines} lines; {skipped} earlier lines are in Copy log")
            });
            (None, note, Some(shown.to_owned()))
        }
        Some(Err(error)) => (Some((error_summary(error).to_owned(), true)), None, None),
    };
    Some(LogView {
        back: "Activity",
        title: format!("Build log · {name}"),
        derivation: log.derivation.clone(),
        status,
        note,
        text,
        copy: "Copy log",
    })
}

fn evaluation(build: &Build, now: Instant, units: &dyn Units) -> EvaluationCard {
    let elapsed = now - build.started;
    let (estimate, fraction, note) = match build.evaluation_estimate {
        Some(estimate) if elapsed < estimate => (
            format!("of about {}", units.elapsed(estimate)),
            Some((elapsed.as_secs_f64() / estimate.as_secs_f64()) as f32),
            "Estimate from the last evaluation",
        ),
        Some(estimate) => (
            format!("of about {}", units.elapsed(estimate)),
            None,
            "Taking longer than the last evaluation",
        ),
        None => (
            String::new(),
            None,
            "No earlier evaluation to estimate from",
        ),
    };
    let rows = build.input_rows();
    let cached = rows
        .iter()
        .filter(|row| row.state == InputState::Cached)
        .count();
    EvaluationCard {
        title: "Evaluation",
        elapsed: units.elapsed(elapsed),
        estimate,
        fraction,
        note,
        inputs_label: "Inputs",
        inputs: format!("{} fetched · {cached} cached", rows.len() - cached),
    }
}

fn downloads(build: &Build, units: &dyn Units) -> DownloadsCard {
    let (done, expected) = download_bytes(&build.progress);
    DownloadsCard {
        title: "Downloads",
        done: units.amount(done),
        total: if expected > 0 {
            format!("of {}", units.amount(expected))
        } else {
            "nothing to download".to_owned()
        },
        rate: if expected > done {
            units.rate(build.throughput.rate())
        } else {
            String::new()
        },
        history: build.throughput.history.iter().copied().collect(),
    }
}

/// The warnings card, listing every warning when `open` and the first few otherwise.
pub fn warnings_card(warnings: &[String], open: bool) -> WarningsCard {
    let count = warnings.len();
    let hidden = count.saturating_sub(WARNING_PREVIEW);
    WarningsCard {
        title: format!("Warnings · {count}"),
        shown: warnings
            .iter()
            .take(if open { count } else { WARNING_PREVIEW })
            .cloned()
            .collect(),
        empty: (count == 0).then_some("Warnings appear here as nix reports them"),
        toggle: (count > WARNING_PREVIEW).then_some(if open { "Show less" } else { "Show all" }),
        more: (hidden > 0 && !open).then(|| format!("+ {hidden} more")),
        copy: (count > 0).then(|| ("Copy", warnings.join("\n"))),
    }
}

/// The build screen, listing at most `limit` rows and the last `log_lines` of a build log.
pub fn view(
    build: &Build,
    limit: usize,
    log_lines: usize,
    now: Instant,
    units: &dyn Units,
) -> BuildView {
    let (title, failed) = match &build.stage {
        Stage::Failed { .. } => (failed_title(build.phase).to_owned(), true),
        _ => (phase_title(build.phase, build.target), false),
    };
    let side = match &build.stage {
        Stage::Failed {
            error, derivations, ..
        } => {
            let derivation = derivations
                .first()
                .map(|path| (activity_name(path), path.clone()));
            Side::Failed(ErrorCard {
                title: "Error",
                view_log: derivation.is_some().then_some("View log"),
                derivation,
                message: error_summary(error).to_owned(),
                copy: "Copy error",
            })
        }
        _ if build.evaluation_done.is_none() => Side::Evaluation(evaluation(build, now, units)),
        _ => Side::Building(downloads(build, units)),
    };
    let (hint, actions) = if failed {
        (
            None,
            vec![Action {
                id: ActionId::Retry,
                label: "Retry",
                primary: true,
                tooltip: Some(format!("Build {} again", build.target.name())),
            }],
        )
    } else {
        (
            Some(match build.after {
                AfterBuild::Review => "Shows the report when the build finishes",
                AfterBuild::Switch => "Switches as soon as the build finishes",
            }),
            vec![
                Action {
                    id: ActionId::Minimize,
                    label: "Minimize",
                    primary: false,
                    tooltip: None,
                },
                Action {
                    id: ActionId::Cancel,
                    label: "Cancel",
                    primary: false,
                    tooltip: None,
                },
            ],
        )
    };
    BuildView {
        title,
        failed,
        subtitle: format!("#{} · {}", build.flake, home_relative(&build.flake_dir)),
        status: status(build, now, units),
        steps: steps(build, now, units),
        list: list(build, limit, now, units),
        log: log(build, log_lines),
        side,
        warnings: warnings_card(&build.warnings, build.warnings_open),
        hint,
        actions,
    }
}

/// `12 package changes · +212 MiB`: what a finished build changes, for the closed panel.
fn report_note(report: &crate::report::Report, units: &dyn Units) -> String {
    let changes = match report.changes.len() {
        0 => "No package changes".to_owned(),
        1 => "1 package change".to_owned(),
        count => format!("{count} package changes"),
    };
    match report.sizes {
        Some((old, new)) => {
            let delta = new - old;
            let sign = if delta >= 0 { "+" } else { "-" };
            format!("{changes} · {sign}{}", units.size(delta.unsigned_abs()))
        }
        None => changes,
    }
}

/// `12 changes · +212 MiB`: the same, for where there is little room.
fn report_brief(report: &crate::report::Report, units: &dyn Units) -> String {
    let changes = match report.changes.len() {
        1 => "1 change".to_owned(),
        count => format!("{count} changes"),
    };
    match report.sizes {
        Some((old, new)) => {
            let delta = new - old;
            let sign = if delta >= 0 { "+" } else { "-" };
            format!("{changes} · {sign}{}", units.size(delta.unsigned_abs()))
        }
        None => changes,
    }
}

/// What the closed panel shows of the build.
pub fn mini(build: &Build, now: Instant, units: &dyn Units) -> Mini {
    let elapsed = build.took.unwrap_or_else(|| now - build.started);
    let steps: Vec<(StepState, f32)> = steps(build, now, units)
        .iter()
        .map(|step| (step.state, step.fill()))
        .collect();
    match &build.stage {
        Stage::Ready(report) => Mini {
            step: "Ready",
            title: crate::report::ready_title(build.target).to_owned(),
            brief: report_brief(report, units),
            note: report_note(report, units),
            elapsed,
            progress: Some(1.0),
            failed: false,
            ready: true,
            steps,
        },
        Stage::Failed {
            error, derivations, ..
        } => Mini {
            step: STEP_NAMES[build.phase.index()],
            title: failed_title(build.phase).to_owned(),
            brief: derivations
                .first()
                .map(|path| activity_name(path))
                .unwrap_or_default(),
            note: error_summary(error)
                .lines()
                .next()
                .unwrap_or_default()
                .to_owned(),
            elapsed,
            progress: None,
            failed: true,
            ready: false,
            steps,
        },
        Stage::Running => {
            let (note, progress) = match build.phase {
                BuildPhase::Evaluate => match build.evaluation_estimate {
                    Some(estimate) => (
                        format!("usually {}", units.elapsed(estimate)),
                        Some((elapsed.as_secs_f64() / estimate.as_secs_f64()).min(0.95) as f32),
                    ),
                    None => ("Fetching inputs and evaluating".to_owned(), None),
                },
                BuildPhase::Build => {
                    let summary = build.plan.summary();
                    let finished = summary.done + summary.failed;
                    let mut note = format!("{finished} / {} built", summary.total);
                    let (downloaded, _) = download_bytes(&build.progress);
                    if downloaded > 0 {
                        note.push_str(" · ↓ ");
                        note.push_str(&units.amount(downloaded));
                    }
                    let share =
                        (summary.total > 0).then_some(finished as f32 / summary.total as f32);
                    (note, share)
                }
                BuildPhase::Compare => (
                    build
                        .compare_status
                        .unwrap_or("Comparing closures")
                        .to_owned(),
                    None,
                ),
            };
            let brief = match build.phase {
                BuildPhase::Build => {
                    let summary = build.plan.summary();
                    format!("{} of {}", summary.done + summary.failed, summary.total)
                }
                BuildPhase::Evaluate | BuildPhase::Compare => String::new(),
            };
            Mini {
                step: STEP_NAMES[build.phase.index()],
                title: phase_title(build.phase, build.target),
                brief,
                note,
                elapsed,
                progress,
                failed: false,
                ready: false,
                steps,
            }
        }
    }
}

#[cfg(test)]
#[path = "present_test.rs"]
mod tests;
