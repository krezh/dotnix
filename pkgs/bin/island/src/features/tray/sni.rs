//! island serves the StatusNotifierWatcher when no other app does.

use std::{
    collections::{HashMap, VecDeque},
    fs,
    hash::{DefaultHasher, Hash, Hasher},
    sync::{
        Arc, Mutex,
        mpsc::{self, Receiver, Sender},
    },
};

use futures::channel::oneshot;
use serde::de::DeserializeOwned;
use zbus::{
    Connection, MatchRule, OwnedObjectPath, OwnedVariant, Proxy, Variant, as_variant, block_on,
    fdo::DBusProxy,
    interface,
    message::{Header, Type},
    object_server::SignalEmitter,
};

use tracing::{debug, info, warn};

use super::{pins, raster, settings::Settings};
use crate::{
    dbus::{claim_shared, follow, session_with_timeout, uncached},
    features::{Current, Feed},
    icons,
    menu::MenuNode,
    supervisor::Ended,
    sync::lock,
};

const WATCHER: &str = "org.kde.StatusNotifierWatcher";
const WATCHER_PATH: &str = "/StatusNotifierWatcher";
const ITEM: &str = "org.kde.StatusNotifierItem";
const MENU: &str = "com.canonical.dbusmenu";
const DEFAULT_PATH: &str = "/StatusNotifierItem";

pub use crate::components::icon::Picture as TrayIcon;

/// An item's `ToolTip`: icon name, icon pixmaps, title and description.
type ToolTip = (String, Vec<(i32, i32, Vec<u8>)>, String, String);

#[derive(Clone, PartialEq)]
pub struct TrayItem {
    pub key: String,
    /// What it is pinned and hidden by: its SNI Id, or its title when it has none. Unlike the
    /// key, the same each time the app runs.
    pub id: String,
    pub title: String,
    pub icon: Option<TrayIcon>,
    pub has_menu: bool,
    pub item_is_menu: bool,
    pub attention: bool,
    /// Stays in the bar rather than folding away.
    pub pinned: bool,
}

pub enum Command {
    Activate(String),
    Secondary(String),
    /// Asks an item without a menu of its own to show one itself, at a position on screen.
    ContextMenu(String, i32, i32),
    /// Its menu, with island's own row to pin or unpin it after the app's own.
    Menu(String, oneshot::Sender<Option<MenuNode>>),
    Click(String, i32),
    /// Pins it to the bar, or unpins it.
    Pin(String),
}

/// The id of island's own row in an item's menu, which pins or unpins it. The app's own ids are
/// never negative.
pub const PIN_ROW: i32 = -1;

enum Msg {
    Registered(String, Option<String>),
    Changed(String, String),
    Gone(String),
    Command(Command),
    /// The settings changed, so what is shown may have.
    Reloaded,
    /// The icon theme changed.
    Icons,
    /// The tray is no longer shown.
    Stop,
}

/// Stops the worker once dropped, as those listening to the bus hold on to its channel too.
struct Stop(Sender<Msg>);

impl Drop for Stop {
    fn drop(&mut self) {
        let _ = self.0.send(Msg::Stop);
    }
}

#[derive(Clone)]
pub struct Client {
    sender: Sender<Msg>,
    settings: Current<Settings>,
    _stop: Arc<Stop>,
}

impl Client {
    pub fn reload(&self, settings: Option<&toml::Value>) {
        self.settings.set(settings);
        let _ = self.sender.send(Msg::Reloaded);
    }

    pub fn reload_icons(&self) {
        let _ = self.sender.send(Msg::Icons);
    }

    pub fn send(&self, command: Command) {
        let _ = self.sender.send(Msg::Command(command));
    }
}

struct Watcher {
    items: Arc<Mutex<Vec<String>>>,
    sender: Mutex<Sender<Msg>>,
}

