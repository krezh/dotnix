use std::{fs, path::PathBuf, rc::Rc};

use serde::{Deserialize, Deserializer, de::Error as _};

use crate::{
    cli,
    features::{
        self, Feature, ai::Ai, audio::Audio, caffeine::Caffeine, clock::Clock,
        controller::Controller, headset::Headset, media::Media, molt::Molt,
        notifications::Notifications, tray::Tray, workspaces::Workspaces, zowie::Zowie,
    },
    lock, logging, paths, screensaver, theme,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Widget(pub &'static str);

impl Widget {
    pub fn parse(name: &str) -> Option<Self> {
        features::widget_names()
            .into_iter()
            .find(|widget| *widget == name)
            .map(Widget)
    }
}

impl<'de> Deserialize<'de> for Widget {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let name = String::deserialize(deserializer)?;
        Widget::parse(&name).ok_or_else(|| {
            D::Error::custom(format!(
                "unknown widget '{name}'; known: {}",
                features::widget_names().join(", ")
            ))
        })
    }
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct Bar {
    /// Left to right.
    pub widgets: Vec<Widget>,
    #[serde(deserialize_with = "number")]
    pub spacing: f32,
    /// Widgets that, wherever they sit side by side, share one surface and open the dashboard.
    pub group: Vec<Widget>,
    /// The feature that shows along the island's bottom rim, and answers scrolling over the bar
    /// where no widget does.
    pub rim: Option<Widget>,
    /// Widgets whose droplets stay over a fullscreen window, which otherwise hides the island.
    pub over_fullscreen: Vec<Widget>,
}

impl Default for Bar {
    fn default() -> Self {
        Self {
            widgets: vec![
                Widget(Tray::NAME),
                Widget(features::disk::Disk::NAME),
                Widget(Molt::NAME),
                Widget(Ai::NAME),
                Widget(Headset::NAME),
                Widget(Zowie::NAME),
                Widget(Controller::NAME),
                Widget(Audio::NAME),
                Widget(Caffeine::NAME),
                Widget(Media::NAME),
                Widget(Clock::NAME),
                Widget(Notifications::NAME),
            ],
            spacing: 4.0,
            group: Vec::new(),
            rim: Some(Widget(Workspaces::NAME)),
            over_fullscreen: Vec::new(),
        }
    }
}

impl Bar {
    /// Left to right.
    pub fn widgets(&self) -> impl Iterator<Item = Widget> + '_ {
        self.widgets.iter().copied()
    }

    /// Whether `name` has a place on it, as a widget or along the rim.
    pub fn shows(&self, name: &str) -> bool {
        self.widgets()
            .chain(self.rim)
            .any(|Widget(widget)| widget == name)
    }
}

pub fn number<'de, D: serde::Deserializer<'de>>(deserializer: D) -> Result<f32, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Number {
        Integer(i64),
        Float(f64),
    }
    Ok(match Number::deserialize(deserializer)? {
        Number::Integer(value) => value as f32,
        Number::Float(value) => value as f32,
    })
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct Appearance {
    #[serde(deserialize_with = "number")]
    pub opacity: f32,
    #[serde(deserialize_with = "number")]
    pub radius: f32,
    #[serde(deserialize_with = "number")]
    pub power: f32,
    /// Width of the outline around the island, popovers and cards; 0 turns it off.
    #[serde(deserialize_with = "number")]
    pub border: f32,
    /// Strength of the island's drop shadow; 0 turns it off.
    #[serde(deserialize_with = "number")]
    pub shadow: f32,
    pub icon_theme: String,
    /// Which end of the bar work carried on after a panel closes splits off from.
    pub bubble: Side,
}

/// One end of the bar.
#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Side {
    #[default]
    Left,
    Right,
}

impl Default for Appearance {
    fn default() -> Self {
        Self {
            opacity: theme::DEFAULT_OPACITY,
            radius: DEFAULT_RADIUS,
            power: DEFAULT_POWER,
            border: DEFAULT_BORDER,
            shadow: 1.0,
            icon_theme: "hicolor".to_owned(),
            bubble: Side::Left,
        }
    }
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct Visualizer {
    /// Strength of the music glow behind the bar; 0 turns it off.
    #[serde(deserialize_with = "number")]
    pub glow: f32,
}

impl Default for Visualizer {
    fn default() -> Self {
        Self { glow: 0.5 }
    }
}
#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct Battery {
    pub notify: bool,
    pub low: u8,
    pub critical: u8,
}

