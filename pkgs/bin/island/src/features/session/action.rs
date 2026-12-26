use serde::Deserialize;

use crate::{
    logind::{MANAGER, MANAGER_PATH, SESSION, SESSION_PATH},
    theme::{BLUE, MAUVE, PEACH, RED, TEAL, YELLOW},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Action {
    Lock,
    Logout,
    Suspend,
    Hibernate,
    Reboot,
    Shutdown,
}

struct Details {
    word: &'static str,
    about: &'static str,
    label: &'static str,
    doing: &'static str,
    color: u32,
    ends_session: bool,
    logind: (&'static str, &'static str, &'static str),
}

impl Action {
    pub const ALL: [Action; 6] = [
        Action::Lock,
        Action::Logout,
        Action::Suspend,
        Action::Hibernate,
        Action::Reboot,
        Action::Shutdown,
    ];

    const fn details(self) -> Details {
        match self {
            Self::Lock => Details {
                word: "lock",
                about: "Lock the screen",
                label: "Lock",
                doing: "Locking the screen",
                color: BLUE,
                ends_session: false,
                logind: (SESSION_PATH, SESSION, "Lock"),
            },
            Self::Logout => Details {
                word: "logout",
                about: "Close every app, then log out",
                label: "Log out",
                doing: "Logging out",
                color: PEACH,
                ends_session: true,
                logind: (SESSION_PATH, SESSION, "Terminate"),
            },
            Self::Suspend => Details {
                word: "suspend",
                about: "Suspend to memory",
                label: "Suspend",
                doing: "Suspending",
                color: MAUVE,
                ends_session: false,
                logind: (MANAGER_PATH, MANAGER, "Suspend"),
            },
            Self::Hibernate => Details {
                word: "hibernate",
                about: "Hibernate to disk",
                label: "Hibernate",
                doing: "Hibernating",
                color: TEAL,
                ends_session: false,
                logind: (MANAGER_PATH, MANAGER, "Hibernate"),
            },
            Self::Reboot => Details {
                word: "reboot",
                about: "Close every app, then restart the computer",
                label: "Reboot",
                doing: "Restarting",
                color: YELLOW,
                ends_session: true,
                logind: (MANAGER_PATH, MANAGER, "Reboot"),
            },
            Self::Shutdown => Details {
                word: "shutdown",
                about: "Close every app, then shut the computer down",
                label: "Shut down",
                doing: "Shutting down",
                color: RED,
                ends_session: true,
                logind: (MANAGER_PATH, MANAGER, "PowerOff"),
            },
        }
    }

    pub(super) const fn form(self) -> crate::control::Form {
        let details = self.details();
        crate::control::form(details.word, crate::control::Value::Nothing, details.about)
    }

    pub fn parse(word: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|action| action.word() == word)
    }

    pub fn word(self) -> &'static str {
        self.details().word
    }

    pub fn label(self) -> &'static str {
        self.details().label
    }

    pub fn doing(self) -> &'static str {
        self.details().doing
    }

    pub fn color(self) -> u32 {
        self.details().color
    }

    pub fn ends_session(self) -> bool {
        self.details().ends_session
    }

    pub fn logind(self) -> (&'static str, &'static str, &'static str) {
        self.details().logind
    }
}

#[cfg(test)]
#[path = "action_test.rs"]
mod tests;
