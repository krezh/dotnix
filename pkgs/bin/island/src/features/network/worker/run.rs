use super::super::nm;
use super::super::runtime::{Probes, Request, Settings};
use super::super::state::State;
use super::world::{Glance, World};
use crate::features::{Current, Feed};
use crate::supervisor::Ended;
use crate::sync::{Watchers, lock};
use futures::channel::mpsc::{UnboundedReceiver, UnboundedSender};
use futures::{FutureExt, StreamExt, stream};
use std::sync::Mutex;
use std::thread;
use std::time::Duration;
use zbus::{Connection, block_on};

/// NetworkManager's changes come in bursts; one read follows each burst.
const SETTLE: Duration = Duration::from_millis(150);

enum Event {
    Network(nm::Change),
    Request(Request),
}

pub(in crate::features::network) fn run(
    feed: &Feed<State>,
    requests: &Mutex<UnboundedReceiver<Request>>,
    sender: &UnboundedSender<Request>,
    watched: &Watchers,
    probes: &Mutex<Probes>,
    settings: &Current<Settings>,
) -> Ended {
    let mut requests = lock(requests);
    let (connection, listening) = match block_on(Connection::system())
        .and_then(|connection| Ok((connection, block_on(Connection::system())?)))
    {
        Ok(connections) => connections,
        Err(error) => return Ended::Failed(format!("cannot connect to the system bus: {error}")),
    };
    let bus = match nm::changes(&listening) {
        Ok(changes) => changes.map(Event::Network),
        Err(error) => return Ended::Failed(format!("cannot follow NetworkManager: {error}")),
    };
    let mut events = stream::select(bus, (&mut *requests).map(Event::Request));
    let mut world = World::default();
    world.refresh(&connection);
    world.usage(true);
    if !feed.publish(world.state.clone()) {
        return Ended::Unwanted;
    }
    world.published = Some(Glance::of(&world.state));
    loop {
        let Some(first) = block_on(events.next()) else {
            return Ended::Unwanted;
        };
        if matches!(first, Event::Network(_)) {
            thread::sleep(SETTLE);
        }
        // Whatever else has arrived meanwhile is handled with it, so a burst means one read.
        let mut batch = vec![first];
        while let Some(Some(more)) = events.next().now_or_never() {
            batch.push(more);
        }
        let (mut changed, mut sample) = (false, false);
        let (mut strength, mut active_strength) = (false, false);
        for event in batch {
            match event {
                Event::Network(nm::Change::Bus(saved)) => {
                    world.dirty |= saved;
                    changed = true;
                }
                Event::Network(nm::Change::Strength(path, value)) => {
                    if let Some(active) = world.set_strength(&path, value) {
                        strength = true;
                        active_strength |= active;
                    }
                }
                Event::Request(Request::Refresh) => changed = true,
                Event::Request(Request::Sample) => sample = true,
                Event::Request(Request::Reloaded) => world.retarget(probes, &settings.get()),
                Event::Request(Request::Watch) => {
                    world.opened(&connection, sender);
                    (changed, sample) = (true, true);
                }
                Event::Request(Request::Count) => {
                    world.sample();
                    world.usage(true);
                }
                Event::Request(request) => {
                    world.handle(&connection, sender, request);
                    changed = true;
                }
            }
        }
        let watching = watched.watching();
        if changed {
            world.refresh(&connection);
        } else if strength && (watching || active_strength) {
            world.rebuild(&connection);
        }
        if sample && watching {
            world.measure_all(&connection, probes, &settings.get());
        }
        let glance = Glance::of(&world.state);
        if (watching || world.published.as_ref() != Some(&glance))
            && !feed.publish(world.state.clone())
        {
            return Ended::Unwanted;
        }
        world.published = Some(glance);
    }
}
