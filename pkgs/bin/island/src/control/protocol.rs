use std::time::Duration;

use zbus::{Connection, Proxy, block_on};

use super::report::Report;
use crate::{
    cli::{Line, Mistake, not_running},
    dbus::session_within,
    profile,
};

pub const PATH: &str = "/io/github/krezh/Island";
pub const INTERFACE: &str = "io.github.krezh.Island.Control";

const ANSWERS_WITHIN: Duration = Duration::from_secs(30);

/// The answer `Run` sends back.
pub fn encode(answer: &Result<Report, String>) -> String {
    serde_json::to_string(answer).unwrap_or_default()
}

/// What island answered. One started before answers were sent back says nothing on success
/// and its mistake as text otherwise.
fn decode(reply: String) -> Result<Report, Mistake> {
    if reply.is_empty() {
        return Ok(Report::default());
    }
    match serde_json::from_str::<Result<Report, String>>(&reply) {
        Ok(answer) => answer.map_err(|error| Mistake::new(Line::new().plain(error))),
        Err(_) => Err(Mistake::new(Line::new().plain(reply))),
    }
}

/// Hands checked `args` to the running island, and gives back its answer.
pub fn send(args: &[String]) -> Result<Report, Mistake> {
    let connection = block_on(session_within(ANSWERS_WITHIN))
        .map_err(|error| Mistake::new(Line::new().plain(format!("No session bus: {error}"))))?;
    ask(&connection, profile::instance(), args)
}

/// Hands checked `args` to the island holding the name `island`, and gives back its answer.
pub fn ask(connection: &Connection, island: &str, args: &[String]) -> Result<Report, Mistake> {
    let reply: String = block_on(async {
        let proxy = Proxy::new(connection, island, PATH, INTERFACE)
            .await
            .map_err(|error| unanswered(&error))?;
        proxy
            .call("Run", &(args,))
            .await
            .map_err(|error| unanswered(&error))
    })?;
    decode(reply)
}

fn unanswered(error: &zbus::Error) -> Mistake {
    match error {
        zbus::Error::MethodError(name, ..)
            if name.as_str() == "org.freedesktop.DBus.Error.ServiceUnknown"
                || name.as_str() == "org.freedesktop.DBus.Error.NameHasNoOwner" =>
        {
            not_running()
        }
        zbus::Error::InputOutput(_) => {
            Mistake::new(Line::new().plain("island is running but does not answer"))
        }
        error => Mistake::new(Line::new().plain(format!("island did not answer: {error}"))),
    }
}
