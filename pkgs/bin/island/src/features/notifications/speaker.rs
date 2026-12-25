//! Plays the chime on the sound server, connected only while it sounds.

use std::{
    sync::mpsc::Receiver,
    time::{Duration, Instant},
};

use libpulse_binding::{
    context::Context,
    mainloop::standard::Mainloop,
    operation::State as Progress,
    proplist::{Proplist, properties},
    sample::{Format, Spec},
    stream::{FlagSet, SeekMode, State, Stream},
    time::MicroSeconds,
};
use tracing::debug;

use super::chime::{RATE, Sound};
use crate::{pulse, supervisor::Ended};

/// One that could not start by then, such as while the sound server was away, is not played.
const LATE: Duration = Duration::from_secs(3);
/// How long starting and ending may take on top of the sound itself.
const SLACK: Duration = Duration::from_secs(3);

pub(super) struct Request {
    pub(super) sound: Sound,
    /// 0 to 1.
    pub(super) volume: f32,
    /// Picked by the user, to hear it, so it plays even right after another.
    pub(super) picked: bool,
    pub(super) at: Instant,
}

/// Notifications that come while one sounds make no sound of their own.
pub(super) fn work(requests: &Receiver<Request>) -> Ended {
    while let Ok(request) = requests.recv() {
        let mut next = Some(request);
        while let Some(request) = next {
            if let Err(error) = play(&request) {
                debug!(
                    sound = request.sound.name(),
                    "cannot play the chime: {error}"
                );
            }
            next = requests.try_iter().filter(|request| request.picked).last();
        }
    }
    Ended::Unwanted
}

fn play(request: &Request) -> Result<(), String> {
    let Some(samples) = request.sound.samples() else {
        return Ok(());
    };
    let bytes: Vec<u8> = samples
        .iter()
        .flat_map(|sample| (sample * request.volume).to_le_bytes())
        .collect();
    let mut mainloop = Mainloop::new().ok_or("no main loop")?;
    let mut context = pulse::connect(&mut mainloop, "island")
        .map_err(|error| format!("cannot connect to the sound server: {error:?}"))?;
    let played = if request.at.elapsed() > LATE {
        Err("the sound server came too late".to_owned())
    } else {
        let length = Duration::from_secs_f64(samples.len() as f64 / f64::from(RATE));
        send(
            &mut mainloop,
            &mut context,
            &bytes,
            Instant::now() + length + SLACK,
        )
    };
    context.disconnect();
    played
}

fn send(
    mainloop: &mut Mainloop,
    context: &mut Context,
    bytes: &[u8],
    until: Instant,
) -> Result<(), String> {
    let spec = Spec {
        format: Format::F32le,
        channels: 1,
        rate: RATE,
    };
    let mut about = Proplist::new().ok_or("no properties")?;
    about
        .set_str(properties::MEDIA_ROLE, "event")
        .map_err(|()| "cannot set the role")?;
    let mut stream = Stream::new_with_proplist(context, "Notification", &spec, None, &mut about)
        .ok_or("no stream")?;
    stream
        .connect_playback(None, None, FlagSet::NOFLAGS, None, None)
        .map_err(|error| format!("{error}"))?;
    loop {
        match stream.get_state() {
            State::Ready => break,
            State::Failed | State::Terminated => return Err("the stream was refused".to_owned()),
            _ => turn(mainloop, until)?,
        }
    }
    stream
        .write_copy(bytes, 0, SeekMode::Relative)
        .map_err(|error| format!("{error}"))?;
    let drained = stream.drain(None);
    while drained.get_state() == Progress::Running {
        if !matches!(stream.get_state(), State::Ready) {
            return Err("the stream ended early".to_owned());
        }
        turn(mainloop, until)?;
    }
    let _ = stream.disconnect();
    Ok(())
}

/// Waits for the server's next answer, no longer than `until`.
fn turn(mainloop: &mut Mainloop, until: Instant) -> Result<(), String> {
    let left = until.saturating_duration_since(Instant::now());
    if left.is_zero() {
        return Err("the sound server did not answer in time".to_owned());
    }
    let wait = MicroSeconds(u64::try_from(left.as_micros()).unwrap_or(0) + 1000);
    mainloop
        .prepare(Some(wait))
        .and_then(|()| mainloop.poll())
        .and_then(|_| mainloop.dispatch())
        .map(drop)
        .map_err(|error| format!("{error:?}"))
}
