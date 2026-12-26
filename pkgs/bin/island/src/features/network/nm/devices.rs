use super::super::state::{AccessPoint, Activity};
use super::bus::{
    ACCESS_POINT, ACTIVE, DEVICE, NM, NM_PATH, PROPERTIES, Properties, WIRELESS, get, owned, root,
    ssid,
};
use super::connection::activity_of;
use super::wifi::security;
use crate::dbus::uncached;
use std::collections::HashMap;
use zbus::OwnedVariant as OwnedValue;
use zbus::{Connection, OwnedObjectPath};

/// Where NetworkManager's object manager lists everything it exports.
const TREE_PATH: &str = "/org/freedesktop";
const OBJECT_MANAGER: &str = "org.freedesktop.DBus.ObjectManager";
const WIRED: &str = "org.freedesktop.NetworkManager.Device.Wired";
const IP4: &str = "org.freedesktop.NetworkManager.IP4Config";
const IP6: &str = "org.freedesktop.NetworkManager.IP6Config";
const DHCP4: &str = "org.freedesktop.NetworkManager.DHCP4Config";

pub(in crate::features::network) const ETHERNET: u32 = 1;
pub(in crate::features::network) const WIFI: u32 = 2;
const ACTIVATED: u32 = 100;

#[derive(Clone, Debug)]
pub struct Active {
    pub path: OwnedObjectPath,
    pub saved: OwnedObjectPath,
    pub name: String,
    pub activity: Activity,
    pub devices: Vec<OwnedObjectPath>,
    pub ip4: OwnedObjectPath,
}

#[derive(Clone, Debug, Default)]
pub struct Address {
    pub ipv4: Option<String>,
    pub prefix: u32,
    pub gateway: Option<String>,
    pub dns: Vec<String>,
    pub domain: Option<String>,
    pub ipv6: Option<String>,
    /// Unix seconds the DHCP lease runs out.
    pub lease: Option<i64>,
}

#[derive(Clone, Debug)]
pub struct Device {
    pub path: OwnedObjectPath,
    pub interface: String,
    pub kind: u32,
    pub activated: bool,
    pub mtu: u32,
    pub mac: String,
    pub active: OwnedObjectPath,
    pub address: Address,
    pub wireless: Option<WirelessDevice>,
    pub wired: Option<WiredDevice>,
}

#[derive(Clone, Debug)]
pub struct WirelessDevice {
    pub bitrate: u32,
    pub last_scan: i64,
    pub active_ap: OwnedObjectPath,
    pub access_points: Vec<(OwnedObjectPath, AccessPoint)>,
}

#[derive(Clone, Copy, Debug)]
pub struct WiredDevice {
    pub carrier: bool,
    pub speed: u32,
}

#[derive(Clone, Debug, Default)]
pub struct Snapshot {
    pub wireless_enabled: bool,
    /// NetworkManager's own check of the internet: 1 none, 2 a sign-in page, 3 limited, 4 full,
    /// 0 when it does not check.
    pub connectivity: u32,
    pub primary: Option<OwnedObjectPath>,
    pub devices: Vec<Device>,
    pub active: Vec<Active>,
}

pub fn kind_label(kind: u32) -> &'static str {
    match kind {
        1 => "Ethernet",
        2 => "Wi-Fi",
        5 => "Bluetooth",
        13 => "Bridge",
        14 => "Generic",
        16 => "Tunnel",
        22 => "Veth",
        29 => "WireGuard",
        32 => "Loopback",
        _ => "Other",
    }
}

fn is_root(path: &OwnedObjectPath) -> bool {
    path.as_str() == "/"
}

/// Every object NetworkManager exports, by path, with each interface's properties, as one call
/// gives them.
struct Tree(HashMap<String, HashMap<String, Properties>>);

impl Tree {
    async fn read(connection: &Connection) -> zbus::Result<Self> {
        let objects: HashMap<OwnedObjectPath, HashMap<String, Properties>> =
            uncached(connection, NM, TREE_PATH, OBJECT_MANAGER)
                .await?
                .call("GetManagedObjects", &())
                .await?;
        Ok(Self(
            objects
                .into_iter()
                .map(|(path, interfaces)| (path.as_str().to_owned(), interfaces))
                .collect(),
        ))
    }

