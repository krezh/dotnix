use std::{
    collections::HashMap,
    path::Path,
    sync::mpsc::Receiver,
    time::{Duration, SystemTime},
};

use tracing::{debug, info, trace, warn};
use zbus::{Connection, OwnedVariant, block_on, interface};

use super::{
    Event, State,
    notification::{Action, Expire, Lent, Notification, Signal, claim_id},
};
use crate::{
    activation::Activation,
    components::icon::Picture,
    dbus,
    features::{
        Feed,
        notice::{BODY_MOST, TITLE_MOST, bounded},
    },
    icons, picture,
    supervisor::Ended,
    uri,
};

const NAME: &str = "org.freedesktop.Notifications";
const PATH: &str = "/org/freedesktop/Notifications";
const MOST_ACTIONS: usize = 16;
const IMAGE_MOST: u32 = 144;

struct Server {
    feed: Feed<State, Event>,
}

fn urgency(hints: &HashMap<String, OwnedVariant>) -> u8 {
    hints
        .get("urgency")
        .and_then(|value| u8::try_from(value).ok())
        .unwrap_or(1)
}

fn hint_string(hints: &HashMap<String, OwnedVariant>, key: &str) -> Option<String> {
    hints
        .get(key)
        .and_then(|value| String::try_from(value.clone()).ok())
        .filter(|value| !value.is_empty())
}

fn hint_bool(hints: &HashMap<String, OwnedVariant>, key: &str) -> bool {
    hints
        .get(key)
        .and_then(|value| bool::try_from(value).ok())
        .unwrap_or(false)
}

fn icon_reference(reference: &str) -> Option<Picture> {
    if reference.is_empty() {
        return None;
    }
    if let Some(path) = uri::local_path(reference) {
        return path.exists().then_some(Picture::File(path));
    }
    let path = Path::new(reference);
    if path.is_absolute() {
        return path.exists().then(|| Picture::File(path.to_path_buf()));
    }
    icons::lookup(reference).map(Picture::File)
}

type RawImage = (i32, i32, i32, bool, i32, i32, Vec<u8>);

fn pixels((width, height, stride, alpha, bits, channels, data): RawImage) -> Option<Picture> {
    let (width, height, stride) = (
        usize::try_from(width).ok()?,
        usize::try_from(height).ok()?,
        usize::try_from(stride).ok()?,
    );
    let channels = usize::try_from(channels).ok()?;
    if bits != 8 || width == 0 || height == 0 || channels < 3 || (alpha && channels < 4) {
        return None;
    }
    let row_bytes = width.checked_mul(channels)?;
    let needed = (height - 1).checked_mul(stride)?.checked_add(row_bytes)?;
    if stride < row_bytes || needed > data.len() {
        return None;
    }
    let mut bgra = Vec::with_capacity(width.checked_mul(height)?.checked_mul(4)?);
    for row in 0..height {
        let line = data.get(row * stride..row * stride + width * channels)?;
        for pixel in line.chunks_exact(channels) {
            let opacity = if alpha { pixel[3] } else { u8::MAX };
            bgra.extend_from_slice(&[pixel[2], pixel[1], pixel[0], opacity]);
        }
    }
    let mut buffer = image::RgbaImage::from_raw(width as u32, height as u32, bgra)?;
    if buffer.width().max(buffer.height()) > IMAGE_MOST {
        buffer = picture::fitted(buffer, IMAGE_MOST);
    }
    Some(Picture::pixels(buffer))
}

fn image_hint(hints: &HashMap<String, OwnedVariant>) -> Option<Picture> {
    ["image-data", "image_data", "icon_data"]
        .into_iter()
        .find_map(|key| hints.get(key))
        .and_then(|value| RawImage::try_from(value.clone()).ok())
        .and_then(pixels)
        .or_else(|| {
            ["image-path", "image_path"]
                .into_iter()
                .find_map(|key| hint_string(hints, key))
                .and_then(|reference| icon_reference(&reference))
        })
}

fn app_icon(app_icon: &str, app: &str, hints: &HashMap<String, OwnedVariant>) -> Option<Picture> {
    icon_reference(app_icon)
        .or_else(|| {
            hint_string(hints, "desktop-entry")
                .and_then(|entry| icons::lookup(&entry))
                .map(Picture::File)
        })
        .or_else(|| icons::lookup(&app.to_lowercase().replace(' ', "-")).map(Picture::File))
}

