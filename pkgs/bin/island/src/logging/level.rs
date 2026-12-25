use crate::cli::{Line, Mistake, Tone, listed};

use super::{
    complete::EVERY_LEVEL,
    wire::{self, Ask, Home, Levels, plain},
    words::{self, Said},
};

pub const RESET: &str = "reset";

fn parse(words: &[String]) -> Result<Ask, Mistake> {
    match words {
        [] => return Ok(Ask::Levels),
        [word] if word == RESET => return Ok(Ask::Reset),
        _ => {}
    }
    let said = words::read(words, EVERY_LEVEL)?;
    if said.is_empty() {
        return Err(Mistake::new(
            Line::new()
                .push(Tone::Command, "island logs level")
                .plain(" needs a level, such as ")
                .push(Tone::Command, "debug")
                .plain(" or ")
                .push(Tone::Command, "audio=debug"),
        )
        .hint(listed("Levels", EVERY_LEVEL)));
    }
    for said in said {
        if let Said::Module(name, None) = said {
            return Err(Mistake::new(
                Line::new()
                    .push(Tone::Strong, name.clone())
                    .plain(" needs a level, such as ")
                    .push(Tone::Command, format!("{name}=debug")),
            ));
        }
    }
    Ok(Ask::Set(words.join(",")))
}

fn usual(home: Home) -> &'static str {
    match home {
        Home::Config => "config",
        Home::Environment => "ISLAND_LOG",
    }
}

fn lines(ask: &Ask, levels: &Levels) -> Vec<Line> {
    let home = usual(levels.home);
    let changed = levels.now != levels.usual;
    let now = Line::new()
        .plain("Logging ")
        .push(Tone::Strong, levels.now.clone());
    let now = if changed {
        now.push(Tone::Faint, " until island restarts")
    } else {
        now.push(Tone::Faint, format!(", as the {home} says"))
    };
    let now = match ask {
        Ask::Levels => now,
        _ => Line::new().push(Tone::Good, "✓ ").append(now),
    };
    if !changed {
        return vec![now];
    }
    vec![
        now,
        Line::new()
            .push(Tone::Faint, format!("  The {home} says "))
            .plain(levels.usual.clone())
            .push(Tone::Faint, "; go back to it with ")
            .push(Tone::Command, "island logs level reset"),
    ]
}

pub fn run(words: &[String]) -> Result<Vec<Line>, (i32, Mistake)> {
    let ask = parse(words).map_err(|mistake| (2, mistake))?;
    let (answer, _) = wire::ask::<Result<Levels, String>>(&ask).map_err(|mistake| (1, mistake))?;
    let levels = answer.map_err(|error| (1, plain(error)))?;
    Ok(lines(&ask, &levels))
}

#[cfg(test)]
#[path = "level_test.rs"]
mod tests;
