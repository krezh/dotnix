//! `island ctl`: checks a command, hands it to the running island, and shows its answer.

use super::{help, parse::parse, protocol, show, spec};
use crate::cli::{colour, print, print_error};

const JSON: &str = "--json";

/// A literal message can itself contain a word like --help or --json.
fn options(args: Vec<String>) -> (Vec<String>, bool, bool) {
    let mut json = false;
    let mut help = false;
    let mut words = Vec::new();
    let mut args = args.into_iter();
    for arg in args.by_ref() {
        match arg.as_str() {
            "--" => break,
            JSON => json = true,
            "-h" | "--help" => help = true,
            _ => words.push(arg),
        }
    }
    words.extend(args);
    (words, json, help)
}

/// What the process exits with.
pub fn run(args: Vec<String>) -> i32 {
    let (args, json, help) = options(args);
    if help {
        let lines = match args.first().and_then(|word| spec::find(word)) {
            Some((_, command)) => help::command(command),
            None => help::overview(),
        };
        print(&lines);
        return 0;
    }
    if let Err(mistake) = parse(&args) {
        print_error(&mistake.lines());
        return 2;
    }
    match protocol::send(&args) {
        Ok(report) if json => {
            println!(
                "{}",
                serde_json::to_string_pretty(&report.json()).unwrap_or_default()
            );
            0
        }
        Ok(report) => {
            let mut lines = show::lines(&report, colour(false));
            if args.is_empty() {
                lines.push(crate::cli::Line::new());
                lines.push(help::more());
            }
            print(&lines);
            0
        }
        Err(mistake) => {
            print_error(&mistake.lines());
            1
        }
    }
}

#[cfg(test)]
#[path = "cli_test.rs"]
mod tests;
