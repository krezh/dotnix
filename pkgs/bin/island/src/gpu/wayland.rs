//! What every loop drawing on Wayland surfaces shares: hearing scales and frames shown, naming
//! keys, and sleeping until there is something to do.

#![forbid(unsafe_code)]

use std::{
    os::fd::{AsFd, OwnedFd},
    pin::Pin,
    sync::Arc,
    task::{Context, Poll, Wake},
    time::{Duration, Instant},
};

use futures::Stream;
use rustix::event::{EventfdFlags, PollFd, PollFlags, eventfd};
use smithay_client_toolkit::{
    output::OutputInfo,
    seat::keyboard::{KeyEvent, Keysym, Modifiers, RepeatInfo},
};
use wayland_client::{
    Connection, Dispatch, EventQueue, Proxy, QueueHandle, delegate_noop, protocol::wl_surface,
};
use wayland_protocols::wp::{
    cursor_shape::v1::client::{
        wp_cursor_shape_device_v1::WpCursorShapeDeviceV1,
        wp_cursor_shape_manager_v1::WpCursorShapeManagerV1,
    },
    fractional_scale::v1::client::{
        wp_fractional_scale_manager_v1::WpFractionalScaleManagerV1,
        wp_fractional_scale_v1::{self, WpFractionalScaleV1},
    },
    presentation_time::client::{
        wp_presentation::{self, WpPresentation},
        wp_presentation_feedback::{self, WpPresentationFeedback},
    },
    viewporter::client::{wp_viewport::WpViewport, wp_viewporter::WpViewporter},
};

use super::beat::Shown;
use crate::{key::Key, secret::wipe};

/// The compositor gives a scale in these parts of one.
const FRACTION: f32 = 120.0;

/// Wakes a loop sleeping in [`wait`].
pub struct Woken(OwnedFd);

impl Woken {
    pub fn new() -> Result<Self, String> {
        eventfd(0, EventfdFlags::NONBLOCK | EventfdFlags::CLOEXEC)
            .map(Self)
            .map_err(|_| "cannot make an eventfd".to_owned())
    }

    /// What [`wait`] sleeps on.
    pub fn fd(&self) -> Result<OwnedFd, String> {
        self.0.try_clone().map_err(|error| error.to_string())
    }
}

impl Wake for Woken {
    fn wake(self: Arc<Self>) {
        self.wake_by_ref();
    }

    fn wake_by_ref(self: &Arc<Self>) {
        let one = 1_u64.to_ne_bytes();
        // Full only if it is already waking the loop.
        let _ = rustix::io::retry_on_intr(|| rustix::io::write(&self.0, &one));
    }
}

/// The scales the compositor would like each surface drawn at, and when it showed each surface's
/// frames, as they arrive.
#[derive(Default)]
pub struct Scales {
    pub scales: Vec<(wl_surface::WlSurface, f32)>,
    pub shown: Vec<(wl_surface::WlSurface, Shown)>,
    pub clock: Option<u32>,
}

impl Dispatch<WpFractionalScaleV1, wl_surface::WlSurface> for Scales {
    fn event(
        state: &mut Self,
        _: &WpFractionalScaleV1,
        event: wp_fractional_scale_v1::Event,
        surface: &wl_surface::WlSurface,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let wp_fractional_scale_v1::Event::PreferredScale { scale } = event {
            state
                .scales
                .push((surface.clone(), scale as f32 / FRACTION));
        }
    }
}

impl Dispatch<WpPresentation, ()> for Scales {
    fn event(
        state: &mut Self,
        _: &WpPresentation,
        event: wp_presentation::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let wp_presentation::Event::ClockId { clk_id } = event {
            state.clock = Some(clk_id);
        }
    }
}

impl Dispatch<WpPresentationFeedback, wl_surface::WlSurface> for Scales {
    fn event(
        state: &mut Self,
        _: &WpPresentationFeedback,
        event: wp_presentation_feedback::Event,
        surface: &wl_surface::WlSurface,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let wp_presentation_feedback::Event::Presented {
            tv_sec_hi,
            tv_sec_lo,
            tv_nsec,
            refresh,
            ..
        } = event
        {
            let seconds = (u64::from(tv_sec_hi) << 32) | u64::from(tv_sec_lo);
            tracing::trace!(
                target: "island::frames",
                surface = surface.id().protocol_id(),
                at_ns = seconds * 1_000_000_000 + u64::from(tv_nsec),
                refresh,
                "on screen"
            );
            state.shown.push((
                surface.clone(),
                Shown {
                    at: Duration::new(seconds, tv_nsec),
                    refresh: Duration::from_nanos(refresh.into()),
                },
            ));
        }
    }
}

delegate_noop!(Scales: WpFractionalScaleManagerV1);
delegate_noop!(Scales: WpViewporter);
delegate_noop!(Scales: WpViewport);
delegate_noop!(Scales: WpCursorShapeManagerV1);
delegate_noop!(Scales: WpCursorShapeDeviceV1);

