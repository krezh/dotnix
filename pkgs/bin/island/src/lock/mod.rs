//! The lock screen: the bar's glass poured over the whole of every screen, until the password is
//! right.

mod app;
mod auth;
mod button;
mod clock;
mod course;
mod entry;
mod field;
mod glass_box;
mod greeting;
mod ground;
mod hang;
mod item;
mod keyboard;
mod news;
mod overlay;
mod pam;
mod papers;
mod password;
mod pen;
mod pick;
mod plain;
mod rest;
mod run;
mod saver;
mod scope;
mod screen;
mod session;
mod settings;
mod shot;
mod sketch;
mod sleep;
mod title;
mod transition;
mod view;
pub(crate) mod wallpaper;
mod watchdog;

pub use auth::{Authenticator, Verdict};
pub use clock::Clock;
pub use greeting::Greeting;
pub use ground::Ground;
pub use password::{Password, SecretBytes};
pub use pen::{Pen, Spot, paint};
pub use run::{OPTIONS, SAFE, greet, run, start_hidden, start_idle};
pub use settings::Settings;
