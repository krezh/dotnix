use super::super::agent::{self, Agent, Asked};
use super::super::bluez;
use super::super::runtime::Request;
use super::super::state::State;
use super::signals;
use super::world::World;
use crate::features::Feed;
use crate::profile;
use crate::supervisor::Ended;
use crate::sync::lock;
use futures::channel::mpsc::{UnboundedReceiver, UnboundedSender};
use futures::{StreamExt, stream};
use std::collections::HashSet;
use std::sync::{Arc, Mutex};
use tracing::{debug, info, warn};
use zbus::{Connection, Message, block_on};

enum Event {
    Bus(zbus::Result<Message>),
    Request(Request),
}

pub(in crate::features::bluetooth) fn run(
    feed: &Feed<State>,
    requests: &Mutex<UnboundedReceiver<Request>>,
    sender: &UnboundedSender<Request>,
) -> Ended {
    let mut requests = lock(requests);
    block_on(async {
        let (connection, listening) = match (Connection::system().await, Connection::system().await)
        {
            (Ok(connection), Ok(listening)) => (connection, listening),
            (Err(error), _) | (_, Err(error)) => {
                return Ended::Failed(format!("cannot connect to the system bus: {error}"));
            }
        };
        let asked = Arc::new(Mutex::new(Asked::default()));
        let visible = Arc::new(Mutex::new(false));
        let trusted = Arc::new(Mutex::new(HashSet::new()));
        let agent = Agent {
            asked: asked.clone(),
            poke: Mutex::new(sender.clone()),
            visible: visible.clone(),
            trusted: trusted.clone(),
        };
        if let Err(error) = connection.object_server().at(agent::PATH, agent).await {
            return Ended::Failed(format!("cannot serve the pairing agent: {error}"));
        }
        let (signals, owner) = match signals::listen_all(&listening).await {
            Ok(streams) => streams,
            Err(error) => return Ended::Failed(format!("cannot follow BlueZ: {error}")),
        };
        let mut world = World::default();
        world.reload(&connection).await;
        if !profile::preview() {
            match bluez::register_agent(&connection, agent::PATH).await {
                Ok(()) => info!("pairing through island"),
                Err(error) => warn!("cannot become BlueZ's pairing agent: {error}"),
            }
        }
        world.build(&asked, &visible, &trusted);
        if !feed.publish(world.state.clone()) {
            return Ended::Unwanted;
        }
        let bus = stream::select(signals, owner).map(Event::Bus);
        let mut events = stream::select(bus, (&mut *requests).map(Event::Request));
        while let Some(event) = events.next().await {
            let changed = match event {
                Event::Bus(Ok(message)) => world.changed(&connection, &asked, message).await,
                Event::Bus(Err(error)) => {
                    debug!("cannot read a BlueZ signal: {error}");
                    false
                }
                Event::Request(request) => {
                    world.handle(&connection, sender, &asked, request).await;
                    true
                }
            };
            if !changed {
                continue;
            }
            let before = world.state.clone();
            world.build(&asked, &visible, &trusted);
            if world.state != before && !feed.publish(world.state.clone()) {
                return Ended::Unwanted;
            }
        }
        Ended::Unwanted
    })
}
