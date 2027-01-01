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
mod limits;
mod lock;
mod logging;
mod logind;
mod markdown;
mod math;
mod menu;
mod merge;
mod online;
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
mod priority;
mod profile;
mod pulse;
mod reload;
mod resume;
mod rim;
mod run;
mod running;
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

use std::path::PathBuf;

use futures::channel::mpsc::unbounded;
use tracing::{error, info, warn};

use reload::{Loaded, Source};

fn parse_args(args: impl Iterator<Item = String>) -> Result<Source, cli::Mistake> {
    let commands: Vec<&str> = cli::commands().iter().map(|sub| sub.name).collect();
    let mut parsed = Source::default();
    for (opt, value) in cli::parse_options(cli::ISLAND, args, "island", &commands)? {
        let value = value.unwrap_or_default();
        match opt.long {
            "config" => parsed.path = Some(PathBuf::from(value)),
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
        Some("check") => {
            args.next();
            std::process::exit(config::check_cli(args.collect()));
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
            std::process::exit(logging::logs(args.collect()));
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
    let source = match parse_args(args.into_iter()) {
        Ok(source) => source,
        Err(mistake) => {
            cli::print_error(&mistake.lines());
            std::process::exit(2);
        }
    };
    let source = Source {
        logs_from_env: logging::start(),
        ..source
    };
    info!(
        version = env!("CARGO_PKG_VERSION"),
        preview = profile::preview(),
        "starting"
    );

    let (settings, mistakes) = source.salvage();
    for mistake in &mistakes {
        error!("cannot load all of the config: {mistake}");
    }
    if !mistakes.is_empty() {
        reload::tell(&mistakes);
    }
    if let Some(path) = source.path.clone().or_else(config::default_path) {
        info!(path = %path.display(), "config loaded");
    }
    if !source.logs_from_env
        && settings.log.level != logging::DEFAULT
        && let Err(error) = logging::configure(&settings.log.level)
    {
        warn!(spec = settings.log.level, "ignoring [log] level: {error}");
    }

    icons::set_theme(&settings.appearance.icon_theme);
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
    let top = compositor::backend()
        .and_then(|backend| backend.top_gap())
        .unwrap_or(10.0);

    if !profile::preview() {
        greet::keep();
    }

    priority::raise_drawing();
    if let Err(error) = gpu::run(
        Loaded {
            source,
            config: settings,
        },
        top,
        incoming,
        workspaces,
        (sittings, changes),
    ) {
        error!("{error}");
        std::process::exit(1);
    }
    drop(bus);
}
