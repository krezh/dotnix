#![deny(unsafe_code, unsafe_op_in_unsafe_fn, unfulfilled_lint_expectations)]

mod activation;
mod apps;
#[cfg(test)]
#[path = "architecture_test.rs"]
mod architecture;
mod bar;
mod bar_widget;
mod before_sleep;
mod capture;
mod cli;
mod components;
mod compositor;
mod config;
mod control;
mod copy;
mod db;
mod dbus;
mod desktop;
mod drawing;
mod features;
mod glyphs;
mod gpu;
mod greet;
mod icons;
mod key;
mod keyring;
mod launch;
mod lock;
mod logging;
mod logind;
mod markdown;
mod math;
mod menu;
mod merge;
mod only;
mod palette;
mod panel;
mod panels;
mod paste;
mod paths;
mod picture;
mod pipe;
mod portrait;
mod presence;
mod profile;
mod pulse;
mod resume;
mod rim;
mod run;
mod screensaver;
mod secret;
mod session_lock;
mod share;
mod signals;
mod spring;
mod stage;
mod supervisor;
mod sync;
mod sys;
#[cfg(test)]
mod testing;
mod theme;
mod time;
mod tooltip;
mod tracy;
mod uevent;
mod ui;
mod units;
mod uri;
mod user;
mod wake;
mod wm;

use std::{path::PathBuf, rc::Rc};

use futures::channel::mpsc::unbounded;
use tracing::{error, info, warn};

use config::Startup;

#[derive(Default)]
struct Args {
    config: Option<PathBuf>,
    radius: Option<f32>,
    power: Option<f32>,
    opacity: Option<f32>,
    icon_theme: Option<String>,
}

fn parse_args(args: impl Iterator<Item = String>) -> Result<Args, cli::Mistake> {
    let commands: Vec<&str> = cli::commands().iter().map(|sub| sub.name).collect();
    let mut parsed = Args::default();
    for (opt, value) in cli::parse_options(cli::ISLAND, args, "island", &commands)? {
        let value = value.unwrap_or_default();
        match opt.long {
            "config" => parsed.config = Some(PathBuf::from(value)),
            "radius" => parsed.radius = Some(number(opt, &value, 0.0..=f32::MAX)?),
            "power" => parsed.power = Some(number(opt, &value, 1.0..=f32::MAX)?),
            "opacity" => parsed.opacity = Some(number(opt, &value, 0.0..=1.0)?),
            "preview" => preview_beside_island(),
            _ => parsed.icon_theme = Some(value),
        }
    }
    Ok(parsed)
}

fn number(
    opt: &cli::Opt,
    value: &str,
    range: std::ops::RangeInclusive<f32>,
) -> Result<f32, cli::Mistake> {
    match value.parse::<f32>() {
        Ok(number) if range.contains(&number) => Ok(number),
        _ => {
            let range = if *range.end() == f32::MAX {
                format!("{} or more", range.start())
            } else {
                format!("from {} to {}", range.start(), range.end())
            };
            Err(cli::Mistake::new(
                cli::Line::new()
                    .push(cli::Tone::Command, opt.spelled())
                    .plain(format!(" needs a number {range}, got "))
                    .push(cli::Tone::Strong, value),
            ))
        }
    }
}

/// With no island to run beside, it simply is the island.
fn preview_beside_island() {
    if dbus::held(&profile::INSTANCES) {
        profile::enter_preview();
    }
}

/// With no preview running, `ctl` and `logs` reach the island that is.
fn reach_preview() {
    if dbus::held(&[profile::PREVIEW_NAME]) {
        profile::enter_preview();
    }
}

