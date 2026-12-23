mod ask;
pub(in crate::features::ai) mod client;
mod encode;
mod input;
mod live;
mod plugin;
mod registry;
pub(in crate::features::ai) mod server;
mod subject;
mod transcript;

pub(in crate::features::ai) use ask::request;
pub(in crate::features::ai) use encode::answer;
#[cfg(test)]
pub(in crate::features::ai) use input::parse;
pub(in crate::features::ai) use input::{EVENTS, Hook, Origin, Reading};
pub(in crate::features::ai) use registry::{apply, halted, resumed};