#[interface(name = "org.freedesktop.Notifications")]
impl Server {
    fn get_capabilities(&self) -> Vec<&'static str> {
        vec![
            "actions",
            "action-icons",
            "body",
            "icon-static",
            "persistence",
        ]
    }

    #[zbus(out_args("name", "vendor", "version", "spec_version"))]
    fn get_server_information(&self) -> (&'static str, &'static str, &'static str, &'static str) {
        ("island", "krezh", env!("CARGO_PKG_VERSION"), "1.3")
    }

    #[allow(clippy::too_many_arguments)]
    fn notify(
        &self,
        app_name: String,
        replaces_id: u32,
        app_icon: String,
        summary: String,
        body: String,
        actions: Vec<String>,
        hints: HashMap<String, OwnedVariant>,
        expire_timeout: i32,
    ) -> u32 {
        let app = if app_name.is_empty() {
            hint_string(&hints, "desktop-entry").unwrap_or_else(|| "Notification".to_owned())
        } else {
            app_name
        };
        let id = claim_id(replaces_id, &app);
        let action_icons = hint_bool(&hints, "action-icons");
        let expire = match expire_timeout {
            0 => Expire::Never,
            timeout if timeout > 0 => {
                Expire::After(Duration::from_millis(timeout.unsigned_abs().into()))
            }
            _ => Expire::Default,
        };
        let notification = Notification {
            id,
            icon: self::app_icon(&app_icon, &app, &hints),
            image: image_hint(&hints),
            lead: hint_string(&hints, "x-island-lead").map(|feature| Lent {
                feature,
                mood: hint_string(&hints, "x-island-mood"),
            }),
            transient: hint_bool(&hints, "transient"),
            resident: hint_bool(&hints, "resident"),
            app: bounded(app, TITLE_MOST),
            summary: bounded(summary, TITLE_MOST),
            body: bounded(body, BODY_MOST),
            critical: urgency(&hints) >= 2,
            expire,
            actions: actions
                .as_chunks::<2>()
                .0
                .iter()
                .filter(|[key, _]| key.len() <= TITLE_MOST)
                .take(MOST_ACTIONS)
                .map(|[key, label]| Action {
                    key: key.clone(),
                    label: bounded(label.clone(), TITLE_MOST),
                    icon: action_icons.then(|| icons::lookup(key)).flatten(),
                    opens: None,
                })
                .collect(),
            received: SystemTime::now(),
            posted: None,
        };
        debug!(
            id,
            app = notification.app,
            replaces = replaces_id != 0,
            critical = notification.critical,
            "notification received"
        );
        trace!(
            id,
            summary = notification.summary,
            body = notification.body,
            "notification content"
        );
        // Found here, so drawing its card does not wait for it.
        if let Some(Picture::File(path)) =
            notification.image.as_ref().or(notification.icon.as_ref())
        {
            picture::file_color(path);
        }
        self.feed.send(Event::Show {
            notification,
            silent: hint_bool(&hints, "suppress-sound"),
        });
        id
    }

    fn close_notification(&self, id: u32) {
        debug!(id, "notification closed by its app");
        self.feed.send(Event::Close(id));
    }
}

pub fn serve(feed: &Feed<State, Event>, signals: &Receiver<Signal>) -> Ended {
    let connection = match dbus::serve_shared(PATH, Server { feed: feed.clone() }, NAME) {
        Ok((connection, true)) => {
            info!(name = NAME, "serving notifications");
            connection
        }
        Ok((connection, false)) => {
            warn!(
                name = NAME,
                "another notification daemon owns the name; notifications are off"
            );
            connection
        }
        Err(error) => return Ended::Failed(error),
    };
    let mut activation = None;
    for signal in signals {
        emit(&connection, &mut activation, signal);
    }
    Ended::Unwanted
}

/// Remakes the connection if it broke.
fn activation_token(activation: &mut Option<Activation>) -> Option<String> {
    if activation.is_none() {
        *activation = Activation::connect();
    }
    let token = activation.as_mut()?.token();
    if token.is_none() {
        *activation = None;
    }
    token
}

fn emit(connection: &Connection, activation: &mut Option<Activation>, signal: Signal) {
    let sent = match signal {
        Signal::Closed(id, reason) => {
            debug!(id, ?reason, "notification closed");
            block_on(connection.emit_signal(
                None::<&str>,
                PATH,
                NAME,
                "NotificationClosed",
                &(id, reason as u32),
            ))
        }
        Signal::Action(id, key) => {
            debug!(id, action = key, "notification action invoked");
            if let Some(token) = activation_token(activation)
                && let Err(error) = block_on(connection.emit_signal(
                    None::<&str>,
                    PATH,
                    NAME,
                    "ActivationToken",
                    &(id, token),
                ))
            {
                warn!("cannot emit a notification signal: {error}");
            }
            block_on(connection.emit_signal(None::<&str>, PATH, NAME, "ActionInvoked", &(id, key)))
        }
    };
    if let Err(error) = sent {
        warn!("cannot emit a notification signal: {error}");
    }
}

#[cfg(test)]
#[path = "server_test.rs"]
mod tests;
