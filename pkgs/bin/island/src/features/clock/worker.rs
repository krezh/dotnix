//! The clock's worker: the minute, each calendar fetched in turn on a thread of its own, the
//! reminders, and what the panel asks for.

mod alerts;
mod calendar;
mod edit;
mod message;
mod run;
mod source;
mod sync;
mod tracked;

pub use message::Message;
pub use run::run;