impl Default for Battery {
    fn default() -> Self {
        Self {
            notify: true,
            low: crate::features::battery::LOW,
            critical: crate::features::battery::CRITICAL,
        }
    }
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct System {
    pub storage: Storage,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Storage {
    /// Mount points the Storage tile shows, in this order; empty shows every one not hidden.
    pub partitions: Vec<String>,
    /// Mount points the Storage tile leaves out when `partitions` is empty.
    pub hidden_partitions: Vec<String>,
}

impl Default for Storage {
    fn default() -> Self {
        Self {
            partitions: Vec::new(),
            hidden_partitions: vec!["/boot".to_owned()],
        }
    }
}

impl Storage {
    /// In the order they are shown.
    pub fn shown_partitions<'a, T>(
        &self,
        all: &'a [T],
        mount_of: impl Fn(&T) -> &str,
    ) -> Vec<&'a T> {
        if self.partitions.is_empty() {
            all.iter()
                .filter(|item| {
                    !self
                        .hidden_partitions
                        .iter()
                        .any(|hidden| hidden == mount_of(item))
                })
                .collect()
        } else {
            self.partitions
                .iter()
                .filter_map(|mount| all.iter().find(|item| mount_of(item) == mount))
                .collect()
        }
    }
}

#[derive(Clone, Debug, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Disk {
    /// Mount points watched for free space; empty watches every mounted disk except `/boot`.
    pub paths: Vec<String>,
    /// Below this much free space, in GiB, a droplet says so.
    pub low_gib: f64,
}