fn main() {
    if let Err(error) = signals::restore_default(rustix::process::Signal::CHILD) {
        eprintln!("cannot configure SIGCHLD: {error}");
        std::process::exit(1);
    }
    let mut args = std::env::args().skip(1).peekable();
    if args.next_if(|arg| arg == "--preview").is_some() {
        match args.peek().map(String::as_str) {
            Some("ctl" | "logs") => reach_preview(),
            // Never the real lock, whether an island runs or not.
            Some("lock" | "screensaver" | "greet") => profile::enter_preview(),
            _ => preview_beside_island(),
        }
    }
    match args.peek().map(String::as_str) {
        Some("ctl") => {
            args.next();
            std::process::exit(control::run(args.collect()));
        }
        Some("lock") => {
            args.next();
            std::process::exit(lock::run(args.collect()));
        }
        Some("screensaver") => {
            args.next();
            std::process::exit(screensaver::run(args.collect()));
        }
        Some("greet") => {
            args.next();
            std::process::exit(greet::run(args.collect()));
        }
        Some("completions") => {
            args.next();
            std::process::exit(cli::completions(args.collect()));
        }
        // What the completion scripts ask; not for typing.
        Some("__complete") => {
            let words: Vec<String> = args.skip(1).skip_while(|arg| arg != "--").skip(1).collect();
            cli::print_completions(&words);
            std::process::exit(0);
        }
        Some("logs") => {
            args.next();
            logging::logs(args.collect());
        }
        Some(word) => {
            if let Some(client) = features::client(word) {
                args.next();
                std::process::exit(client(&args.collect::<Vec<_>>()));
            }
        }
        _ => {}
    }
    let args: Vec<String> = args.collect();
    if args.iter().any(|arg| arg == "-h" || arg == "--help") {
        cli::print_help(None);
        std::process::exit(0);
    }
    let parsed = match parse_args(args.into_iter()) {
        Ok(parsed) => parsed,
        Err(mistake) => {
            cli::print_error(&mistake.lines());
            std::process::exit(2);
        }
    };
    let from_env = logging::start();
    info!(
        version = env!("CARGO_PKG_VERSION"),
        preview = profile::preview(),
        "starting"
    );

    let config_path = parsed.config.clone().or_else(config::default_path);
    let settings = match config::load(parsed.config) {
        Ok(settings) => settings,
        Err(error) => {
            error!("cannot load the config: {error}");
            std::process::exit(2);
        }
    };
    if let Some(path) = &config_path {
        info!(path = %path.display(), "config loaded");
    }
    if !from_env
        && settings.log.level != logging::DEFAULT
        && let Err(error) = logging::set(&settings.log.level)
    {
        warn!(spec = settings.log.level, "ignoring [log] level: {error}");
    }
    let appearance = &settings.appearance;

    icons::set_theme(
        parsed
            .icon_theme
            .unwrap_or_else(|| appearance.icon_theme.clone()),
    );
    let (controls, incoming) = unbounded();
    let bus = match dbus::serve(controls) {
        Ok(bus) => bus,
        Err(error) => {
            error!("{error}");
            std::process::exit(1);
        }
    };
    let (sittings, changes) = match portrait::serve(&bus) {
        Ok(served) => served,
        Err(error) => {
            error!("{error}");
            std::process::exit(1);
        }
    };
    logging::serve();

    let workspaces = compositor::start();
    features::battery::set_low(settings.features.battery.low);
    let config = Startup {
        layout: Rc::new(settings.bar.clone()),
        features: Rc::new(settings.features.settings),
        battery: settings.features.battery.clone(),
        top: compositor::backend()
            .and_then(|backend| backend.top_gap())
            .unwrap_or(10.0),
        corner: (
            parsed.radius.unwrap_or(appearance.radius),
            parsed.power.unwrap_or(appearance.power),
        ),
        opacity: parsed.opacity.unwrap_or(appearance.opacity),
        shadow: appearance.shadow.max(0.0),
        glow: settings.features.visualizer.glow.max(0.0),
        border: appearance.border.max(0.0),
        bubble: appearance.bubble,
    };

    if settings.lock.before_sleep && !profile::preview() {
        before_sleep::start();
    }
    if !profile::preview() {
        greet::keep();
    }

    if let Err(error) = gpu::run(config, incoming, workspaces, (sittings, changes)) {
        error!("{error}");
        std::process::exit(1);
    }
    drop(bus);
}
