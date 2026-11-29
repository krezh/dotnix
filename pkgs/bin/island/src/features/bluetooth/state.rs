//! What the Bluetooth feature knows, as the worker last read it from BlueZ.

#[derive(Clone, Debug, Default, PartialEq)]
pub struct State {
    /// BlueZ answered and has an adapter.
    pub available: bool,
    pub powered: bool,
    pub discovering: bool,
    pub discoverable: bool,
    /// Unix seconds visibility ends, as island set it.
    pub visible_until: Option<i64>,
    pub name: String,
    pub address: String,
    /// Paired ones and ones found nearby, each once.
    pub devices: Vec<Device>,
    pub asking: Option<Asking>,
}

impl State {
    pub fn connected(&self) -> impl Iterator<Item = &Device> {
        self.devices
            .iter()
            .filter(|device| device.connected || device.busy == Some(Busy::Disconnecting))
    }

    pub fn paired_idle(&self) -> impl Iterator<Item = &Device> {
        self.devices.iter().filter(|device| {
            device.paired && !device.connected && device.busy != Some(Busy::Disconnecting)
        })
    }

    pub fn nearby(&self) -> impl Iterator<Item = &Device> {
        self.devices.iter().filter(|device| !device.paired)
    }

    /// The lowest battery of what is connected, for the bar.
    pub fn lowest_battery(&self) -> Option<u8> {
        self.devices
            .iter()
            .filter(|device| device.connected)
            .filter_map(|device| device.battery)
            .min()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Busy {
    Connecting,
    Disconnecting,
    Pairing,
}

impl Busy {
    pub fn label(self) -> &'static str {
        match self {
            Busy::Connecting => "Connecting…",
            Busy::Disconnecting => "Disconnecting…",
            Busy::Pairing => "Pairing…",
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Device {
    /// BlueZ's object path, which requests name it by.
    pub path: String,
    pub name: String,
    /// BlueZ's icon name, such as "audio-headset".
    pub icon: String,
    pub address: String,
    pub paired: bool,
    pub trusted: bool,
    pub connected: bool,
    pub battery: Option<u8>,
    pub rssi: Option<i16>,
    pub busy: Option<Busy>,
    /// Unix seconds it connected, when island saw it.
    pub since: Option<i64>,
    /// What it is used for, such as "Music" or "Input".
    pub service: String,
    pub codec: Option<String>,
}

impl Device {
    /// What it is, from its icon.
    pub fn kind(&self) -> &'static str {
        match self.icon.as_str() {
            "audio-headset" | "audio-headphones" => "Headphones",
            "audio-card" => "Speaker",
            "input-gaming" => "Gamepad",
            "input-keyboard" => "Keyboard",
            "input-mouse" => "Mouse",
            "input-tablet" => "Tablet",
            "phone" => "Phone",
            "computer" => "Computer",
            "video-display" => "Display",
            "printer" => "Printer",
            "multimedia-player" => "Player",
            _ => "Device",
        }
    }
}

/// A device asking island something, through the agent.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Asking {
    pub id: u64,
    pub device: String,
    pub question: Question,
}

/// What a device asks.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Question {
    /// A code to type on the device.
    Type(String),
    /// A code the device shows as well, which pairing waits on being confirmed here.
    Compare(String),
    /// To pair, with no code to compare.
    Pair,
    /// A device not trusted asking to use a service, such as "Input".
    Service(String),
}

impl Question {
    /// Whether it waits for an answer here, rather than only showing something.
    pub fn waits(&self) -> bool {
        !matches!(self, Question::Type(_))
    }

    pub fn code(&self) -> Option<&str> {
        match self {
            Question::Type(code) | Question::Compare(code) => Some(code),
            Question::Pair | Question::Service(_) => None,
        }
    }
}
