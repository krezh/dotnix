use super::{
    runtime::{Downloads, Request},
    view::View,
};
use crate::{
    components::input::{self, Edit},
    features::Outcome,
    key::Key,
};

pub(super) fn submit(downloads: &Downloads, view: &mut View) {
    if let Some(link) = view.submit() {
        downloads.request(Request::Add(link, None));
    }
}

/// Only heard while the field is typed in.
pub(super) fn key(downloads: &Downloads, view: &mut View, key: &Key) -> Outcome {
    if key.control && key.name == "v" {
        downloads.request(Request::Paste);
        return Outcome::Open;
    }
    // What was handed over is not changed while the engine reads it.
    if view.busy && key.name != "escape" {
        return Outcome::Open;
    }
    match input::edit(&mut view.link, key) {
        Edit::Cancel => return Outcome::Close,
        Edit::Send => submit(downloads, view),
        Edit::Changed => view.typed(),
        Edit::Ignored => {}
    }
    Outcome::Open
}