pub fn named_key(keysym: Keysym) -> Option<&'static str> {
    match keysym {
        Keysym::Escape => Some("escape"),
        Keysym::Return | Keysym::KP_Enter => Some("enter"),
        Keysym::BackSpace => Some("backspace"),
        Keysym::Tab | Keysym::ISO_Left_Tab => Some("tab"),
        Keysym::space => Some("space"),
        Keysym::Up => Some("up"),
        Keysym::Down => Some("down"),
        Keysym::Left => Some("left"),
        Keysym::Right => Some("right"),
        Keysym::Delete => Some("delete"),
        Keysym::Home => Some("home"),
        Keysym::End => Some("end"),
        Keysym::Page_Up => Some("pageup"),
        Keysym::Page_Down => Some("pagedown"),
        _ => None,
    }
}

/// A key as features name it.
pub fn key_of(event: &KeyEvent, modifiers: &Modifiers) -> Key {
    let named = named_key(event.keysym);
    let typed = event
        .utf8
        .clone()
        .filter(|text| !text.chars().any(char::is_control));
    let name = named.map(str::to_owned).unwrap_or_else(|| {
        event
            .keysym
            .key_char()
            .map(|letter| letter.to_lowercase().to_string())
            .or_else(|| typed.clone())
            .unwrap_or_default()
    });
    Key {
        name,
        typed,
        control: modifiers.ctrl,
        shift: modifiers.shift,
        alt: modifiers.alt,
    }
}

/// Wipes the text of a key event once it is read, as it may be part of a password.
pub fn wipe_event(event: &mut KeyEvent) {
    if let Some(mut text) = event.utf8.take() {
        wipe(&mut text);
    }
}

/// How long a key is held before it repeats, and how often then, before the compositor says.
pub const KEY_PACE: (Duration, Duration) = (Duration::from_millis(400), Duration::from_millis(33));

/// The same as the compositor says it, if keys repeat at all.
pub fn key_pace(info: RepeatInfo) -> Option<(Duration, Duration)> {
    match info {
        RepeatInfo::Repeat { rate, delay } => Some((
            Duration::from_millis(u64::from(delay)),
            Duration::from_secs(1) / rate.get(),
        )),
        RepeatInfo::Disable => None,
    }
}

/// How often it shows a frame, in thousandths of a hertz.
pub fn refresh_rate(info: &OutputInfo) -> Option<i32> {
    info.modes
        .iter()
        .find(|mode| mode.current)
        .map(|mode| mode.refresh_rate)
}

fn drained(fd: &OwnedFd) {
    let mut count = [0_u8; 8];
    // Nothing to read is the same as having read it.
    let _ = rustix::io::retry_on_intr(|| rustix::io::read(fd, &mut count));
}

/// Sleeps until `wake` is woken or `until` comes.
pub fn doze(wake: &OwnedFd, until: Instant) {
    let mut fds = [PollFd::new(wake, PollFlags::IN)];
    let _ = crate::time::poll_until(&mut fds, until);
    drained(wake);
}

pub fn drain<T>(
    stream: &mut (impl Stream<Item = T> + Unpin),
    cx: &mut Context<'_>,
    mut each: impl FnMut(T),
) {
    while let Poll::Ready(Some(item)) = Pin::new(&mut *stream).poll_next(cx) {
        each(item);
    }
}

fn flush(conn: &Connection) -> Result<bool, String> {
    match conn.flush() {
        Ok(()) => Ok(false),
        Err(wayland_client::backend::WaylandError::Io(error))
            if error.kind() == std::io::ErrorKind::WouldBlock =>
        {
            Ok(true)
        }
        Err(error) => Err(format!("the Wayland connection failed: {error}")),
    }
}

/// Sleeps until there is something to do. Dispatching one queue moves what has been read for the
/// others into them, where the socket no longer shows it, so both are emptied first: a read made
/// by the graphics driver would otherwise leave an event waiting through the sleep.
pub fn wait<App>(
    queues: (&mut EventQueue<App>, &mut App),
    scales: (&mut EventQueue<Scales>, &mut Scales),
    conn: &Connection,
    wake: &OwnedFd,
    until: Option<Instant>,
) -> Result<(), String> {
    wait_with(queues, scales, conn, wake, until, |_| Ok(()), || Ok(()))
}

pub fn wait_with<App>(
    (queue, app): (&mut EventQueue<App>, &mut App),
    (scale_queue, scales): (&mut EventQueue<Scales>, &mut Scales),
    conn: &Connection,
    wake: &OwnedFd,
    until: Option<Instant>,
    before_poll: impl FnOnce(bool) -> Result<(), String>,
    after_poll: impl FnOnce() -> Result<(), String>,
) -> Result<(), String> {
    let lost = |error: &dyn std::fmt::Display| format!("the Wayland connection failed: {error}");
    let want_write = flush(conn)?;
    let caught = scale_queue
        .dispatch_pending(scales)
        .map_err(|error| lost(&error))?
        + queue.dispatch_pending(app).map_err(|error| lost(&error))?;
    if caught > 0 {
        return Ok(());
    }
    let Some(read) = queue.prepare_read() else {
        return Ok(());
    };
    let woken = crate::wake::wait_with(
        read,
        wake.as_fd(),
        until,
        want_write,
        || before_poll(!want_write),
        after_poll,
    )?;
    if want_write {
        let _ = flush(conn)?;
    }
    if woken {
        drained(wake);
    }
    Ok(())
}

#[cfg(test)]
#[path = "wayland_test.rs"]
mod tests;
