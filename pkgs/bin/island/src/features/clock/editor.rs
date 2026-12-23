//! The form that changes a calendar added in the panel, in place of its settings while its row
//! grows to fit.

use super::{
    form::{Form, How},
    parts::{field, foot, hint, labelled, stack},
    runtime::{Clock, Request},
    state::{Calendar, Check, Fault},
    view::{Field, View},
    words,
};
use crate::{
    components::input::masked,
    features::PanelCx,
    panel::{Block, InputView, Item, Pick, Picks, Share, SharedString, Trail, Unfolding},
    theme::{CRITICAL, OVERLAY1},
    units,
};

/// How often a calendar can be fetched, in seconds.
const EVERY: [u32; 5] = [900, 1_800, 3_600, 21_600, 86_400];
/// Between the fields for signing in, and over them.
const FIELD_GAP: f32 = 8.0;

/// Names the form's motion.
pub const EDIT: &str = "edit";
/// Names that of its fields for signing in, and of the user name among them.
pub const SIGN_IN: &str = "edit-sign-in";
pub const USERNAME: &str = "edit-username";

fn picks(picks: Vec<Pick>) -> Block {
    Block::Picks(Picks {
        share: Share::Even,
        picks,
    })
}

fn pick(
    label: impl Into<SharedString>,
    picked: bool,
    p: &PanelCx<'_>,
    change: impl Fn(&mut View) + 'static,
) -> Pick {
    Pick {
        label: label.into(),
        detail: SharedString::default(),
        picked,
        on_click: p.on_local::<Clock>(move |_, view: &mut View| change(view)),
    }
}

fn every(form: &Form, p: &PanelCx<'_>) -> Block {
    let each = |label: String, every: Option<u32>| {
        pick(label, form.every == every, p, move |view| {
            if let Some(form) = &mut view.form {
                form.every = every;
            }
        })
    };
    let times = EVERY
        .into_iter()
        .map(|seconds| each(words::lead(seconds / 60), Some(seconds)));
    picks(
        std::iter::once(each("Auto".to_owned(), None))
            .chain(times)
            .collect(),
    )
}

/// What its server asks for, opening under the choice.
fn fields(form: &Form, check: &Check, width: f32, view: &View, p: &PanelCx<'_>) -> Block {
    let username = InputView {
        wrong: view.wrong(Field::Username, Fault::Username, check),
        ..field(&form.username, "User name", Field::Username, view, p)
    };
    let username = Unfolding {
        width,
        open: view.motion.unfolded(USERNAME, form.asks == How::Password),
        below: FIELD_GAP,
        blocks: vec![Block::Input(username)],
        ..Default::default()
    };
    let placeholder = match form.asks {
        _ if form.keeps() => "Unchanged",
        How::Token => "Token",
        How::None | How::Password => "Password",
    };
    let secret = InputView {
        text: masked(form.secret.as_str()),
        wrong: view.wrong(Field::Secret, Fault::Secret, check),
        ..field("", placeholder, Field::Secret, view, p)
    };
    Block::Unfolding(Unfolding {
        width,
        open: view.motion.unfolded(SIGN_IN, form.how != How::None),
        blocks: vec![stack(
            FIELD_GAP,
            vec![
                // Nothing, for the gap over the first field to fold with it.
                Block::Rows(Vec::new()),
                stack(0.0, vec![Block::Unfolding(username), Block::Input(secret)]),
            ],
        )],
        ..Default::default()
    })
}

fn about(form: &Form, calendar: &Calendar) -> (String, u32) {
    if calendar.editing.busy {
        return ("Checking the link…".to_owned(), OVERLAY1);
    }
    if let Some(error) = &calendar.editing.error {
        return (units::capitalise(error), CRITICAL);
    }
    let words = match form.how {
        How::Password => "The password is kept in island's encrypted database.".to_owned(),
        How::Token => "The token is kept in island's encrypted database.".to_owned(),
        How::None => {
            let every = words::every(calendar.sync.value);
            if calendar.sync.fixed {
                format!("Auto is every {every}, set in your config.")
            } else {
                format!("Auto follows the calendar, or every {every}.")
            }
        }
    };
    (words, OVERLAY1)
}

/// The form, `width` across.
pub fn blocks(
    form: &Form,
    calendar: &Calendar,
    width: f32,
    view: &View,
    p: &PanelCx<'_>,
) -> Vec<Block> {
    let link = InputView {
        busy: calendar.editing.busy,
        wrong: view.wrong(Field::EditLink, Fault::Link, &calendar.editing),
        ..field(&form.link, "Link or path", Field::EditLink, view, p)
    };
    let how = How::ALL
        .into_iter()
        .map(|how| {
            pick(how.label(), form.how == how, p, move |view| {
                view.sign_in(how);
            })
        })
        .collect();
    let (words, color) = about(form, calendar);
    vec![
        labelled(
            "Name",
            vec![Block::Input(field(
                &form.name,
                "Name as it is",
                Field::EditName,
                view,
                p,
            ))],
        ),
        labelled("Link", vec![Block::Input(link)]),
        labelled("Sync every", vec![every(form, p)]),
        stack(
            0.0,
            vec![
                labelled("Sign in", vec![picks(how)]),
                fields(form, &calendar.editing, width, view, p),
            ],
        ),
        hint(format!("calendar-edit-about-{}", form.key), words, color),
    ]
}

/// Saves or leaves it, at the row's foot.
pub fn ends(form: &Form, calendar: &Calendar, p: &PanelCx<'_>) -> Block {
    let cancel = p.on_local::<Clock>(|clock, view: &mut View| {
        view.stop_editing();
        clock.send(Request::StopEditing);
    });
    let save = form.ready(&calendar.editing).then(|| {
        p.on_local::<Clock>(|clock, view: &mut View| {
            if let Some(form) = &view.form {
                clock.send(Request::Edit(form.changes()));
                view.retyped.clear();
            }
        })
    });
    foot(Item {
        id: format!("calendar-edit-ends-{}", form.key).into(),
        trail: vec![
            Trail::Quiet("Cancel".into(), cancel),
            Trail::Main("Save".into(), save),
        ],
        ..Default::default()
    })
}
