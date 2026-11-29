use zbus::{Connection, block_on};

use super::Action;
use crate::{
    dbus::uncached,
    logind::{MANAGER, MANAGER_PATH, NAME},
};

/// Asks logind to do `action`, as this session or for the machine.
pub fn logind(action: Action) -> zbus::Result<()> {
    block_on(async {
        let connection = Connection::system().await?;
        let (path, interface, method) = action.logind();
        let proxy = uncached(&connection, NAME, path, interface).await?;
        if interface == MANAGER {
            proxy.call::<_, _, ()>(method, &(true,)).await
        } else {
            proxy.call::<_, _, ()>(method, &()).await
        }
    })
}

/// What, who, why, mode, user and process.
type Inhibitor = (String, String, String, String, u32, u32);

/// Whether logind would do `action` now, asked before anything closes so a refusal leaves the
/// session as it was. Only what logind does for the machine is asked; the session's own are
/// always allowed.
pub fn allowed(action: Action) -> Result<(), String> {
    let (_, interface, method) = action.logind();
    if interface != MANAGER {
        return Ok(());
    }
    let (answer, inhibitors) = block_on(async {
        let connection = Connection::system().await?;
        let proxy = uncached(&connection, NAME, MANAGER_PATH, MANAGER).await?;
        let answer: String = proxy.call(format!("Can{method}").as_str(), &()).await?;
        let inhibitors: Vec<Inhibitor> = proxy.call("ListInhibitors", &()).await?;
        Ok::<_, zbus::Error>((answer, inhibitors))
    })
    .map_err(|error| format!("cannot ask logind: {error}"))?;
    verdict(action, &answer, &inhibitors)
}

/// What `Can…` answered, in words when it is no.
pub fn verdict(action: Action, answer: &str, inhibitors: &[Inhibitor]) -> Result<(), String> {
    let label = action.label();
    match answer {
        "yes" | "challenge" => Ok(()),
        "no" => Err(format!("{label} is not allowed for you on this machine")),
        "na" => Err(format!("{label} is not available on this machine")),
        "inhibited" | "inhibitor-blocked" | "challenge-inhibitor-blocked" => {
            let kind = if matches!(action, Action::Suspend | Action::Hibernate) {
                "sleep"
            } else {
                "shutdown"
            };
            let holders: Vec<String> = inhibitors
                .iter()
                .filter(|(what, _, _, mode, _, _)| {
                    mode.starts_with("block") && what.split(':').any(|what| what == kind)
                })
                .map(|(_, who, why, _, _, _)| {
                    if why.trim().is_empty() {
                        who.clone()
                    } else {
                        format!("{who} ({why})")
                    }
                })
                .collect();
            Err(if holders.is_empty() {
                format!("{label} is blocked by another program")
            } else {
                format!("{label} is blocked by {}", holders.join(", "))
            })
        }
        other => Err(format!("{label} is not possible now: logind says {other}")),
    }
}

#[cfg(test)]
#[path = "logind_test.rs"]
mod tests;
