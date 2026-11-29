//! Reads the text on the clipboard, for Ctrl+V in a field: asked for through ext-data-control on a
//! Wayland connection of its own, as [`crate::copy`] offers text.

use std::{collections::HashMap, os::fd::AsFd, time::Duration};

use wayland_client::{
    Connection, Dispatch, Proxy, QueueHandle, delegate_noop, event_created_child,
    globals::{GlobalListContents, registry_queue_init},
    protocol::{wl_registry::WlRegistry, wl_seat::WlSeat},
};
use wayland_protocols::ext::data_control::v1::client::{
    ext_data_control_device_v1::{self, ExtDataControlDeviceV1},
    ext_data_control_manager_v1::ExtDataControlManagerV1,
    ext_data_control_offer_v1::{self, ExtDataControlOfferV1},
};

/// Text types, preferred first.
const TEXT: [&str; 5] = [
    "text/plain;charset=utf-8",
    "text/plain",
    "UTF8_STRING",
    "STRING",
    "TEXT",
];
/// Far more than anything typed into a field.
const MOST_BYTES: usize = 1024 * 1024;
/// The app holding the clipboard is given this long to write it.
const READ_WITHIN: Duration = Duration::from_secs(5);

#[derive(Default)]
struct Reading {
    /// The types each offer has, by the offer's id.
    types: HashMap<u32, Vec<String>>,
    /// The clipboard's offer, once the compositor says which it is; `Some(None)` when empty.
    selection: Option<Option<ExtDataControlOfferV1>>,
}

impl Dispatch<WlRegistry, GlobalListContents> for Reading {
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

delegate_noop!(Reading: ignore WlSeat);
delegate_noop!(Reading: ExtDataControlManagerV1);

impl Dispatch<ExtDataControlOfferV1, ()> for Reading {
    fn event(
        reading: &mut Self,
        offer: &ExtDataControlOfferV1,
        event: ext_data_control_offer_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let ext_data_control_offer_v1::Event::Offer { mime_type } = event {
            reading
                .types
                .entry(offer.id().protocol_id())
                .or_default()
                .push(mime_type);
        }
    }
}

impl Dispatch<ExtDataControlDeviceV1, ()> for Reading {
    fn event(
        reading: &mut Self,
        _: &ExtDataControlDeviceV1,
        event: ext_data_control_device_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            ext_data_control_device_v1::Event::Selection { id } => {
                if reading.selection.is_none() {
                    reading.selection = Some(id);
                }
            }
            ext_data_control_device_v1::Event::PrimarySelection { id: Some(offer) } => {
                offer.destroy();
            }
            ext_data_control_device_v1::Event::Finished => {
                if reading.selection.is_none() {
                    reading.selection = Some(None);
                }
            }
            _ => {}
        }
    }

    event_created_child!(Reading, ExtDataControlDeviceV1, [
        ext_data_control_device_v1::EVT_DATA_OFFER_OPCODE => (ExtDataControlOfferV1, ()),
    ]);
}

/// Blocks until the app holding the clipboard has written it, so call it off the island's thread.
pub fn text() -> Result<String, String> {
    let connection = Connection::connect_to_env()
        .map_err(|error| format!("cannot connect to Wayland: {error}"))?;
    let (globals, mut queue) =
        registry_queue_init::<Reading>(&connection).map_err(|error| error.to_string())?;
    let handle = queue.handle();
    let manager: ExtDataControlManagerV1 = globals
        .bind(&handle, 1..=1, ())
        .map_err(|_| "the compositor does not offer ext-data-control".to_owned())?;
    let seat: WlSeat = globals
        .bind(&handle, 1..=7, ())
        .map_err(|_| "the compositor has no seat".to_owned())?;
    let device = manager.get_data_device(&seat, &handle, ());
    let mut reading = Reading::default();
    while reading.selection.is_none() {
        queue
            .blocking_dispatch(&mut reading)
            .map_err(|error| format!("lost the Wayland connection: {error}"))?;
    }
    let Some(Some(offer)) = reading.selection.take() else {
        device.destroy();
        return Err("the clipboard is empty".to_owned());
    };
    let offered = reading
        .types
        .get(&offer.id().protocol_id())
        .cloned()
        .unwrap_or_default();
    let Some(kind) = TEXT
        .iter()
        .find(|kind| offered.iter().any(|offered| offered == *kind))
    else {
        offer.destroy();
        device.destroy();
        return Err("the clipboard holds no text".to_owned());
    };
    let (reader, writer) =
        std::io::pipe().map_err(|error| format!("cannot read the clipboard: {error}"))?;
    offer.receive((*kind).to_owned(), writer.as_fd());
    connection
        .flush()
        .map_err(|error| format!("cannot read the clipboard: {error}"))?;
    // Only the app holding the clipboard may keep the pipe open, so reading ends when it is done.
    drop(writer);
    let read = crate::pipe::read_within(reader, MOST_BYTES, READ_WITHIN);
    offer.destroy();
    device.destroy();
    let _ = connection.flush();
    let bytes = read.map_err(|error| format!("cannot read the clipboard: {error}"))?;
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}
