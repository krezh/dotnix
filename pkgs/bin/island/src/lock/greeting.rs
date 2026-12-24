//! What makes the lock a login screen: who logs in and their picture, the sessions to pick from,
//! and where the wallpapers they last had are kept for it.

use std::{
    path::PathBuf,
    sync::{Arc, atomic::AtomicUsize},
};

pub struct Greeting {
    pub name: String,
    pub face: Option<PathBuf>,
    pub sessions: Vec<String>,
    /// Which of them is picked, shared with whoever starts it.
    pub chosen: Arc<AtomicUsize>,
    /// awww's notes as kept for the login screen.
    pub notes: Option<PathBuf>,
    /// Called with the last picture still up, instead of unlocking: what holds it until something
    /// else has the screen.
    pub holds: Option<Box<dyn FnOnce()>>,
}