#[interface(name = "org.kde.StatusNotifierWatcher")]
impl Watcher {
    async fn register_status_notifier_item(
        &self,
        service: String,
        #[zbus(header)] header: Header<'_>,
        #[zbus(signal_emitter)] emitter: SignalEmitter<'_>,
    ) {
        let sender = header.sender().map(ToString::to_string);
        let key = item_key(&service, sender.as_deref());
        {
            let mut items = lock(&self.items);
            if !items.contains(&key) {
                items.push(key.clone());
            }
        }
        let _ = lock(&self.sender).send(Msg::Registered(service, sender));
        let _ = Self::status_notifier_item_registered(&emitter, &key).await;
    }

    fn register_status_notifier_host(&self, _service: String) {}

    #[zbus(property)]
    fn registered_status_notifier_items(&self) -> Vec<String> {
        lock(&self.items).clone()
    }

    #[zbus(property)]
    fn is_status_notifier_host_registered(&self) -> bool {
        true
    }

    #[zbus(property)]
    fn protocol_version(&self) -> i32 {
        0
    }

    #[zbus(signal)]
    async fn status_notifier_item_registered(
        emitter: &SignalEmitter<'_>,
        service: &str,
    ) -> zbus::Result<()>;

    #[zbus(signal)]
    async fn status_notifier_item_unregistered(
        emitter: &SignalEmitter<'_>,
        service: &str,
    ) -> zbus::Result<()>;

