//! Hears the compositor say nothing was touched for as long as each step waits, which an app
//! showing a video holds back, and the first touch while the screens are off, which nothing does.

use std::{
    os::fd::AsFd,
    sync::mpsc::{self, Receiver, Sender, TryRecvError},
    time::Duration,
};

use tracing::info;
use wayland_client::{
    Connection, Dispatch, Proxy, QueueHandle, delegate_noop,
    globals::{GlobalListContents, registry_queue_init},
    protocol::{wl_registry::WlRegistry, wl_seat::WlSeat},
};
use wayland_protocols::ext::idle_notify::v1::client::{
    ext_idle_notification_v1::{self, ExtIdleNotificationV1},
    ext_idle_notifier_v1::ExtIdleNotifierV1,
};

use super::{plan::Heard, step::Step};
use crate::{
    supervisor::{self, Ended},
    wake::{self, Waker, Woken},
};

pub enum Order {
    /// Wait for each step afresh, from now.
    Arm(Vec<(Step, Duration)>),
    Disarm,
    WatchTouch,
    StopTouch,
}

const INPUT_SINCE: u32 = 2;

#[derive(Clone, Copy)]
enum Kind {
    Step(Step),
    Touch,
}

struct Watch {
    heard: Sender<Heard>,
    hears_touch: bool,
}

impl Dispatch<WlRegistry, GlobalListContents> for Watch {
    fn event(
        _: &mut Self,
        _: &WlRegistry,
        _: <WlRegistry as Proxy>::Event,
        _: &GlobalListContents,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

delegate_noop!(Watch: ignore WlSeat);
delegate_noop!(Watch: ExtIdleNotifierV1);

impl Dispatch<ExtIdleNotificationV1, Kind> for Watch {
    fn event(
        watch: &mut Self,
        _: &ExtIdleNotificationV1,
        event: ext_idle_notification_v1::Event,
        kind: &Kind,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        let heard = match (event, *kind) {
            (ext_idle_notification_v1::Event::Idled, Kind::Step(step)) => Heard::Idled(step),
            (ext_idle_notification_v1::Event::Resumed, Kind::Step(step)) if !watch.hears_touch => {
                Heard::Resumed(step)
            }
            (ext_idle_notification_v1::Event::Resumed, Kind::Touch) => Heard::Touched,
            _ => return,
        };
        let _ = watch.heard.send(heard);
    }
}

/// What the watch is asked to wait for, kept across reconnecting.
#[derive(Default)]
struct Asked {
    steps: Option<Vec<(Step, Duration)>>,
    touch: bool,
}

struct Notifier {
    notifier: ExtIdleNotifierV1,
    seat: WlSeat,
    queue: QueueHandle<Watch>,
    timers: Vec<ExtIdleNotificationV1>,
    touch: Option<ExtIdleNotificationV1>,
}

impl Notifier {
    fn arm(&mut self, steps: &[(Step, Duration)]) {
        self.disarm();
        for (step, after) in steps {
            let millis = u32::try_from(after.as_millis()).unwrap_or(u32::MAX);
            let timer = self.notifier.get_idle_notification(
                millis,
                &self.seat,
                &self.queue,
                Kind::Step(*step),
            );
            self.timers.push(timer);
        }
    }

    fn disarm(&mut self) {
        for timer in self.timers.drain(..) {
            timer.destroy();
        }
    }

    /// Idle at once, so the next touch is heard as it comes back.
    fn watch_touch(&mut self) {
        if self.touch.is_some() {
            return;
        }
        let touch = if self.notifier.version() >= INPUT_SINCE {
            self.notifier
                .get_input_idle_notification(1, &self.seat, &self.queue, Kind::Touch)
        } else {
            self.notifier
                .get_idle_notification(1, &self.seat, &self.queue, Kind::Touch)
        };
        self.touch = Some(touch);
    }

    fn stop_touch(&mut self) {
        if let Some(touch) = self.touch.take() {
            touch.destroy();
        }
    }
}

fn watch(
    orders: &Receiver<Order>,
    wake: &Woken,
    heard: &Sender<Heard>,
    asked: &mut Asked,
) -> Result<Ended, String> {
    let connection = Connection::connect_to_env()
        .map_err(|error| format!("cannot connect to Wayland: {error}"))?;
    let (globals, mut queue) =
        registry_queue_init::<Watch>(&connection).map_err(|error| error.to_string())?;
    let handle = queue.handle();
    let notifier: ExtIdleNotifierV1 = globals
        .bind(&handle, 1..=2, ())
        .map_err(|_| "the compositor cannot say when the session is idle".to_owned())?;
    let seat: WlSeat = globals
        .bind(&handle, 1..=7, ())
        .map_err(|_| "the compositor has no seat".to_owned())?;
    let mut notifier = Notifier {
        notifier,
        seat,
        queue: handle,
        timers: Vec::new(),
        touch: None,
    };
    if let Some(steps) = &asked.steps {
        notifier.arm(steps);
    }
    if asked.touch {
        notifier.watch_touch();
    }
    info!("minding the session going idle");
    let mut watching = Watch {
        heard: heard.clone(),
        hears_touch: notifier.notifier.version() >= INPUT_SINCE,
    };
    loop {
        queue
            .dispatch_pending(&mut watching)
            .map_err(|error| error.to_string())?;
        loop {
            match orders.try_recv() {
                Ok(Order::Arm(steps)) => {
                    notifier.arm(&steps);
                    asked.steps = Some(steps);
                }
                Ok(Order::Disarm) => {
                    notifier.disarm();
                    asked.steps = None;
                }
                Ok(Order::WatchTouch) => {
                    notifier.watch_touch();
                    asked.touch = true;
                }
                Ok(Order::StopTouch) => {
                    notifier.stop_touch();
                    asked.touch = false;
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => return Ok(Ended::Unwanted),
            }
        }
        connection.flush().map_err(|error| error.to_string())?;
        let Some(guard) = queue.prepare_read() else {
            continue;
        };
        if wake::wait(guard, wake.as_fd(), None)? {
            wake.drain();
        }
    }
}

pub struct Watcher {
    orders: Sender<Order>,
    waker: Waker,
}

impl Watcher {
    pub fn order(&self, order: Order) {
        let _ = self.orders.send(order);
        self.waker.wake();
    }
}

pub fn start(heard: Sender<Heard>) -> Result<Watcher, String> {
    let (waker, woken) = wake::pair().map_err(|error| error.to_string())?;
    let (orders, received) = mpsc::channel();
    let mut asked = Asked::default();
    supervisor::supervise("idle-watch", move || {
        watch(&received, &woken, &heard, &mut asked).unwrap_or_else(Ended::Failed)
    })
    .map_err(|error| format!("cannot mind the session going idle: {error}"))?;
    Ok(Watcher { orders, waker })
}
