//! Molt without its window: what it reads and runs, and what each screen knows and shows, for any
//! front end to draw.

#![forbid(unsafe_code)]

pub mod activation;
pub mod build;
pub mod cache;
pub mod cleanup;
pub mod closure;
pub mod command;
pub mod config;
pub mod home;
pub mod inputs;
pub mod nix;
pub mod protocol;
pub mod report;
pub mod search;
#[doc(hidden)]
pub mod test_support;
pub mod units;
pub mod watchlist;