    #[zbus(signal)]
    async fn status_notifier_host_registered(emitter: &SignalEmitter<'_>) -> zbus::Result<()>;
}

fn split(service: &str, sender: Option<&str>) -> (String, String) {
    if service.starts_with('/') {
        return (sender.unwrap_or_default().to_owned(), service.to_owned());
    }
    match service.find('/') {
        Some(index) => (service[..index].to_owned(), service[index..].to_owned()),
        None => (service.to_owned(), DEFAULT_PATH.to_owned()),
    }
}

fn item_key(service: &str, sender: Option<&str>) -> String {
    let (bus, path) = split(service, sender);
    format!("{bus}{path}")
}

struct Entry {
    bus: String,
    owner: String,
    path: String,
    menu: Option<OwnedObjectPath>,
    item: TrayItem,
    icon_source: Option<u64>,
    /// Kept while hidden, so the item can show again when its status changes.
    passive: bool,
}

fn source_key(source: &impl Hash) -> u64 {
    let mut hasher = DefaultHasher::new();
    source.hash(&mut hasher);
    hasher.finish()
}

/// What the tray shows: every item that is neither passive nor `hidden`, each knowing whether it
/// is among the `pins`.
fn visible(entries: &[Entry], pins: &[String], hidden: &Settings) -> Vec<TrayItem> {
    entries
        .iter()
        .filter(|entry| !entry.passive && !hidden.hides(&entry.item.id, &entry.item.title))
        .map(|entry| TrayItem {
            pinned: pins.contains(&entry.item.id),
            ..entry.item.clone()
        })
        .collect()
}

/// `menu` with island's own row after the app's, which pins the item or unpins it.
fn with_pin_row(mut menu: MenuNode, pinned: bool) -> MenuNode {
    let row = |id: i32, label: &str, separator: bool| MenuNode {
        id,
        label: label.to_owned(),
        enabled: true,
        separator,
        toggle: None,
        children: Vec::new(),
    };
    if !menu.children.is_empty() {
        menu.children.push(row(PIN_ROW - 1, "", true));
    }
    let label = if pinned {
        "Unpin from bar"
    } else {
        "Pin to bar"
    };
    menu.children.push(row(PIN_ROW, label, false));
    menu
}

async fn property<T: DeserializeOwned + zbus::Type>(proxy: &Proxy<'_>, name: &str) -> Option<T> {
    proxy.get_property::<T>(name).await.ok()
}

async fn first<T: DeserializeOwned + zbus::Type>(proxy: &Proxy<'_>, names: &[&str]) -> Option<T> {
    for name in names {
        if let Some(value) = property(proxy, name).await {
            return Some(value);
        }
    }
    None
}

/// Read straight from the reply: `get_property` decodes into a generic `Variant` first, which
/// holds each pixel byte as its own value, so a few large icons briefly cost hundreds of MB.
async fn pixmaps(proxy: &Proxy<'_>, names: &[&str]) -> Option<Vec<(i32, i32, Vec<u8>)>> {
    for name in names {
        let Ok(reply) = proxy
            .connection()
            .call_method(
                Some(proxy.destination().clone()),
                proxy.path().clone(),
                Some("org.freedesktop.DBus.Properties"),
                "Get",
                &(proxy.interface().as_str(), *name),
            )
            .await
        else {
            continue;
        };
        let body = reply.body();
        if let Ok(pixmaps) =
            body.deserialize::<as_variant::Deserialize<'_, Vec<(i32, i32, Vec<u8>)>>>()
        {
            return Some(pixmaps.0);
        }
    }
    None
}

async fn load(
    connection: &Connection,
    bus: &str,
    path: &str,
    key: String,
    previous: Option<&Entry>,
) -> Result<Entry, String> {
    let proxy = uncached(connection, bus.to_owned(), path.to_owned(), ITEM)
        .await
        .map_err(|error| error.to_string())?;
    let status: String = proxy
        .get_property("Status")
        .await
        .map_err(|error| format!("cannot read its status: {error}"))?;
    let owner = match previous {
        Some(previous) => previous.owner.clone(),
        None => async {
            DBusProxy::new(connection)
                .await
                .ok()?
                .get_name_owner(bus.try_into().ok()?)
                .await
                .ok()
        }
        .await
        .map_or_else(|| bus.to_owned(), |owner| owner.to_string()),
    };
    if status == "Passive" {
        return Ok(Entry {
            bus: bus.to_owned(),
            owner,
            path: path.to_owned(),
            menu: None,
            item: TrayItem {
                key,
                id: String::new(),
                title: String::new(),
                icon: None,
                has_menu: false,
                item_is_menu: false,
                attention: false,
                pinned: false,
            },
            icon_source: None,
            passive: true,
        });
    }
    let id: String = property(&proxy, "Id").await.unwrap_or_default();
    // Electron leaves Title empty and names the item only in its tooltip; Id is a last resort,
    // as it is often internal (`vesktop_status_icon_1`).
    let title = match property::<String>(&proxy, "Title")
        .await
        .filter(|title| !title.is_empty())
    {
        Some(title) => title,
        None => match property::<ToolTip>(&proxy, "ToolTip")
            .await
            .map(|(_, _, title, _)| title)
            .filter(|title| !title.is_empty())
        {
            Some(title) => title,
            None => id.clone(),
        },
    };
    let id = if id.is_empty() { title.clone() } else { id };
    let theme_path: String = property(&proxy, "IconThemePath").await.unwrap_or_default();
    let name_key = if status == "NeedsAttention" {
        "AttentionIconName"
    } else {
        "IconName"
    };
    let pixmap_key = if status == "NeedsAttention" {
        "AttentionIconPixmap"
    } else {
        "IconPixmap"
    };
    let kept = |source: Option<u64>| {
        previous
            .filter(|previous| source.is_some() && previous.icon_source == source)
            .and_then(|previous| previous.item.icon.clone())
    };
    let (icon, icon_source) = match first::<String>(&proxy, &[name_key, "IconName"])
        .await
        .and_then(|name| icons::lookup_in(&theme_path, &name))
    {
        Some(file) if icons::is_svg(&file) => (Some(TrayIcon::File(file)), None),
        Some(file) => {
            let source = fs::metadata(&file)
                .ok()
                .map(|metadata| source_key(&(&file, metadata.len(), metadata.modified().ok())));
            (kept(source).or_else(|| raster::file(&file)), source)
        }
        None => (None, None),
    };
    let (icon, icon_source) = match icon {
        Some(icon) => (Some(icon), icon_source),
        None => match pixmaps(&proxy, &[pixmap_key, "IconPixmap"]).await {
            Some(pixmaps) => {
                let source = Some(source_key(&pixmaps));
                (kept(source).or_else(|| raster::pixmap(pixmaps)), source)
            }
            None => (None, None),
        },
    };
    let menu: Option<OwnedObjectPath> = property(&proxy, "Menu")
        .await
        .filter(|menu: &OwnedObjectPath| menu.as_str() != "/");
    let item_is_menu = property(&proxy, "ItemIsMenu").await.unwrap_or(false);
    Ok(Entry {
        bus: bus.to_owned(),
        owner,
        path: path.to_owned(),
        item: TrayItem {
            key,
            id,
            title,
            icon,
            has_menu: menu.is_some(),
            item_is_menu,
            attention: status == "NeedsAttention",
            pinned: false,
        },
        menu,
        icon_source,
        passive: false,
    })
}

/// One dbusmenu entry, `(ia{sv}av)`, as its children arrive: a structure inside a variant.
fn parse_node(value: &Variant<'_>) -> Option<MenuNode> {
    let Variant::Structure(structure) = value else {
        return None;
    };
    let fields = structure.fields();
    let id = i32::try_from(fields.first()?).ok()?;
    let mut props: HashMap<String, OwnedVariant> = HashMap::new();
    if let Some(Variant::Dict(dict)) = fields.get(1) {
        props = HashMap::<String, OwnedVariant>::try_from(dict.try_clone().ok()?).ok()?;
    }
    let children: Vec<&Variant<'_>> = match fields.get(2) {
        Some(Variant::Array(array)) => array.iter().collect(),
        _ => Vec::new(),
    };
    menu_node(id, &props, &children)
}

