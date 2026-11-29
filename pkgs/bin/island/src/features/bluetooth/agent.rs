//! island as BlueZ's pairing agent: a code to confirm, a device asking to pair and an untrusted
//! device asking to use a service all wait for an answer from the panel; a code to type on the
//! device is shown until pairing ends; anything island cannot answer is refused.

use std::{
    collections::HashSet,
    sync::{Arc, Mutex},
};

use futures::channel::{mpsc::UnboundedSender, oneshot};
use tracing::info;
use zbus::{OwnedObjectPath, fdo, interface};

use super::{bluez, runtime::Request, state::Question};
use crate::sync::lock;

pub const PATH: &str = "/io/github/krezh/Island/Bluetooth/Agent";

/// What the agent is asking now, and where the answer goes.
#[derive(Default)]
pub struct Asked {
    pub next: u64,
    pub current: Option<Ask>,
    reply: Option<oneshot::Sender<bool>>,
}

#[derive(Clone, Debug)]
pub struct Ask {
    pub id: u64,
    pub device: String,
    pub question: Question,
}

impl Asked {
    fn ask(&mut self, device: &OwnedObjectPath, question: Question) -> u64 {
        self.next += 1;
        self.current = Some(Ask {
            id: self.next,
            device: device.as_str().to_owned(),
            question,
        });
        self.reply = None;
        self.next
    }

    /// Answers the question `id`, if it is still the one asked.
    pub fn answer(&mut self, id: u64, yes: bool) {
        if self.current.as_ref().is_some_and(|ask| ask.id == id) {
            self.current = None;
            if let Some(reply) = self.reply.take() {
                let _ = reply.send(yes);
            }
        }
    }

    pub fn clear(&mut self) {
        self.current = None;
        self.reply = None;
    }
}

pub struct Agent {
    pub asked: Arc<Mutex<Asked>>,
    /// Wakes the worker, so the panel shows what is asked at once.
    pub poke: Mutex<UnboundedSender<Request>>,
    /// Whether the adapter is visible, which is the only time a device may ask to pair.
    pub visible: Arc<Mutex<bool>>,
    /// The paths of the devices marked trusted, which use their services unasked.
    pub trusted: Arc<Mutex<HashSet<String>>>,
}

impl Agent {
    fn lock(&self) -> std::sync::MutexGuard<'_, Asked> {
        lock(&self.asked)
    }

    fn poke(&self) {
        let _ = lock(&self.poke).unbounded_send(Request::Refresh);
    }

    /// Asks `question` about `device` in the panel and waits for the answer; no answer is no.
    async fn wait(&self, device: &OwnedObjectPath, question: Question) -> bool {
        let (reply, answer) = oneshot::channel();
        {
            let mut asked = self.lock();
            asked.ask(device, question);
            asked.reply = Some(reply);
        }
        self.poke();
        let yes = answer.await.unwrap_or(false);
        self.poke();
        yes
    }
}

fn refused(what: &str) -> fdo::Error {
    fdo::Error::AccessDenied(format!("island {what}"))
}

/// Six digits, split for reading off a device.
pub fn passkey(code: u32) -> String {
    let digits = format!("{code:06}");
    format!("{} {}", &digits[..3], &digits[3..])
}

#[interface(name = "org.bluez.Agent1")]
impl Agent {
    async fn release(&self) {
        self.lock().clear();
    }

    async fn request_pin_code(&self, _device: OwnedObjectPath) -> fdo::Result<String> {
        Err(refused("cannot type a PIN for a device"))
    }

    async fn request_passkey(&self, _device: OwnedObjectPath) -> fdo::Result<u32> {
        Err(refused("cannot type a passkey for a device"))
    }

    async fn display_pin_code(&self, device: OwnedObjectPath, pincode: String) {
        self.lock().ask(&device, Question::Type(pincode));
        self.poke();
    }

    async fn display_passkey(&self, device: OwnedObjectPath, passkey_value: u32, _entered: u16) {
        self.lock()
            .ask(&device, Question::Type(passkey(passkey_value)));
        self.poke();
    }

    async fn request_confirmation(
        &self,
        device: OwnedObjectPath,
        passkey_value: u32,
    ) -> fdo::Result<()> {
        if self
            .wait(&device, Question::Compare(passkey(passkey_value)))
            .await
        {
            Ok(())
        } else {
            Err(refused("was told not to pair"))
        }
    }

    async fn request_authorization(&self, device: OwnedObjectPath) -> fdo::Result<()> {
        if !*lock(&self.visible) {
            return Err(refused("is not visible to pair with"));
        }
        if self.wait(&device, Question::Pair).await {
            info!(device = device.as_str(), "let a device pair");
            Ok(())
        } else {
            Err(refused("was told not to pair"))
        }
    }

    async fn authorize_service(&self, device: OwnedObjectPath, uuid: String) -> fdo::Result<()> {
        if lock(&self.trusted).contains(device.as_str()) {
            return Ok(());
        }
        let service = match bluez::service(std::slice::from_ref(&uuid)) {
            "" => "a service".to_owned(),
            known => known.to_owned(),
        };
        if self.wait(&device, Question::Service(service)).await {
            info!(device = device.as_str(), uuid, "let a device use a service");
            Ok(())
        } else {
            Err(refused("was told not to let the device in"))
        }
    }

    async fn cancel(&self) {
        self.lock().clear();
        self.poke();
    }
}

#[cfg(test)]
#[path = "agent_test.rs"]
mod tests;
