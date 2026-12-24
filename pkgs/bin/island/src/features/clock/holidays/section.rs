//! The Holidays part of the Calendars view: each country opening in place to set which kinds of
//! holiday show, its region and color, what language they are named in, and a search to add one.
//! What the config sets shows but cannot be changed here.

use chrono::NaiveDate;

use super::{
    colors,
    data::{self, Known},
    follow::Ask,
    state::{Country, Holidays, Language, category_name},
};
use crate::{
    components::card::Look,
    features::{
        PanelCx,
        clock::{
            motion::Gone,
            parts::{
                self, add_button, add_card, config_chip, field, foot, hint, labelled, line, rows,
                said, with_leaving,
            },
            runtime::{Clock, Request},
            view::{Add, Field, View},
        },
    },
    panel::{
        AccordionRow, Block, Choice, Dropdown, FrameView, Heading, Item, Opens, Pick, Picks,
        RowKind, RowMark, Share, SharedString, Tick, Trail,
    },
    theme::{CRITICAL, OVERLAY1, SUBTEXT1},
    ui::TEXT_SIZE,
    units,
};

const LANGUAGES: [(Language, &str); 2] =
    [(Language::Native, "Native"), (Language::English, "English")];
const NATIONWIDE: &str = "Nationwide";
const FOUND_H: f32 = 34.0;
const FOUND_PAD: f32 = 12.0;

fn send(clock: &Clock, ask: Ask) {
    clock.send(Request::Holidays(ask));
}

/// The color a country added now takes: the first no other has.
pub fn fresh_color(holidays: &Holidays) -> &'static str {
    let all = &holidays.countries;
    colors::given()
        .find(|name| !all.iter().any(|country| country.color.value == *name))
        .unwrap_or_else(|| colors::nth(all.len()))
}

pub fn add_country(clock: &Clock, view: &mut View, code: &str, color: &'static str) {
    view.country_added(code);
    send(clock, Ask::Add(code.to_owned(), color));
}

fn names(holidays: &Holidays, p: &PanelCx<'_>) -> AccordionRow {
    let language = holidays.language;
    let trail = if language.fixed {
        let name = LANGUAGES
            .iter()
            .find(|(each, _)| *each == language.value)
            .map_or("", |(_, name)| name);
        Trail::Text(name.into(), SUBTEXT1)
    } else {
        Trail::Picks(Picks {
            share: Share::Words,
            picks: LANGUAGES
                .iter()
                .map(|&(each, name)| Pick {
                    label: name.into(),
                    detail: SharedString::default(),
                    picked: each == language.value,
                    on_click: p.call::<Clock>(move |clock| send(clock, Ask::Language(each))),
                })
                .collect(),
        })
    };
    line(Item {
        id: "holidays-names".into(),
        title: "Names".into(),
        trail: vec![trail],
        ..Default::default()
    })
}

fn color_date(holidays: &Holidays, p: &PanelCx<'_>) -> AccordionRow {
    const LABEL: &str = "Color the date on days off";
    let setting = holidays.color_date;
    let on = setting.value;
    line(Item {
        id: "holidays-color-date".into(),
        title: LABEL.into(),
        trail: vec![Trail::Check(Tick {
            on,
            color: None,
            label: LABEL.into(),
            on_click: (!setting.fixed)
                .then(|| p.call::<Clock>(move |clock| send(clock, Ask::ColorDate(!on)))),
        })],
        ..Default::default()
    })
}

fn regions(country: &Country, known: &Known, view: &View, p: &PanelCx<'_>) -> Trail {
    let codes: Vec<String> = std::iter::once(String::new())
        .chain(known.regions.iter().map(|(code, _)| code.clone()))
        .collect();
    let choice = |name: &str| Choice {
        label: name.into(),
        glyph: None,
        detail: None,
        swatch: None,
    };
    let (code, own) = (country.code.clone(), country.code.clone());
    Trail::Dropdown(Dropdown {
        id: format!("holiday-region-{}", country.code).into(),
        choices: std::iter::once(choice(NATIONWIDE))
            .chain(known.regions.iter().map(|(_, name)| choice(name)))
            .collect(),
        selected: codes.iter().position(|each| *each == country.region.value),
        open: view.region.as_ref() == Some(&country.code),
        on_toggle: p.on_local::<Clock>(move |_, view: &mut View| {
            view.region = (view.region.as_ref() != Some(&own)).then(|| own.clone());
        }),
        on_select: p.on_local_with::<Clock, usize>(move |clock, view: &mut View, index| {
            view.region = None;
            if let Some(region) = codes.get(index) {
                send(clock, Ask::Region(code.clone(), region.clone()));
            }
        }),
        height: None,
    })
}

