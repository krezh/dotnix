//! What a reviewed build changes: packages, configuration files, release notes, and the services
//! activation would touch.

pub mod config_diff;
pub mod flow;
pub mod markdown;
mod model;
pub mod notes;
pub mod present;
pub mod services;

pub use model::{
    Change, ChangeStatus, Report, ReportMetadata, ready_title, remove_config_files,
    report_from_diff,
};
pub use services::{ServiceGroup, service_impact};
