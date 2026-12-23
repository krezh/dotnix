use std::time::Duration;

use serde_json::Value;

use super::session::{Answer, Ask, LineKind, LiveLine, Request};
use crate::features::ai::{
    Ai, mascot,
    providers::harness,
    state::{Hold, Source},
    usage::format,
    view::View,
};
use crate::{
    components::{
        card::{Look, Motion},
        code::Scroll,
        item,
    },
    features::PanelCx,
    panel::{
        Block, ButtonRow, Code, CodeLine, CodeMotion, Countdown, FrameView, IconButton, Item, Lead,
        Mark, Text, Tone, Trail,
    },
    theme::{ACCENT, CRITICAL, GREEN, OVERLAY2, PEACH, SUBTEXT1},
    time,
};

/// As wide as a notification, so the two read as one kind of thing.
const MIN_W: f32 = 380.0;
const LEAD: f32 = 36.0;
/// Jelly in Claude's mark's place: large enough for its face, as in the panel's header.
const JELLY_LEAD: f32 = 52.0;
/// The check box or radio dot before each option.
const CHOICE: f32 = 20.0;
const SUBJECT_H: f32 = 240.0;

/// The lead's side, which the text and buttons under the title line up past.
fn lead(view: &View) -> f32 {
    if view.pose().is_some() {
        JELLY_LEAD
    } else {
        LEAD
    }
}

fn title(request: &Request, picks_step: usize) -> String {
    match &request.ask {
        Ask::Permission { tool, .. } => match tool.as_str() {
            "Bash" => "Run a command".to_owned(),
            "Edit" | "MultiEdit" | "Write" | "NotebookEdit" => "Change a file".to_owned(),
            "Read" => "Read a file".to_owned(),
            "WebFetch" => "Fetch a page".to_owned(),
            other => format!("Use {other}"),
        },
        Ask::Questions { questions, .. } => questions
            .get(picks_step)
            .map(|question| question.text.clone())
            .unwrap_or_default(),
    }
}

/// Where a permission update is written, as the card says it.
fn reach(update: &Value) -> &'static str {
    match update.get("destination").and_then(Value::as_str) {
        Some("session") => "for this session",
        Some("localSettings") => "in this project, for you",
        Some("projectSettings") => "in this project, for everyone",
        Some("userSettings") => "in every project",
        _ => "from now on",
    }
}

/// What "Always allow" grants, in words, when it is something the card can say plainly: allow
/// rules, working folders, or accepting edits. Anything else, such as a wider permission mode or
/// rules replaced or removed, is left to the terminal and the card offers no "Always allow".
pub(in crate::features::ai) fn always(update: &Value) -> Option<String> {
    let list = |key: &str, each: &dyn Fn(&Value) -> Option<String>| -> Option<String> {
        let items: Vec<String> = update
            .get(key)?
            .as_array()?
            .iter()
            .map(each)
            .collect::<Option<_>>()?;
        (!items.is_empty()).then(|| items.join(", "))
    };
    let what = match update.get("type").and_then(Value::as_str)? {
        "addRules" if update.get("behavior").and_then(Value::as_str) == Some("allow") => {
            list("rules", &|rule| {
                let tool = rule.get("toolName")?.as_str()?;
                Some(match rule.get("ruleContent").and_then(Value::as_str) {
                    Some(content) => format!("{tool}({content})"),
                    None => format!("every {tool} call"),
                })
            })?
        }
        "addDirectories" => format!(
            "work in {}",
            list("directories", &|directory| directory
                .as_str()
                .map(str::to_owned))?
        ),
        "setMode" if update.get("mode").and_then(Value::as_str) == Some("acceptEdits") => {
            "every file edit".to_owned()
        }
        _ => return None,
    };
    Some(format!("Always allow {what} {}", reach(update)))
}

fn buttons(buttons: Vec<IconButton>, lead: f32) -> Block {
    Block::Buttons(ButtonRow {
        lead: None,
        fill: false,
        labels: false,
        buttons,
        compact: true,
        indent: lead + item::LEAD_GAP,
        menu: None,
        end: false,
    })
}

