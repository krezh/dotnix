use chrono::Local;
use tracing::level_filters::LevelFilter;

use crate::cli::{self, LEVELS, LOGS, Line, Mistake, Tone};

use super::{
    complete::LEVEL,
    journal::Range,
    level,
    watch::{self, Request},
    when,
    wire::plain,
    words,
};

const LINES: usize = 50;

fn request(options: Vec<(&cli::Opt, Option<String>)>, said: &[String]) -> Result<Request, Mistake> {
    let mut request = Request {
        want: super::want::Want::default(),
        range: Range::default(),
        lines: None,
        follow: true,
        json: false,
    };
    request.want.add(words::read(said, LEVELS)?);
    for (opt, value) in options {
        let value = value.unwrap_or_default();
        match opt.long {
            "lines" => {
                request.lines = Some(value.parse().map_err(|_| {
                    Mistake::new(
                        Line::new()
                            .push(Tone::Command, opt.spelled())
                            .plain(" needs a whole number, got ")
                            .push(Tone::Strong, value.clone()),
                    )
                })?);
            }
            "level" | "module" => request.want.add(words::read(&[value], LEVELS)?),
            "errors" => request.want.level = Some(LevelFilter::WARN),
            "grep" => request.want.text = Some(value),
            "since" => request.range.since = Some(when::since(&value, Local::now())),
            "boot" => {
                request.follow &= value == "0";
                request.range.boot = Some(value);
            }
            "json" => request.json = true,
            _ => request.follow = false,
        }
    }
    if request.range == Range::default() {
        request.lines.get_or_insert(LINES);
    }
    Ok(request)
}

fn run(args: Vec<String>) -> Result<(), (i32, Mistake)> {
    let (options, said) =
        cli::parse_mixed(LOGS, args, "island logs").map_err(|mistake| (2, mistake))?;
    if let [first, rest @ ..] = said.as_slice()
        && first == LEVEL
    {
        if let Some((opt, _)) = options.first() {
            let mistake = plain(format!("{} is for showing the log", opt.spelled()));
            return Err((2, mistake.see_help("island logs")));
        }
        cli::print(&level::run(rest)?);
        return Ok(());
    }
    let request = request(options, &said).map_err(|mistake| (2, mistake))?;
    watch::watch(&request).map_err(|mistake| (1, mistake))
}

pub fn logs(args: Vec<String>) -> i32 {
    if args.iter().any(|arg| arg == "-h" || arg == "--help") {
        cli::print_help(Some("logs"));
        return 0;
    }
    match run(args) {
        Ok(()) => 0,
        Err((code, mistake)) => {
            cli::print_error(&mistake.lines());
            code
        }
    }
}

#[cfg(test)]
#[path = "cli_test.rs"]
mod tests;