impl Default for Disk {
    fn default() -> Self {
        Self {
            paths: Vec::new(),
            low_gib: 10.0,
        }
    }
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct Log {
    /// What is logged: a level such as `debug`, or per module or feature like `audio=debug,tray=trace`.
    /// `ISLAND_LOG` overrides it.
    pub level: String,
}

impl Default for Log {
    fn default() -> Self {
        Self {
            level: crate::logging::DEFAULT.to_owned(),
        }
    }
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Config {
    pub bar: Bar,
    pub appearance: Appearance,
    pub features: Features,
    pub lock: lock::Settings,
    pub screensaver: screensaver::Settings,
    pub log: Log,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Features {
    pub visualizer: Visualizer,
    pub battery: Battery,
    #[serde(flatten)]
    pub settings: toml::Table,
}

impl Config {
    fn check(self) -> Result<Self, String> {
        for (section, settings) in &self.features.settings {
            features::check_settings(section, settings)?;
        }
        let battery = &self.features.battery;
        if battery.low > 100 || battery.critical >= battery.low {
            return Err(format!(
                "[features.battery] needs critical below low and low at most 100, got critical = {} and low = {}",
                battery.critical, battery.low
            ));
        }
        logging::check_spec(&self.log.level)
            .map_err(|error| format!("[log] level: {error}"))?;
        Ok(self)
    }
}

/// `island check [path | --config <path>]`; validates a config file and returns an exit code.
pub fn check_cli(args: Vec<String>) -> i32 {
    if args.iter().any(|arg| arg == "-h" || arg == "--help") {
        cli::print_help(Some("check"));
        return 0;
    }
    let path = match parse_check_args(&args) {
        Ok(path) => path,
        Err(mistake) => {
            cli::print_error(&mistake.lines());
            return 2;
        }
    };
    let display = path.clone().or_else(default_path);
    match load(path) {
        Ok(_) => {
            let line = match display {
                Some(path) => cli::Line::new()
                    .push(cli::Tone::Good, "✓ ")
                    .plain("Config is valid ")
                    .push(cli::Tone::Faint, path.display().to_string()),
                None => cli::Line::new()
                    .push(cli::Tone::Good, "✓ ")
                    .plain("Config is valid"),
            };
            cli::print(&[line]);
            0
        }
        Err(error) => {
            cli::print_error(&[cli::Line::new()
                .push(cli::Tone::Bad, "✗ ")
                .plain(error)]);
            1
        }
    }
}

fn parse_check_args(args: &[String]) -> Result<Option<PathBuf>, cli::Mistake> {
    let mut path: Option<PathBuf> = None;
    let mut iter = args.iter();
    while let Some(arg) = iter.next() {
        let candidate = if arg == "--config" {
            let Some(value) = iter.next() else {
                return Err(cli::Mistake::new(
                    cli::Line::new()
                        .push(cli::Tone::Command, "--config")
                        .plain(" needs a path"),
                ));
            };
            PathBuf::from(value)
        } else if let Some(value) = arg.strip_prefix("--config=") {
            PathBuf::from(value)
        } else if arg.starts_with('-') {
            return Err(cli::Mistake::new(
                cli::Line::new()
                    .plain("No option ")
                    .push(cli::Tone::Strong, arg),
            )
            .see_help("island check"));
        } else {
            PathBuf::from(arg)
        };
        if path.replace(candidate).is_some() {
            return Err(cli::Mistake::new(
                cli::Line::new()
                    .push(cli::Tone::Command, "island check")
                    .plain(" takes at most one config path"),
            )
            .see_help("island check"));
        }
    }
    Ok(path)
}

pub fn default_path() -> Option<PathBuf> {
    paths::config().map(|config| config.join("config.toml"))
}

pub fn load(path: Option<PathBuf>) -> Result<Config, String> {
    let explicit = path.is_some();
    let Some(path) = path.or_else(default_path) else {
        return Ok(Config::default());
    };
    match fs::read_to_string(&path) {
        Ok(raw) => toml::from_str::<Config>(&raw)
            .map_err(|error| error.to_string())
            .and_then(Config::check)
            .map_err(|error| format!("{}: {error}", path.display())),
        Err(error) if !explicit && error.kind() == std::io::ErrorKind::NotFound => {
            Ok(Config::default())
        }
        Err(error) => Err(format!("{}: {error}", path.display())),
    }
}

pub fn salvage(path: Option<PathBuf>) -> (Config, Vec<String>) {
    let Some(path) = path.or_else(default_path) else {
        return (Config::default(), Vec::new());
    };
    match fs::read_to_string(&path) {
        Ok(raw) => sound(&raw),
        Err(error) => (
            Config::default(),
            vec![format!("{}: {error}", path.display())],
        ),
    }
}

fn sound(raw: &str) -> (Config, Vec<String>) {
    let table = match raw.parse::<toml::Table>() {
        Ok(table) => table,
        Err(error) => return (Config::default(), vec![error.to_string().trim().to_owned()]),
    };
    let mut kept = toml::Table::new();
    let mut config = Config::default();
    let mut mistakes = Vec::new();
    let mut keep = |name: String, with: toml::Table| {
        let checked = toml::Value::Table(with.clone())
            .try_into::<Config>()
            .map_err(|error| error.to_string())
            .and_then(Config::check);
        match checked {
            Ok(checked) => {
                config = checked;
                Some(with)
            }
            Err(error) => {
                mistakes.push(format!("[{name}] is left out: {}", error.trim()));
                None
            }
        }
    };
    for (name, value) in table {
        match value {
            toml::Value::Table(sections) if name == "features" => {
                let mut features = toml::Table::new();
                for (section, settings) in sections {
                    let mut trying = features.clone();
                    trying.insert(section.clone(), settings);
                    let mut with = kept.clone();
                    with.insert(name.clone(), toml::Value::Table(trying.clone()));
                    if let Some(with) = keep(format!("features.{section}"), with) {
                        kept = with;
                        features = trying;
                    }
                }
            }
            value => {
                let mut with = kept.clone();
                with.insert(name.clone(), value);
                if let Some(with) = keep(name, with) {
                    kept = with;
                }
            }
        }
    }
    (config, mistakes)
}

#[cfg(test)]
#[path = "config_test.rs"]
mod tests;

const DEFAULT_RADIUS: f32 = 28.0;
const DEFAULT_POWER: f32 = 2.0;
const DEFAULT_BORDER: f32 = 1.0;

/// What every island is made with, and changed to when the config is read again.
#[derive(Clone)]
pub struct Startup {
    pub layout: Rc<Bar>,
    pub look: Look,
}

#[derive(Clone, Copy)]
pub struct Look {
    /// The gap above the island.
    pub top: f32,
    pub corner: (f32, f32),
    pub opacity: f32,
    pub shadow: f32,
    pub glow: f32,
    /// How wide the line round the island's edge is; none at 0.
    pub border: f32,
    /// Which end of the bar the bubble splits off from.
    pub bubble: Side,
}

impl Startup {
    /// `top` is the gap above the island.
    pub fn new(config: &Config, top: f32) -> Self {
        let appearance = &config.appearance;
        Self {
            layout: Rc::new(config.bar.clone()),
            look: Look {
                top,
                corner: (appearance.radius, appearance.power),
                opacity: appearance.opacity,
                shadow: appearance.shadow.max(0.0),
                glow: config.features.visualizer.glow.max(0.0),
                border: appearance.border.max(0.0),
                bubble: appearance.bubble,
            },
        }
    }
}