fn subject_line(line: &LiveLine) -> CodeLine {
    CodeLine {
        number: line.number,
        text: line.text.clone().into(),
        color: match line.kind {
            LineKind::Same => None,
            LineKind::Added => Some((GREEN, true)),
            LineKind::Removed => Some((CRITICAL, true)),
        },
    }
}

fn permission_blocks(request: &Request, at: &str, view: &View, p: &PanelCx<'_>) -> Vec<Block> {
    let Ask::Permission {
        subject,
        reason,
        suggestion,
        ..
    } = &request.ask
    else {
        return Vec::new();
    };
    let id = request.id;
    let answer = |answer: Answer| {
        p.on_local::<Ai>(move |ai, view| {
            if view.steady() {
                ai.answer(id, answer.clone());
            }
        })
    };
    let always = suggestion.as_ref().and_then(always);
    let mut row = vec![IconButton::text("Deny", false, answer(Answer::Deny))];
    if always.is_some() {
        row.push(IconButton::text(
            "Always allow",
            false,
            answer(Answer::Always),
        ));
    }
    row.push(IconButton::text("Allow", true, answer(Answer::Allow)));
    let mut under = Vec::new();
    if !subject.is_empty() {
        under.push(Block::Code(Code {
            heading: None,
            lines: subject.iter().map(subject_line).collect(),
            wrap: true,
            copy: None,
            motion: CodeMotion::Still,
            scroll: Some(Scroll {
                key: format!("{at}-subject").into(),
                height: SUBJECT_H,
                follows: false,
            }),
        }));
    }
    under.push(Block::Text(Text {
        min_width: Some(MIN_W - lead(view) - item::LEAD_GAP),
        ..Text::new(Tone::Caption(OVERLAY2), reason.clone())
    }));
    if let Some(always) = always {
        under.push(Block::Text(Text {
            min_width: Some(MIN_W - lead(view) - item::LEAD_GAP),
            ..Text::new(Tone::Caption(OVERLAY2), always)
        }));
    }
    vec![
        Block::Item(item_for(request, at, 0, view), under),
        buttons(row, lead(view)),
    ]
}

fn question_blocks(request: &Request, at: &str, view: &View, p: &PanelCx<'_>) -> Vec<Block> {
    let Ask::Questions { questions, .. } = &request.ask else {
        return Vec::new();
    };
    let id = request.id;
    let picks = view.picks(id);
    let step = picks.step.min(questions.len().saturating_sub(1));
    let question = &questions[step];
    let chosen = picks.chosen.get(step).cloned().unwrap_or_default();
    let last = step + 1 == questions.len();
    let multi = question.multi;
    let mut under = vec![Block::Text(Text {
        min_width: Some(MIN_W - lead(view) - item::LEAD_GAP),
        ..Text::new(
            Tone::Caption(SUBTEXT1),
            format!(
                "{} · {} of {}{}",
                question.header,
                step + 1,
                questions.len(),
                if multi { " · pick one or more" } else { "" }
            ),
        )
    })];
    for (index, (label, description)) in question.options.iter().enumerate() {
        let picked = chosen.contains(&index);
        under.push(Block::Frame(
            FrameView {
                // Named for its question too, so the next question's options rise in.
                id: format!("{at}-q{step}-option-{index}").into(),
                look: Look::Inset,
                on_click: Some(p.on_local::<Ai>(move |_, view| view.pick(id, index, multi))),
                on_hover: None,
                on_dismiss: None,
                countdown: None,
                selected: picked,
                motion: Motion::Appear,
                shown_height: None,
                min_height: None,
            },
            vec![Block::Item(
                Item {
                    id: format!("{at}-q{step}-option-{index}-item").into(),
                    lead: Some(Lead {
                        mark: Some(Mark::Choice {
                            picked,
                            many: multi,
                        }),
                        size: Some(CHOICE),
                        ..Default::default()
                    }),
                    title: label.clone().into(),
                    wrap: true,
                    ..Default::default()
                },
                (!description.is_empty())
                    .then(|| Block::Text(Text::new(Tone::Caption(OVERLAY2), description.clone())))
                    .into_iter()
                    .collect(),
            )],
        ));
    }
    let labels: Vec<Vec<String>> = questions
        .iter()
        .map(|question| {
            question
                .options
                .iter()
                .map(|(label, _)| label.clone())
                .collect()
        })
        .collect();
    // Without a pick, Next skips the question; Send waits until some question has one.
    let ready = !chosen.is_empty();
    let answered = picks.chosen.iter().any(|chosen| !chosen.is_empty());
    // A question that takes several answers counts them on the button.
    let label = |text: &str| {
        if multi && ready {
            format!("{text} ({})", chosen.len())
        } else {
            text.to_owned()
        }
    };
    let next = if last {
        let send = p.on_local::<Ai>(move |ai, view| {
            let picks = view.picks(id);
            if picks.chosen.iter().all(Vec::is_empty) || !view.steady() {
                return;
            }
            let picked = labels
                .iter()
                .enumerate()
                .map(|(step, options)| {
                    picks
                        .chosen
                        .get(step)
                        .into_iter()
                        .flatten()
                        .filter_map(|index| options.get(*index).cloned())
                        .collect()
                })
                .collect();
            ai.answer(id, Answer::Picked(picked));
        });
        IconButton::text(label("Send answers"), answered, send)
    } else {
        IconButton::text(
            if ready {
                label("Next")
            } else {
                "Skip".to_owned()
            },
            ready,
            p.on_local::<Ai>(move |_, view| view.next_question(id)),
        )
    };
    let terminal = IconButton::text(
        "Reply in terminal",
        false,
        p.on_local::<Ai>(move |ai, view| {
            if view.steady() {
                ai.answer(id, Answer::Terminal);
            }
        }),
    );
    vec![
        Block::Item(item_for(request, at, step, view), under),
        buttons(vec![terminal, next], lead(view)),
    ]
}

