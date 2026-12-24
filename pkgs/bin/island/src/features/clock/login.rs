//! What a feed's server asks for before it gives the feed. A secret from the config stays in its
//! file and is read each time the feed is fetched; one typed in the panel is kept in island's
//! encrypted database.

use std::{
    fmt, fs,
    path::{Path, PathBuf},
};

use base64::{Engine, engine::general_purpose::STANDARD};

use super::state::SignedIn;
use crate::secret::SecretString;

/// A secret typed in the panel.
#[derive(Clone)]
pub struct Held(SecretString);

impl Held {
    pub fn new(secret: &str) -> Self {
        let mut held = SecretString::default();
        held.push_str(secret);
        Self(held)
    }

    pub fn as_str(&self) -> &str {
        self.0.as_str()
    }
}

impl From<SecretString> for Held {
    fn from(secret: SecretString) -> Self {
        Self(secret)
    }
}

impl fmt::Debug for Held {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("…")
    }
}

impl PartialEq for Held {
    fn eq(&self, other: &Self) -> bool {
        self.as_str() == other.as_str()
    }
}

impl Eq for Held {}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Login {
    Basic {
        username: String,
        password_file: PathBuf,
    },
    Bearer {
        token_file: PathBuf,
    },
    Password {
        username: String,
        password: Held,
    },
    Token(Held),
}

fn secret(path: &Path) -> Result<String, String> {
    let text = fs::read_to_string(path)
        .map_err(|error| format!("cannot read {}: {error}", path.display()))?;
    let secret = text.trim_end_matches(['\r', '\n']);
    if secret.is_empty() {
        return Err(format!("cannot use {}: it is empty", path.display()));
    }
    Ok(secret.to_owned())
}

fn basic(username: &str, password: &str) -> String {
    format!(
        "Basic {}",
        STANDARD.encode(format!("{username}:{password}"))
    )
}

impl Login {
    /// The `Authorization` header.
    pub fn header(&self) -> Result<String, String> {
        match self {
            Self::Basic {
                username,
                password_file,
            } => Ok(basic(username, &secret(password_file)?)),
            Self::Bearer { token_file } => Ok(format!("Bearer {}", secret(token_file)?)),
            Self::Password { username, password } => Ok(basic(username, password.as_str())),
            Self::Token(token) => Ok(format!("Bearer {}", token.as_str())),
        }
    }

    /// One typed in the panel, as the database keeps it: a user name for a password, none for a
    /// token.
    pub fn kept(username: Option<String>, secret: Option<String>) -> Option<Self> {
        let secret = Held::new(&secret?);
        Some(match username {
            Some(username) => Self::Password {
                username,
                password: secret,
            },
            None => Self::Token(secret),
        })
    }

    /// Its user name and secret, for the database; none for one from the config.
    pub fn to_keep(&self) -> (Option<&str>, Option<&str>) {
        match self {
            Self::Password { username, password } => (Some(username), Some(password.as_str())),
            Self::Token(token) => (None, Some(token.as_str())),
            Self::Basic { .. } | Self::Bearer { .. } => (None, None),
        }
    }

    /// What the panel shows of one typed there.
    pub fn shown(&self) -> Option<SignedIn> {
        match self {
            Self::Password { username, .. } => Some(SignedIn::Password(username.clone())),
            Self::Token(_) => Some(SignedIn::Token),
            Self::Basic { .. } | Self::Bearer { .. } => None,
        }
    }
}

#[cfg(test)]
#[path = "login_test.rs"]
mod tests;
