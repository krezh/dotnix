//! The network feature's worker. It reads NetworkManager when NetworkManager says something
//! changed, measures what the charts show only while the panel is open, keeps the day's data used,
//! carries out requests, and publishes what the islands show. Nothing runs on a timer while the
//! panel is closed and the network is quiet.

mod connections;
mod measurement;
mod run;
mod snapshot;
mod traffic;
mod world;

pub(super) use run::run;
