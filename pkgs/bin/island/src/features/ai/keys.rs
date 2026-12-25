use super::{
    Ai,
    chat::asked::Asked,
    questions::{self, Asker},
    state::State,
    view::{Tab, View},
};
use crate::{features::Outcome, key::Key, panel::Edit};

/// Asks what is in the field: again in place of the question being edited, or as a new one.
pub(super) fn send(ai: &Ai, view: &mut View) {
    let text = std::mem::take(&mut view.draft);
    match view.editing.take() {
        Some(index) => ai.chat_edit(index, text),
        None => ai.chat_send(text),
    }
}

/// Takes what is in the field as your own answer to the question showing, and moves on from there,
/// or only moves on when the field is empty and the question has an answer.
pub(super) fn reply(ai: &Ai, view: &mut View, asked: &Asked) {
    let asker = Asker::Chat(asked.id.clone());
    let at = questions::step(&view.picks(&asker), &asked.questions);
    let text = view.draft.trim().to_owned();
    if text.is_empty() {
        if view.picks(&asker).count(at) == 0 {
            return;
        }
    } else {
        view.draft.clear();
        let multi = asked.questions[at].multi;
        view.picks_mut(&asker).write(at, text, multi);
    }
    questions::advance(ai, view, &asker, &asked.questions);
}

/// Typing goes to the chat while it shows. There Up in an empty field edits your last question,
/// and Enter answers
/// what a reply asks. Escape stops a reply on its way, then puts back an edit, before it closes the panel.
/// Elsewhere only Escape does anything, closing the panel.
pub(super) fn key(ai: &Ai, state: &State, view: &mut View, keystroke: &Key) -> Outcome {
    if view.tab != Tab::Chat {
        return if keystroke.name == "escape" {
            Outcome::Close
        } else {
            Outcome::Open
        };
    }
    let chat = &state.chat;
    view.typing = None;
    if keystroke.name == "up" && view.draft.is_empty() && !chat.busy && view.editing.is_none() {
        if let Some((index, line)) = chat
            .lines
            .iter()
            .enumerate()
            .rev()
            .find(|(_, line)| line.mine)
        {
            view.edit(index, line.text.clone());
        }
        return Outcome::Open;
    }
    match crate::components::input::edit(&mut view.draft, keystroke) {
        Edit::Cancel if chat.busy => {
            ai.chat_stop();
            Outcome::Open
        }
        Edit::Cancel if view.cancel_edit() => Outcome::Open,
        Edit::Cancel => Outcome::Close,
        Edit::Send => {
            if let Some(asked) = chat.waiting() {
                reply(ai, view, asked);
            } else if !chat.busy && !view.draft.trim().is_empty() {
                send(ai, view);
            }
            Outcome::Open
        }
        Edit::Changed | Edit::Ignored => Outcome::Open,
    }
}
