mod errors;
mod progress;
mod run;

pub use errors::failed_derivations;
/// Only tests build activity records by hand; the app reads them through `NixBuildProgress`.
#[doc(hidden)]
pub use progress::NixActivityProgress;
pub use progress::{FlakeFetch, NixBuildProgress, NixProgressMetric};
pub use run::{run, run_nix_command, strip_ansi};