/// Led by Jelly when it is on, otherwise Claude's mark.
fn item_for(request: &Request, at: &str, step: usize, view: &View) -> Item {
    let now = time::now_ms();
    let pose = view.pose();
    // Jelly stands at the top of the card, beside its first lines.
    let top = pose.is_some();
    let tint = pose.is_none().then_some(PEACH);
    let mark = pose.map_or_else(
        || Mark::Glyph(harness::glyph(Source::Claude).to_path_buf(), PEACH),
        mascot::mark,
    );
    Item {
        id: format!("{at}-item").into(),
        lead: Some(Lead {
            mark: Some(mark),
            tint,
            size: Some(lead(view)),
            top,
            ..Default::default()
        }),
        overline: Some(format!("Claude Code · {}", request.project).into()),
        title: title(request, step).into(),
        wrap: true,
        trail: vec![Trail::Faint(format::ago(request.received_at, now).into())],
        ..Default::default()
    }
}

/// The time `request` has left as of the last hold or release, paused while held.
fn countdown(request: &Request, hold: Hold) -> Option<Countdown> {
    if request.lifetime <= 0 {
        return None;
    }
    let from = hold
        .since
        .unwrap_or(hold.released_at)
        .max(request.received_at);
    let left_ms = (request.expires_at - from).max(0);
    Some(Countdown {
        left: (left_ms as f32 / request.lifetime as f32).min(1.0),
        running: hold
            .since
            .is_none()
            .then(|| Duration::from_millis(u64::try_from(left_ms).unwrap_or(0))),
        round: hold.round,
        color: ACCENT,
    })
}

/// One request as a card of its own, with what it asks and the ways to answer. `countdown` shows
/// the time it has left, as a pop-up does; `leaving` slides out one just answered.
pub(in crate::features::ai) fn frame(
    request: &Request,
    view: &View,
    p: &PanelCx<'_>,
    countdown: Option<Hold>,
    leaving: bool,
) -> Block {
    let at = format!("ai-request-{}", request.id);
    let blocks = match request.ask {
        Ask::Permission { .. } => permission_blocks(request, &at, view, p),
        Ask::Questions { .. } => question_blocks(request, &at, view, p),
    };
    Block::Frame(
        FrameView {
            id: at.clone().into(),
            look: Look::Raised { urgent: false },
            on_click: None,
            on_hover: None,
            on_dismiss: None,
            countdown: countdown.and_then(|hold| self::countdown(request, hold)),
            selected: false,
            motion: if leaving {
                Motion::Leave
            } else {
                Motion::Appear
            },
            shown_height: None,
            min_height: None,
        },
        blocks,
    )
}

#[cfg(test)]
#[path = "asking_test.rs"]
mod tests;
