//! NetworkManager over the system bus: what it manages, and asking it to change.

mod bus;
mod connection;
mod devices;
mod signals;
mod wifi;

pub(super) use connection::{Saved, activate, activity, deactivate, forget, reason, saved};
pub(super) use devices::{Device, ETHERNET, Snapshot, WIFI, active_address, kind_label, snapshot};
pub(super) use signals::{Change, changes};
pub(super) use wifi::{join, password_failure, scan, set_wireless};