fn menu_node(
    id: i32,
    props: &HashMap<String, OwnedVariant>,
    children: &[&Variant<'_>],
) -> Option<MenuNode> {
    let text = |key: &str| {
        props
            .get(key)
            .and_then(|value| String::try_from(value.try_clone().ok()?).ok())
    };
    let flag = |key: &str| {
        props
            .get(key)
            .and_then(|value| bool::try_from(&**value).ok())
    };
    if flag("visible") == Some(false) {
        return None;
    }
    let toggle = text("toggle-type")
        .filter(|kind| !kind.is_empty())
        .map(|_| {
            props
                .get("toggle-state")
                .and_then(|value| i32::try_from(&**value).ok())
                == Some(1)
        });
    let children = children
        .iter()
        .filter_map(|child| match child {
            Variant::Variant(inner) => parse_node(inner),
            other => parse_node(other),
        })
        .collect();
    Some(MenuNode {
        id,
        label: text("label")
            .unwrap_or_default()
            .replace("__", "\u{0}")
            .replace('_', "")
            .replace('\u{0}', "_"),
        enabled: flag("enabled").unwrap_or(true),
        separator: text("type").as_deref() == Some("separator"),
        toggle,
        children,
    })
}

fn fetch_menu(connection: &Connection, entry: &Entry) -> Result<MenuNode, String> {
    let path = entry.menu.as_ref().ok_or("the item has no menu")?;
    let proxy = block_on(uncached(
        connection,
        entry.bus.clone(),
        path.to_string(),
        MENU,
    ))
    .map_err(|error| error.to_string())?;
    if let Err(error) = block_on(proxy.call_method("AboutToShow", &(0i32,))) {
        debug!(
            item = entry.item.key,
            "AboutToShow failed, asking for the layout anyway: {error}"
        );
    }
    let reply = block_on(proxy.call_method("GetLayout", &(0i32, -1i32, Vec::<&str>::new())))
        .map_err(|error| format!("GetLayout failed: {error}"))?;
    let body = reply.body();
    let (revision, (id, props, children)): (
        u32,
        (i32, HashMap<String, OwnedVariant>, Vec<OwnedVariant>),
    ) = body
        .deserialize()
        .map_err(|error| format!("cannot read the layout: {error}"))?;
    let children: Vec<&Variant<'_>> = children.iter().map(|child| &**child).collect();
    let root = menu_node(id, &props, &children).ok_or("the menu's root is hidden")?;
    debug!(
        item = entry.item.key,
        revision,
        entries = root.children.len(),
        "tray menu fetched"
    );
    Ok(root)
}

fn click(connection: &Connection, entry: &Entry, id: i32) {
    let Some(path) = entry.menu.as_ref() else {
        return;
    };
    debug!(item = entry.item.key, id, "tray menu entry clicked");
    let sent = block_on(async {
        uncached(connection, entry.bus.clone(), path.to_string(), MENU)
            .await?
            .call_method("Event", &(id, "clicked", Variant::from(0i32), 0u32))
            .await
    });
    if let Err(error) = sent {
        warn!(item = entry.item.key, id, "tray menu click failed: {error}");
    }
}

/// The item may place a window of its own at `x`, `y`.
fn activate(connection: &Connection, entry: &Entry, method: &str, x: i32, y: i32) {
    debug!(item = entry.item.key, method, x, y, "tray item activated");
    let sent = block_on(async {
        uncached(connection, entry.bus.clone(), entry.path.clone(), ITEM)
            .await?
            .call_method(method, &(x, y))
            .await
    });
    if let Err(error) = sent {
        warn!(
            item = entry.item.key,
            method, "tray activation failed: {error}"
        );
    }
}

fn listen(
    connection: &Connection,
    rule: MatchRule<'static>,
    sender: Sender<Msg>,
    map: fn(&zbus::Message) -> Option<Msg>,
) {
    let _ = follow("island-tray-signals", connection, rule, move |message| {
        map(message).is_none_or(|msg| sender.send(msg).is_ok())
    });
}

fn signal_rule(interface: &'static str) -> Option<MatchRule<'static>> {
    MatchRule::builder()
        .msg_type(Type::Signal)
        .interface(interface)
        .build()
        .ok()
}

/// The items registered so far, for a worker that restarts with none loaded.
fn registered(
    connection: &Connection,
    items: &Mutex<Vec<String>>,
    own_watcher: bool,
) -> Vec<String> {
    if own_watcher {
        return lock(items).clone();
    }
    block_on(async {
        uncached(connection, WATCHER, WATCHER_PATH, WATCHER)
            .await?
            .get_property("RegisteredStatusNotifierItems")
            .await
    })
    .unwrap_or_default()
}

fn worker(
    connection: &Connection,
    receiver: &Receiver<Msg>,
    items: &Mutex<Vec<String>>,
    feed: &Feed<Vec<TrayItem>>,
    settings: &Current<Settings>,
    own_watcher: bool,
    restarted: bool,
) -> Ended {
    let mut entries: Vec<Entry> = Vec::new();
    let mut pins = pins::load();
    let shown = |entries: &[Entry], pins: &[String]| visible(entries, pins, &settings.get());
    if restarted {
        for service in registered(connection, items, own_watcher) {
            let (bus, path) = split(&service, None);
            match block_on(load(connection, &bus, &path, format!("{bus}{path}"), None)) {
                Ok(entry) => entries.push(entry),
                Err(error) => warn!(item = service, "cannot read a tray item: {error}"),
            }
        }
    }
    if restarted && !feed.publish(shown(&entries, &pins)) {
        return Ended::Unwanted;
    }
    let emit_unregistered = |key: &str| {
        if !own_watcher {
            return;
        }
        lock(items).retain(|item| item != key);
        let _ = block_on(connection.emit_signal(
            None::<&str>,
            WATCHER_PATH,
            WATCHER,
            "StatusNotifierItemUnregistered",
            &(key,),
        ));
    };
    let mut waiting: VecDeque<Msg> = VecDeque::new();
    while let Some(msg) = waiting.pop_front().or_else(|| receiver.recv().ok()) {
        if let Msg::Changed(owner, path) = &msg {
            waiting.extend(receiver.try_iter());
            waiting.retain(|later| !matches!(later, Msg::Changed(o, p) if o == owner && p == path));
        }
        let changed = match msg {
            Msg::Registered(service, sender) => {
                let (bus, path) = split(&service, sender.as_deref());
                let key = format!("{bus}{path}");
                entries.retain(|entry| entry.item.key != key);
                match block_on(load(connection, &bus, &path, key.clone(), None)) {
                    Ok(entry) => {
                        if entry.passive {
                            debug!(item = key, "tray item added, passive for now");
                        } else {
                            debug!(item = key, title = entry.item.title, "tray item added");
                        }
                        entries.push(entry);
                    }
                    Err(error) => warn!(item = key, "cannot read a tray item: {error}"),
                }
                true
            }
            Msg::Changed(owner, path) => {
                let Some(index) = entries
                    .iter()
                    .position(|entry| entry.owner == owner && entry.path == path)
                else {
                    continue;
                };
                let old = entries.remove(index);
                match block_on(load(
                    connection,
                    &old.bus,
                    &old.path,
                    old.item.key.clone(),
                    Some(&old),
                )) {
                    Ok(entry) => entries.insert(index, entry),
                    Err(error) => {
                        debug!(item = old.item.key, "tray item kept as it was: {error}");
                        entries.insert(index, old);
                    }
                }
                true
            }
            Msg::Gone(name) => {
                let before = entries.len();
                entries.retain(|entry| {
                    let gone = entry.owner == name || entry.bus == name;
                    if gone {
                        debug!(
                            item = entry.item.key,
                            title = entry.item.title,
                            "tray item removed"
                        );
                        emit_unregistered(&entry.item.key);
                    }
                    !gone
                });
                entries.len() != before
            }
            Msg::Stop => {
                // Gives up the watcher's name and ends whatever listens on the connection.
                if let Err(error) = block_on(connection.clone().close()) {
                    debug!("cannot close the tray's connection: {error}");
                }
                return Ended::Unwanted;
            }
            Msg::Reloaded => true,
            Msg::Icons => {
                for entry in &mut entries {
                    let key = entry.item.key.clone();
                    match block_on(load(connection, &entry.bus, &entry.path, key, None)) {
                        Ok(fresh) => *entry = fresh,
                        Err(error) => {
                            debug!(item = entry.item.key, "tray icon kept as it was: {error}")
                        }
                    }
                }
                true
            }
            Msg::Command(command) => {
                let find = |key: &str| entries.iter().find(|entry| entry.item.key == key);
                match command {
                    Command::Activate(key) => {
                        if let Some(entry) = find(&key) {
                            activate(connection, entry, "Activate", 0, 0);
                        }
                    }
                    Command::Secondary(key) => {
                        if let Some(entry) = find(&key) {
                            activate(connection, entry, "SecondaryActivate", 0, 0);
                        }
                    }
                    Command::ContextMenu(key, x, y) => {
                        if let Some(entry) = find(&key) {
                            activate(connection, entry, "ContextMenu", x, y);
                        }
                    }
                    Command::Menu(key, reply) => {
                        let menu = match find(&key) {
                            Some(entry) => fetch_menu(connection, entry)
                                .inspect_err(|error| {
                                    warn!(item = key, "cannot open the tray menu: {error}")
                                })
                                .ok()
                                .map(|menu| with_pin_row(menu, pins.contains(&entry.item.id))),
                            None => {
                                warn!(item = key, "cannot open the tray menu: the item is gone");
                                None
                            }
                        };
                        let _ = reply.send(menu);
                    }
                    Command::Click(key, id) => {
                        if let Some(entry) = find(&key) {
                            click(connection, entry, id);
                        }
                    }
                    Command::Pin(key) => {
                        if let Some(entry) = find(&key) {
                            let id = entry.item.id.clone();
                            let pinned = !pins.contains(&id);
                            debug!(item = key, id, pinned, "tray item pinned");
                            if pinned {
                                pins.push(id.clone());
                            } else {
                                pins.retain(|pin| *pin != id);
                            }
                            pins::save(&id, pinned);
                            if !feed.publish(shown(&entries, &pins)) {
                                return Ended::Unwanted;
                            }
                        }
                    }
                }
                false
            }
        };
        if changed && !feed.publish(shown(&entries, &pins)) {
            return Ended::Unwanted;
        }
    }
    Ended::Unwanted
}

pub fn start(feed: Feed<Vec<TrayItem>>) -> Result<Client, String> {
    let connection = block_on(session_with_timeout())
        .map_err(|error| format!("tray: no session bus: {error}"))?;
    let (sender, receiver) = mpsc::channel();
    let items = Arc::new(Mutex::new(Vec::new()));

    let watcher = Watcher {
        items: items.clone(),
        sender: Mutex::new(sender.clone()),
    };
    block_on(connection.object_server().at(WATCHER_PATH, watcher))
        .map_err(|error| format!("tray: {error}"))?;
    let own_watcher = block_on(claim_shared(&connection, WATCHER)).unwrap_or(false);
    if own_watcher {
        info!("serving the tray watcher");
    } else {
        info!("using another app's tray watcher");
    }
    let host = format!("org.kde.StatusNotifierHost-{}", std::process::id());
    let _ = block_on(connection.request_name(host.as_str()));

    if let Some(rule) = signal_rule(ITEM) {
        listen(&connection, rule, sender.clone(), |message| {
            let header = message.header();
            Some(Msg::Changed(
                header.sender()?.to_string(),
                header.path()?.to_string(),
            ))
        });
    }
    if let Some(rule) = signal_rule("org.freedesktop.DBus") {
        listen(&connection, rule, sender.clone(), |message| {
            if message.header().member()?.as_str() != "NameOwnerChanged" {
                return None;
            }
            let (name, _, new): (String, String, String) = message.body().deserialize().ok()?;
            new.is_empty().then_some(Msg::Gone(name))
        });
    }
    if own_watcher {
        let _ = block_on(connection.emit_signal(
            None::<&str>,
            WATCHER_PATH,
            WATCHER,
            "StatusNotifierHostRegistered",
            &(),
        ));
    } else {
        if let Some(rule) = signal_rule(WATCHER) {
            listen(&connection, rule, sender.clone(), |message| {
                if message.header().member()?.as_str() != "StatusNotifierItemRegistered" {
                    return None;
                }
                let service: String = message.body().deserialize().ok()?;
                Some(Msg::Registered(service, None))
            });
        }
        if let Ok(proxy) = block_on(uncached(&connection, WATCHER, WATCHER_PATH, WATCHER)) {
            let _ = block_on(proxy.call_method("RegisterStatusNotifierHost", &(host.as_str(),)));
            let existing: Vec<String> =
                block_on(proxy.get_property("RegisteredStatusNotifierItems")).unwrap_or_default();
            for service in existing {
                let _ = sender.send(Msg::Registered(service, None));
            }
        }
    }

    let settings = feed.current();
    let latest = settings.clone();
    let mut restarted = false;
    feed.supervise(move |feed| {
        let ended = worker(
            &connection,
            &receiver,
            &items,
            feed,
            &latest,
            own_watcher,
            restarted,
        );
        restarted = true;
        ended
    });
    Ok(Client {
        _stop: Arc::new(Stop(sender.clone())),
        sender,
        settings,
    })
}