fn picked(country: &Country) -> String {
    let picked: Vec<String> = country
        .categories
        .value
        .iter()
        .map(|category| category_name(category))
        .collect();
    picked.join(", ")
}

fn categories(country: &Country, p: &PanelCx<'_>) -> Block {
    if country.categories.fixed {
        return said(
            format!("holiday-kinds-{}", country.code),
            format!("{}, set in your config", picked(country)),
        );
    }
    let known = country.known().map_or(&[][..], |known| &known.categories);
    Block::Picks(Picks {
        share: Share::Words,
        picks: known
            .iter()
            .map(|category| {
                let shown = country.categories.value.contains(category);
                let (code, own) = (country.code.clone(), category.clone());
                Pick {
                    label: category_name(category).into(),
                    detail: SharedString::default(),
                    picked: shown,
                    on_click: p.call::<Clock>(move |clock| {
                        send(clock, Ask::Category(code.clone(), own.clone(), !shown));
                    }),
                }
            })
            .collect(),
    })
}

/// What is next there, at the end of its row.
fn state(country: &Country, language: Language, today: NaiveDate) -> (String, u32) {
    if country.error.is_some() {
        return ("Cannot read".to_owned(), CRITICAL);
    }
    if country.categories.value.is_empty() {
        return ("No kinds picked".to_owned(), OVERLAY1);
    }
    let next = country.next(today).and_then(|day| {
        let name = *country.names(day, language).first()?;
        Some(format!("{name}, {}", day.format("%-d %b")))
    });
    let words = next.unwrap_or_else(|| country.region_name().unwrap_or_default().to_owned());
    (words, OVERLAY1)
}

fn remove(country: &Country, holidays: &Holidays, p: &PanelCx<'_>) -> Trail {
    let gone = country.clone();
    let index = holidays
        .countries
        .iter()
        .position(|each| each.code == country.code)
        .unwrap_or(0);
    Trail::Remove(
        "Remove".into(),
        p.on_local::<Clock>(move |clock, view: &mut View| {
            view.motion.remove(index, Gone::Country(gone.clone()));
            send(clock, Ask::Remove(gone.code.clone()));
        }),
    )
}

/// What an open country holds, `first` when its days off color the month.
fn held(
    country: &Country,
    first: bool,
    holidays: &Holidays,
    view: &View,
    p: &PanelCx<'_>,
) -> Vec<Block> {
    let color = if country.color.fixed {
        said(
            format!("holiday-color-{}", country.code),
            format!(
                "{}, set in your config",
                units::capitalise(country.color.value)
            ),
        )
    } else {
        let code = country.code.clone();
        parts::colors(
            &colors::NAMES,
            colors::color,
            country.color.value,
            p,
            move |clock, _, name| send(clock, Ask::Color(code.clone(), name)),
        )
    };
    let mut end = Item {
        id: format!("holiday-about-{}", country.code).into(),
        plain: true,
        ..Default::default()
    };
    let known = country.known().filter(|known| !known.regions.is_empty());
    if let Some(error) = &country.error {
        end.title = units::capitalise(error).into();
        end.title_color = Some(CRITICAL);
        end.wrap = true;
    } else if country.region.fixed {
        end.title = country
            .region_name()
            .unwrap_or(NATIONWIDE)
            .to_owned()
            .into();
    } else if let Some(known) = known {
        end.plain = false;
        end.before = vec![regions(country, known, view, p)];
    } else if first {
        end.title = "Colors its days off in the month".into();
    }
    if !country.config {
        // Words of its own keep an otherwise empty line's button at its end.
        end.plain = end.plain && !end.title.is_empty();
        end.trail = vec![remove(country, holidays, p)];
    }
    vec![
        labelled("Shows", vec![categories(country, p)]),
        labelled("Color", vec![color]),
        foot(end),
    ]
}