    fn properties(&self, path: &str, interface: &str) -> Option<&Properties> {
        self.0.get(path)?.get(interface)
    }

    fn get<T: TryFrom<OwnedValue>>(&self, path: &str, interface: &str, name: &str) -> Option<T> {
        owned(self.properties(path, interface)?.get(name))
    }
}

fn access_point(tree: &Tree, path: &str) -> Option<AccessPoint> {
    let get = |name| tree.properties(path, ACCESS_POINT)?.get(name);
    let flags: u32 = owned(get("Flags"))?;
    let wpa: u32 = owned(get("WpaFlags"))?;
    let rsn: u32 = owned(get("RsnFlags"))?;
    Some(AccessPoint {
        ssid: ssid(&owned::<Vec<u8>>(get("Ssid"))?),
        strength: owned(get("Strength"))?,
        frequency: owned(get("Frequency"))?,
        security: security(flags, wpa, rsn),
        saved: false,
        active: false,
        bssid: owned(get("HwAddress")).unwrap_or_default(),
        max_bitrate: owned::<u32>(get("MaxBitrate")).unwrap_or(0) / 1000,
        width: owned(get("Bandwidth")).unwrap_or(0),
    })
}

fn address_of(entry: &HashMap<String, OwnedValue>) -> Option<String> {
    owned(entry.get("address"))
}

fn lease(tree: &Tree, dhcp4: &OwnedObjectPath) -> Option<i64> {
    if is_root(dhcp4) {
        return None;
    }
    let options: Properties = tree.get(dhcp4.as_str(), DHCP4, "Options")?;
    owned::<String>(options.get("expiry"))?.parse().ok()
}

fn address(tree: &Tree, ip4: &OwnedObjectPath, ip6: &OwnedObjectPath) -> Address {
    let mut address = Address::default();
    if !is_root(ip4) {
        let path = ip4.as_str();
        if let Some(entries) = tree.get::<Vec<Properties>>(path, IP4, "AddressData")
            && let Some(first) = entries.first()
        {
            address.ipv4 = address_of(first);
            address.prefix = owned(first.get("prefix")).unwrap_or(0);
        }
        address.gateway = tree
            .get::<String>(path, IP4, "Gateway")
            .filter(|gateway| !gateway.is_empty());
        address.dns = tree
            .get::<Vec<Properties>>(path, IP4, "NameserverData")
            .map(|entries| entries.iter().filter_map(address_of).collect())
            .unwrap_or_default();
        address.domain = tree
            .get::<Vec<String>>(path, IP4, "Domains")
            .and_then(|domains| domains.into_iter().next());
    }
    if !is_root(ip6)
        && let Some(entries) = tree.get::<Vec<Properties>>(ip6.as_str(), IP6, "AddressData")
    {
        address.ipv6 = entries
            .iter()
            .filter_map(address_of)
            .find(|ip| !ip.starts_with("fe80"));
    }
    address
}

