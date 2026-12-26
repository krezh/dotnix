//! The Bluetooth feature's worker. It reads BlueZ once, then follows its signals: objects added and
//! removed, properties changed, and BlueZ itself coming and going. Requests from the panel arrive
//! on the same loop; slow ones, such as connecting, run on their own thread and say when they end.

mod connections;
mod discovery;
mod pairing;
mod run;
mod signals;
mod world;

pub(super) use run::run;