fn row(
    country: &Country,
    first: bool,
    shown: f32,
    holidays: &Holidays,
    view: &View,
    p: &PanelCx<'_>,
) -> AccordionRow {
    let key = country.key();
    let up = view.expanded.as_ref() == Some(&key);
    let open = view.motion.unfolded(&key, up);
    let (words, tint) = state(country, holidays.language.value, View::today());
    AccordionRow {
        id: format!("holiday-country-{}", country.code).into(),
        shown,
        kind: RowKind::Opens(Opens {
            lead: Some(RowMark::Tag(country.code.clone().into(), country.tint())),
            title: country.name.clone().into(),
            title_color: None,
            chip: country.config.then(config_chip),
            state: (words.into(), tint),
            on_click: p.on_local::<Clock>(move |clock, view: &mut View| {
                let editing = view.editing;
                view.toggle_row(&key);
                clock.edit_closed(editing, view);
            }),
            up,
            open,
            held: if open > 0.0 {
                held(country, first, holidays, view, p)
            } else {
                Vec::new()
            },
        }),
    }
}

/// Every country, those removed folding away where they were.
fn countries(holidays: &Holidays, view: &View, p: &PanelCx<'_>) -> Vec<AccordionRow> {
    fn gone(gone: &Gone) -> Option<&Country> {
        match gone {
            Gone::Country(country) => Some(country),
            Gone::Calendar(_) => None,
        }
    }
    with_leaving(
        &holidays.countries,
        view,
        gone,
        Country::key,
        |each, index, shown| row(each, index == Some(0), shown, holidays, view, p),
    )
}

fn found(known: &Known, color: &'static str, p: &PanelCx<'_>) -> Block {
    let id = format!("holiday-found-{}", known.code);
    let count = known.regions.len();
    let regions = (count > 0).then(|| {
        let count = units::plural(count, "region", "regions");
        Trail::Faint(count.into())
    });
    Block::Frame(
        FrameView {
            on_click: Some(adds(&known.code, color, p)),
            min_height: Some(FOUND_H),
            ..FrameView::new(id.clone(), Look::Row { pad: FOUND_PAD })
        },
        vec![Block::Item(
            Item {
                id: format!("{id}-item").into(),
                title: known.name.clone().into(),
                title_size: Some(TEXT_SIZE),
                detail: known.code.clone().into(),
                trail: regions.into_iter().collect(),
                ..Default::default()
            },
            Vec::new(),
        )],
    )
}

fn adds(code: &str, color: &'static str, p: &PanelCx<'_>) -> crate::panel::Handler {
    let code = code.to_owned();
    p.on_local::<Clock>(move |clock, view: &mut View| {
        add_country(clock, view, &code, color);
    })
}

fn add(holidays: &Holidays, view: &View, p: &PanelCx<'_>) -> Block {
    let all = view.countries_found(holidays);
    let color = fresh_color(holidays);
    let input = field(&view.country, "Add a country", Field::Country, view, p);
    let mut blocks = vec![Block::Input(input)];
    if !all.is_empty() {
        blocks.push(Block::Rows(
            all.into_iter()
                .map(|known| found(known, color, p))
                .collect(),
        ));
    } else if !view.country.trim().is_empty() {
        blocks.push(hint(
            "holiday-none-found",
            format!("No country to add matches {}", view.country.trim()),
            OVERLAY1,
        ));
    }
    add_card(Add::Country, "holiday-add", view, blocks)
}

pub fn section(holidays: &Holidays, view: &View, p: &PanelCx<'_>) -> Block {
    let on = holidays.on.value;
    let has_any = data::index().is_some();
    let adds = on && holidays.allow_adding && has_any;
    let mut blocks = Vec::new();
    if adds {
        blocks.push(add(holidays, view, p));
    }
    blocks.push(rows(if !on || !has_any {
        let words = if on {
            "This build of island has no holidays"
        } else {
            "Holidays are turned off"
        };
        vec![line(Item {
            id: "holidays-off".into(),
            title: words.into(),
            ..Default::default()
        })]
    } else {
        let mut all = countries(holidays, view, p);
        all.push(names(holidays, p));
        all.push(color_date(holidays, p));
        all
    }));
    let heading = Heading {
        add: adds.then(|| add_button(Add::Country, "Add country", view, p)),
        tick: Some(Tick {
            on,
            color: None,
            label: "Show holidays".into(),
            on_click: (!holidays.on.fixed)
                .then(|| p.call::<Clock>(move |clock| send(clock, Ask::Show(!on)))),
        }),
        ..Heading::new("Holidays")
    };
    parts::section(heading, blocks)
}