/// `None` for one gone since the tree was read.
async fn device(connection: &Connection, tree: &Tree, path: OwnedObjectPath) -> Option<Device> {
    let at = path.as_str();
    let get = |name| tree.properties(at, DEVICE)?.get(name);
    let kind: u32 = owned(get("DeviceType"))?;
    let state: u32 = owned(get("State"))?;
    let wireless = if kind == WIFI {
        // All of them, unlike the property, which leaves out hidden networks.
        let aps: Vec<OwnedObjectPath> = uncached(connection, NM, at.to_owned(), WIRELESS)
            .await
            .ok()?
            .call("GetAllAccessPoints", &())
            .await
            .ok()?;
        let wifi = |name| tree.properties(at, WIRELESS)?.get(name);
        Some(WirelessDevice {
            bitrate: owned::<u32>(wifi("Bitrate")).unwrap_or(0) / 1000,
            last_scan: owned(wifi("LastScan")).unwrap_or(0),
            active_ap: owned(wifi("ActiveAccessPoint"))?,
            access_points: aps
                .into_iter()
                .filter_map(|ap| {
                    let found = access_point(tree, ap.as_str())?;
                    Some((ap, found))
                })
                .collect(),
        })
    } else {
        None
    };
    let wired = (kind == ETHERNET).then(|| WiredDevice {
        carrier: tree.get(at, WIRED, "Carrier").unwrap_or(false),
        speed: tree.get(at, WIRED, "Speed").unwrap_or(0),
    });
    let ip4: OwnedObjectPath = owned(get("Ip4Config"))?;
    let ip6: OwnedObjectPath = owned(get("Ip6Config"))?;
    Some(Device {
        interface: owned(get("Interface"))?,
        kind,
        activated: state == ACTIVATED,
        mtu: owned(get("Mtu")).unwrap_or(0),
        mac: owned(get("HwAddress")).unwrap_or_default(),
        active: owned(get("ActiveConnection"))?,
        address: if state == ACTIVATED {
            let dhcp4: OwnedObjectPath = owned(get("Dhcp4Config")).unwrap_or_else(|| root().into());
            Address {
                lease: lease(tree, &dhcp4),
                ..address(tree, &ip4, &ip6)
            }
        } else {
            Address::default()
        },
        wireless,
        wired,
        path,
    })
}

fn active(tree: &Tree, path: OwnedObjectPath) -> Option<Active> {
    let get = |name| tree.properties(path.as_str(), ACTIVE)?.get(name);
    let state: u32 = owned(get("State"))?;
    Some(Active {
        saved: owned(get("Connection"))?,
        name: owned(get("Id"))?,
        activity: activity_of(state),
        devices: owned(get("Devices")).unwrap_or_default(),
        ip4: owned(get("Ip4Config"))?,
        path,
    })
}

/// Read in two calls and one more per Wi-Fi device, rather than one per property.
pub async fn snapshot(connection: &Connection) -> zbus::Result<Snapshot> {
    let manager: Properties = uncached(connection, NM, NM_PATH, PROPERTIES)
        .await?
        .call("GetAll", &(NM,))
        .await?;
    let tree = Tree::read(connection).await?;
    let get = |name| manager.get(name);
    let property = |name| zbus::Error::Failure(format!("NetworkManager does not say its {name}"));
    let primary: OwnedObjectPath =
        owned(get("PrimaryConnection")).ok_or_else(|| property("PrimaryConnection"))?;
    let devices: Vec<OwnedObjectPath> = owned(get("Devices")).unwrap_or_default();
    let actives: Vec<OwnedObjectPath> = owned(get("ActiveConnections")).unwrap_or_default();
    let mut snapshot = Snapshot {
        wireless_enabled: owned(get("WirelessEnabled"))
            .ok_or_else(|| property("WirelessEnabled"))?,
        // Without its own check NetworkManager still reports a guess from the routes, which says
        // nothing about the internet, so it counts as not known.
        connectivity: if owned(get("ConnectivityCheckEnabled")).unwrap_or(false) {
            owned(get("Connectivity")).unwrap_or(0)
        } else {
            0
        },
        primary: (!is_root(&primary)).then_some(primary),
        ..Snapshot::default()
    };
    for path in devices {
        if let Some(found) = device(connection, &tree, path).await {
            snapshot.devices.push(found);
        }
    }
    snapshot.active = actives
        .into_iter()
        .filter_map(|path| active(&tree, path))
        .collect();
    Ok(snapshot)
}

/// The address an active connection was given, such as a VPN's.
pub async fn active_address(connection: &Connection, ip4: &OwnedObjectPath) -> Option<String> {
    if is_root(ip4) {
        return None;
    }
    let entries =
        get::<Vec<HashMap<String, OwnedValue>>>(connection, ip4.as_str(), IP4, "AddressData")
            .await
            .ok()?;
    entries.first().and_then(address_of)
}
