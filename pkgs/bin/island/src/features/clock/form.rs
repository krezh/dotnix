//! What is typed to change a calendar added in the panel, from what it is now, and what saving it
//! asks of the worker.

use super::{
    state::{Check, Own, SignedIn, Source},
    view::Field,
};
use crate::{components::input::Editable, secret::SecretString};

/// How a calendar's server is signed in to, as picked.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum How {
    #[default]
    None,
    Password,
    Token,
}

impl How {
    pub const ALL: [Self; 3] = [Self::None, Self::Password, Self::Token];

    pub fn label(self) -> &'static str {
        match self {
            Self::None => "None",
            Self::Password => "Password",
            Self::Token => "Token",
        }
    }

    fn of(login: Option<&SignedIn>) -> Self {
        match login {
            None => Self::None,
            Some(SignedIn::Password(_)) => Self::Password,
            Some(SignedIn::Token) => Self::Token,
        }
    }
}

pub enum SignIn {
    None,
    /// A user name, with its password unless the one kept stays.
    Password(String, Option<SecretString>),
    Token(Option<SecretString>),
}

/// A calendar as it is to be.
pub struct Changes {
    pub key: String,
    pub name: String,
    pub link: String,
    /// In seconds; `None` leaves it to the calendar.
    pub every: Option<u32>,
    pub sign_in: SignIn,
}

pub struct Form {
    /// The calendar's.
    pub key: String,
    pub name: String,
    pub link: String,
    pub every: Option<u32>,
    pub how: How,
    /// The fields shown for signing in, which stay as they fold away.
    pub asks: How,
    /// How it signs in now, whose secret stays unless another is typed.
    kept: How,
    pub username: String,
    pub secret: SecretString,
}

impl Form {
    pub fn of(source: &Source, own: &Own) -> Self {
        let how = How::of(own.login.as_ref());
        Self {
            key: source.key.clone(),
            name: source.name.clone(),
            link: own.link.clone(),
            every: own.every,
            how,
            asks: how,
            kept: how,
            username: match &own.login {
                Some(SignedIn::Password(username)) => username.clone(),
                _ => String::new(),
            },
            secret: SecretString::default(),
        }
    }

    pub fn sign_in(&mut self, how: How) {
        if how == self.how {
            return;
        }
        self.how = how;
        if how != How::None {
            if self.asks != how {
                self.secret = SecretString::default();
            }
            self.asks = how;
        }
    }

    /// Whether the secret it signs in with now stays while none is typed.
    pub fn keeps(&self) -> bool {
        self.asks == self.kept && self.kept != How::None
    }

    /// The fields there are to type in, in order.
    pub fn fields(&self) -> Vec<Field> {
        let mut fields = vec![Field::EditName, Field::EditLink];
        match self.how {
            How::None => {}
            How::Password => fields.extend([Field::Username, Field::Secret]),
            How::Token => fields.push(Field::Secret),
        }
        fields
    }

    /// One line in each field, whatever was typed or pasted.
    pub fn tidy(&mut self) {
        self.name = self.name.replace('\n', " ");
        self.link.retain(|char| char != '\n');
        self.username.retain(|char| char != '\n');
        let secret = self.secret.as_str();
        if secret.contains('\n') {
            let mut whole = SecretString::default();
            for line in secret.split('\n') {
                whole.push_str(line);
            }
            self.secret = whole;
        }
    }

    pub fn paste(&mut self, field: Field, text: &str) {
        match field {
            Field::EditName => self.name.append(text),
            Field::EditLink => self.link.append(text),
            Field::Username => self.username.append(text),
            Field::Secret => self.secret.append(text),
            _ => return,
        }
        self.tidy();
    }

    pub fn ready(&self, check: &Check) -> bool {
        !self.link.trim().is_empty() && !check.busy
    }

    pub fn changes(&self) -> Changes {
        let secret = || (!self.secret.as_str().is_empty()).then(|| self.secret.clone());
        Changes {
            key: self.key.clone(),
            name: self.name.trim().to_owned(),
            link: self.link.clone(),
            every: self.every,
            sign_in: match self.how {
                How::None => SignIn::None,
                How::Password => SignIn::Password(self.username.trim().to_owned(), secret()),
                How::Token => SignIn::Token(secret()),
            },
        }
    }
}

#[cfg(test)]
#[path = "form_test.rs"]
mod tests;
