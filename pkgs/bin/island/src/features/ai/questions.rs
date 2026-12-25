//! The form for questions a model asks, one at a time: tabs from one to the next, the options of
//! the one showing, and what moves on or sends the answers. The chat shows it in its reply, and a
//! session's request in its pop-up.

use std::sync::Arc;

use super::{
    Ai,
    sessions::session::{Answer, Question},
    view::{Picks, View},
};
use crate::{
    features::PanelCx,
    panel::{
        Block, ButtonRow, Handler, IconButton, Pick, Picks as PickList, RowLead, Rows, Share,
        SharedString, TabLabel, Views,
    },
    units,
};

/// Between the parts of the form.
const GAP: f32 = 10.0;
/// The most of a question's name its tab shows, in characters.
const NAME: usize = 16;
/// How many characters the tabs hold between them in a pop-up before all but the one showing go by
/// their numbers.
const NARROW: usize = 30;

/// Who asks, which is where the answers go.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Asker {
    /// A session, by its request.
    Session(u64),
    /// The chat, by what its question's answer goes back under.
    Chat(String),
}

pub(super) struct Form<'a> {
    pub(super) asker: Asker,
    pub(super) questions: &'a Arc<Vec<Question>>,
    /// In a pop-up, with less room; at least this wide.
    pub(super) narrow: Option<f32>,
    /// The way past answering here.
    pub(super) past: (SharedString, Handler),
    /// Before the options, such as the question itself.
    pub(super) before: Option<Block>,
}

/// The question showing, of `questions`.
pub(super) fn step(picks: &Picks, questions: &[Question]) -> usize {
    picks.step.min(questions.len().saturating_sub(1))
}

/// Goes on to the next question, or sends the answers after the last once there are any.
pub(super) fn advance(ai: &Ai, view: &mut View, asker: &Asker, questions: &[Question]) {
    let picks = view.picks(asker);
    if step(&picks, questions) + 1 < questions.len() {
        view.next_question(asker);
    } else if picks.answered() {
        let answers = picks.answers(questions);
        match asker {
            Asker::Session(id) => ai.answer(*id, Answer::Picked(answers)),
            Asker::Chat(id) => ai.chat_answer(id.clone(), Some(answers)),
        }
    }
}

/// What each question's tab says.
fn names(questions: &[Question], at: usize, narrow: bool) -> Vec<String> {
    let names: Vec<String> = questions
        .iter()
        .enumerate()
        .map(|(index, question)| match question.header.trim() {
            "" => (index + 1).to_string(),
            header => units::truncate(header, NAME),
        })
        .collect();
    let long = names.iter().map(|name| name.chars().count()).sum::<usize>() > NARROW;
    if !narrow || !long {
        return names;
    }
    names
        .into_iter()
        .enumerate()
        .map(|(index, name)| {
            if index == at {
                name
            } else {
                (index + 1).to_string()
            }
        })
        .collect()
}

fn tabs(form: &Form<'_>, picks: &Picks, at: usize, p: &PanelCx<'_>) -> Block {
    let asker = form.asker.clone();
    Block::Views(Views {
        lead: None,
        tabs: names(form.questions, at, form.narrow.is_some())
            .into_iter()
            .enumerate()
            .map(|(index, name)| TabLabel {
                label: name.into(),
                glyph: None,
                count: None,
                dot: None,
                done: picks.count(index) > 0,
            })
            .collect(),
        selected: at,
        on_select: p.on_local_with::<Ai, usize>(move |_, view, index| {
            view.picks_mut(&asker).step = index;
        }),
        picks: Vec::new(),
        segments: None,
        field: None,
        buttons: Vec::new(),
        icons: Vec::new(),
        passing: None,
        back: None,
        status: None,
        centered: true,
    })
}

fn options(form: &Form<'_>, picks: &Picks, at: usize, id: &str, p: &PanelCx<'_>) -> Block {
    let question = &form.questions[at];
    let many = question.multi;
    let mut rows: Vec<Pick> = question
        .options
        .iter()
        .enumerate()
        .map(|(index, (label, description))| {
            let asker = form.asker.clone();
            Pick {
                label: label.clone().into(),
                detail: description.clone().into(),
                picked: picks.has(at, index),
                on_click: p.on_local::<Ai>(move |_, view| {
                    view.picks_mut(&asker).pick(at, index, many);
                }),
            }
        })
        .collect();
    rows.extend(picks.typed(at).map(|typed| {
        let asker = form.asker.clone();
        Pick {
            label: typed.to_owned().into(),
            detail: "Your own answer".into(),
            picked: true,
            on_click: p.on_local::<Ai>(move |_, view| view.picks_mut(&asker).erase(at)),
        }
    }));
    Block::Picks(PickList {
        share: Share::Rows(Rows {
            id: format!("{id}-options-{at}").into(),
            many,
            under: form.narrow.is_some(),
            min_width: form.narrow,
        }),
        picks: rows,
    })
}

fn buttons(form: &mut Form<'_>, picks: &Picks, at: usize, p: &PanelCx<'_>) -> Block {
    let count = picks.count(at);
    let last = at + 1 == form.questions.len();
    let (words, lit) = match (last, count > 0) {
        (true, _) => ("Send answers", picks.answered()),
        (false, true) => ("Next", true),
        (false, false) => ("Skip", false),
    };
    // A question that takes several answers counts them on the button.
    let label = if form.questions[at].multi && count > 0 {
        format!("{words} ({count})")
    } else {
        words.to_owned()
    };
    let asker = form.asker.clone();
    let questions = Arc::clone(form.questions);
    let next = IconButton {
        enabled: lit || !last,
        ..IconButton::text(
            label,
            lit,
            p.on_local::<Ai>(move |ai, view| {
                if view.steady() {
                    advance(ai, view, &asker, &questions);
                }
            }),
        )
    };
    let (past, on_past) = form.past.clone();
    Block::Buttons(ButtonRow {
        lead: Some(RowLead::Button(IconButton::text(past, false, on_past))),
        fill: false,
        labels: false,
        buttons: vec![next],
        compact: true,
        indent: 0.0,
        menu: None,
        end: false,
    })
}

/// `id` names it, so its options are told from another form's.
pub(super) fn form(mut form: Form<'_>, id: &str, view: &View, p: &PanelCx<'_>) -> Block {
    let picks = view.picks(&form.asker);
    let at = step(&picks, form.questions);
    let mut parts = Vec::new();
    // One question has nothing to go between.
    if form.questions.len() > 1 {
        parts.push(tabs(&form, &picks, at, p));
    }
    parts.extend(form.before.take());
    parts.push(options(&form, &picks, at, id, p));
    parts.push(buttons(&mut form, &picks, at, p));
    Block::Grid(1, [0.0, GAP], parts)
}

#[cfg(test)]
#[path = "questions_test.rs"]
mod tests;
