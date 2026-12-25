use std::time::Duration;

use super::{
    asked::{Asked, Outcome},
    cite::{self, Cited},
    context::{self, Look as Marked, Offer},
    conversation::{
        Backend, Chat, EFFORTS, Line, MODELS, Steps, effort_name, model_backend, model_name,
    },
    starters::{self, Glyph},
};
use crate::features::ai::{
    Ai, keys,
    providers::harness,
    questions::{self, Asker, Form},
    state::{self, State},
    view::View,
};
use crate::{
    components::{
        card::{self, FrameView, Look, Motion},
        item::Trail,
        tabs,
    },
    compositor, copy,
    features::PanelCx,
    launch, markdown,
    panel::{
        Block, Button, ButtonRow, Cell, Choice, Code, CodeLine, CodeMotion, Column, Detail,
        Dropdown, Entry, IconButton, InputView, Item, Lead, Mark, Piece, SharedString, Source,
        Table, TableRow, Text, TextStyle, Tone, Transcript, Turn, Width, on,
    },
    theme::{BLUE, OVERLAY1, OVERLAY2, PEACH, RED, SUBTEXT0, TEAL, TEXT, YELLOW},
    ui::TEXT_SIZE,
    units::plural,
};

/// The field's words while a picked question types itself in, asking to be drawn again until
/// all of it shows.
fn typed(view: &View, p: &PanelCx<'_>) -> String {
    let Some(started) = view.typing else {
        return view.draft.clone();
    };
    let count = view.draft.chars().count();
    let done = started.elapsed().as_secs_f32() / TYPING.as_secs_f32();
    let shown = ((done * count as f32).ceil() as usize).min(count);
    if shown < count {
        p.redraw_in(TYPING_STEP);
    }
    view.draft.chars().take(shown).collect()
}

const INPUT_LINES: usize = 6;
const LEAD: f32 = 40.0;
/// How long a picked question takes to type itself into the field.
const TYPING: Duration = Duration::from_millis(600);
/// How often the field shows more of it meanwhile.
const TYPING_STEP: Duration = Duration::from_millis(16);

/// Its marks as styles, each `[n]` raised in teal and opening source n when there is one, and all
/// of it bold when `strong`.
fn styled(parsed: markdown::Text, cited: &[Cited], strong: bool) -> Text {
    let (parsed, raised) = cite::raise(parsed);
    let mut links: Vec<_> = parsed.link_ranges().into_iter().zip(parsed.links).collect();
    let mut spans: Vec<_> = raised
        .iter()
        .map(|(range, number)| {
            let source = number.checked_sub(1).and_then(|index| cited.get(index));
            if let Some(source) = source {
                links.push((range.clone(), source.url.clone()));
            }
            let style = TextStyle {
                bold: true,
                color: Some(TEAL),
                link: source.is_some(),
                ..TextStyle::default()
            };
            (range.clone(), style)
        })
        .collect();
    spans.extend(parsed.spans.into_iter().map(|(range, style)| {
        let style = TextStyle {
            bold: style.bold || strong,
            italic: style.italic,
            underline: style.underline,
            strike: style.strike,
            code: style.code,
            covered: style.spoiler,
            link: style.link.is_some(),
            color: None,
        };
        (range, style)
    }));
    if strong {
        spans.push((
            0..parsed.text.len(),
            TextStyle {
                bold: true,
                ..TextStyle::default()
            },
        ));
    }
    Text {
        spans,
        links,
        ..Text::new(Tone::Reading, parsed.text)
    }
}

fn copier(text: String) -> crate::panel::Handler {
    on(move |_| copy::text(text.clone()))
}

/// Short and starting with a figure, such as an amount or a count.
fn figure(cell: &str) -> bool {
    cell.starts_with(|first: char| first.is_ascii_digit() || "$€£~+-−≈<>".contains(first))
        && cell.chars().filter(|char| char.is_alphabetic()).count() <= 4
}

fn table(head: Vec<markdown::Text>, rows: Vec<Vec<markdown::Text>>) -> Table {
    let columns = head
        .iter()
        .enumerate()
        .map(|(index, title)| Column {
            title: title.text.clone().into(),
            width: Width::Share(1.0),
            end: !rows.is_empty()
                && rows.iter().all(|row| {
                    row.get(index)
                        .is_none_or(|cell| cell.text.is_empty() || figure(&cell.text))
                }),
        })
        .collect();
    let rows = rows
        .into_iter()
        .map(|row| {
            let mut cells: Vec<Cell> = row
                .into_iter()
                .map(|cell| Cell::text(cell.text, TEXT))
                .collect();
            cells.resize_with(head.len(), || Cell::text("", TEXT));
            TableRow::cells(cells, None)
        })
        .collect();
    Table { columns, rows }
}

/// A reply's Markdown as text, lists, quotes, tables and code, each code block with a Copy chip.
fn pieces(reply: &str, cited: &[Cited]) -> Vec<Piece> {
    markdown::blocks(reply)
        .into_iter()
        .map(|block| match block {
            markdown::Block::Paragraph(parsed) => Piece::Text(styled(parsed, cited, false)),
            markdown::Block::Heading(parsed) => Piece::Text(styled(parsed, cited, true)),
            markdown::Block::Quote(parsed) => Piece::Quote(styled(parsed, cited, false)),
            markdown::Block::List(items) => Piece::List(
                items
                    .into_iter()
                    .map(|item| Entry {
                        depth: item.depth,
                        number: item.number,
                        text: styled(item.text, cited, false),
                    })
                    .collect(),
            ),
            markdown::Block::Table { head, rows } => Piece::Table(table(head, rows)),
            markdown::Block::Code { language, lines } => Piece::Code(Code {
                heading: (!language.is_empty()).then(|| (language.into(), "".into())),
                copy: Some(copier(lines.join("\n"))),
                lines: lines.into_iter().map(CodeLine::plain).collect(),
                wrap: false,
                motion: CodeMotion::Still,
                scroll: None,
            }),
        })
        .collect()
}

/// What a reply looked up: the first search, how many more, and how many pages it read.
fn detail(steps: &Steps, p: &PanelCx<'_>) -> Option<Detail> {
    let mut parts: Vec<(SharedString, u32)> = Vec::new();
    if let Some(first) = steps.searched.first() {
        parts.push(("Searched ".into(), OVERLAY2));
        parts.push((format!("“{first}”").into(), SUBTEXT0));
        let more = steps.searched.len() - 1;
        if more > 0 {
            parts.push((format!(" and {more} more").into(), OVERLAY2));
        }
    }
    if steps.read > 0 {
        let pages = plural(steps.read, "page", "pages");
        parts.push((
            if parts.is_empty() {
                format!("Read {pages}")
            } else {
                format!(" · read {pages}")
            }
            .into(),
            OVERLAY2,
        ));
    }
    (!parts.is_empty()).then(|| Detail {
        glyph: p.glyph("ai-search"),
        tint: TEAL,
        parts,
    })
}

/// The question showing, with that it takes several answers at the end of its line.
fn asked_words(asked: &Asked, at: usize) -> Block {
    let question = &asked.questions[at];
    let id = format!("ai-chat-asked-{}-{at}", asked.id);
    let trail = if question.multi {
        vec![Trail::Text("Pick any".into(), OVERLAY2)]
    } else {
        Vec::new()
    };
    Block::Frame(
        FrameView {
            // Named for its question, so the next one rises in.
            motion: Motion::Appear,
            ..FrameView::new(id.clone(), Look::Row { pad: 0.0 })
        },
        vec![Block::Item(
            Item {
                id: format!("{id}-words").into(),
                title: question.text.clone().into(),
                title_size: Some(TEXT_SIZE),
                wrap: true,
                trail,
                ..Item::default()
            },
            Vec::new(),
        )],
    )
}

/// What was asked: the form while it waits for you, then what you answered. `showing` is the id of
/// the one waiting now; others wait unseen for their turn.
fn asked_piece(
    asked: &Asked,
    showing: Option<&str>,
    view: &View,
    p: &PanelCx<'_>,
) -> Option<Piece> {
    let faint = |words: String| {
        Piece::Quote(Text {
            color: Some(OVERLAY1),
            ..Text::new(Tone::Body, words)
        })
    };
    let count = asked.questions.len();
    match &asked.outcome {
        Outcome::Waiting => {
            if showing != Some(asked.id.as_str()) {
                return None;
            }
            let asker = Asker::Chat(asked.id.clone());
            let at = questions::step(&view.picks(&asker), &asked.questions);
            let id = asked.id.clone();
            let form = Form {
                asker,
                questions: &asked.questions,
                narrow: None,
                past: (
                    "Don’t answer".into(),
                    p.on_local::<Ai>(move |ai, _| ai.chat_answer(id.clone(), None)),
                ),
                before: Some(asked_words(asked, at)),
            };
            let name = format!("ai-chat-{}", asked.id);
            Some(Piece::Blocks(vec![questions::form(form, &name, view, p)]))
        }
        Outcome::Answered(answers) => Some(Piece::Pairs(
            asked
                .questions
                .iter()
                .enumerate()
                .map(|(index, question)| {
                    let name = question.text.clone().into();
                    match answers.get(index).filter(|answer| !answer.is_empty()) {
                        Some(answer) => (name, answer.join(", ").into(), TEXT),
                        None => (name, "Skipped".into(), OVERLAY1),
                    }
                })
                .collect(),
        )),
        Outcome::Declined => Some(faint(format!(
            "Didn’t answer {}",
            plural(count, "question", "questions")
        ))),
        Outcome::Unanswered => Some(faint(format!(
            "{}, not answered",
            plural(count, "question", "questions")
        ))),
    }
}

/// A reply's words, with what it asked where that came.
fn replied(
    line: &Line,
    body: &str,
    cited: &[Cited],
    showing: Option<&str>,
    view: &View,
    p: &PanelCx<'_>,
) -> Vec<Piece> {
    let mut shown = Vec::new();
    let mut from = 0;
    for asked in &line.asked {
        let to = asked.at.min(body.len()).max(from);
        shown.extend(pieces(&body[from..to], cited));
        shown.extend(asked_piece(asked, showing, view, p));
        from = to;
    }
    shown.extend(pieces(&body[from..], cited));
    shown
}

/// Who answered, and how long it took or that it is still writing; and, in a color of its own, that
/// it was stopped or waits for you.
fn overline(
    line: &Line,
    streaming: bool,
    waiting: bool,
    activity: Option<&str>,
) -> (String, Option<(String, u32)>) {
    let model = format!("{} · {}", model_name(line.model), effort_name(line.effort));
    if waiting {
        return (
            format!("{model} ·"),
            Some(("waiting for you".to_owned(), YELLOW)),
        );
    }
    match (streaming, line.stopped, line.took_ms) {
        (true, _, _) => (
            format!("{model} · {}…", activity.unwrap_or("writing")),
            None,
        ),
        (false, true, _) => (format!("{model} ·"), Some(("stopped".to_owned(), OVERLAY2))),
        (false, false, Some(took)) => (format!("{model} · {:.1}s", took as f64 / 1000.0), None),
        (false, false, None) => (model, None),
    }
}

/// Your question with Copy under it, and Edit on the last; they show on the last, and on any other
/// the pointer came onto, while nothing is on its way or being edited.
fn mine(chat: &Chat, view: &View, index: usize, line: &Line, p: &PanelCx<'_>) -> Turn {
    let last = chat.lines.iter().rposition(|line| line.mine) == Some(index);
    let mut actions = Vec::new();
    if last {
        let text = line.text.clone();
        actions.push((
            "Edit".into(),
            p.on_local::<Ai>(move |_, view| view.edit(index, text.clone())),
        ));
    }
    actions.push(("Copy".into(), copier(line.text.clone())));
    if index + 1 == chat.lines.len() && chat.error.is_some() {
        actions.push(("Retry".into(), p.call::<Ai>(Ai::chat_retry)));
    }
    Turn::Mine {
        text: Text::new(Tone::Reading, line.text.clone()),
        actions,
        shown: !chat.busy && view.editing.is_none() && (last || view.hovered_mine == Some(index)),
        on_hover: Some(p.on_local::<Ai>(move |_, view| view.hovered_mine = Some(index))),
    }
}

fn turns(chat: &Chat, view: &View, p: &PanelCx<'_>) -> Vec<Turn> {
    let count = chat.lines.len();
    let showing = chat.waiting().map(|asked| asked.id.as_str());
    let mut turns: Vec<Turn> = chat
        .lines
        .iter()
        .enumerate()
        .map(|(index, line)| {
            if line.mine {
                return mine(chat, view, index, line, p);
            }
            let last = index + 1 == count;
            let coming = chat.busy && last;
            let waiting = coming && showing.is_some();
            let streaming = coming && !waiting;
            let mut actions = Vec::new();
            if !coming {
                actions.push(("Copy".into(), copier(markdown::plain(&line.text))));
                if last && chat.error.is_some() {
                    actions.push(("Retry".into(), p.call::<Ai>(Ai::chat_retry)));
                }
                if last && !chat.busy {
                    actions.push(("Terminal".into(), p.call::<Ai>(Ai::chat_hand_off)));
                }
            }
            let (body, cited) = cite::split(&line.text);
            let sources = cited
                .iter()
                .map(|source| {
                    let url = source.url.clone();
                    Source {
                        label: source.site.clone().into(),
                        on_click: on(move |_| launch::open(&url, "Browser")),
                    }
                })
                .collect();
            let (said, after) = overline(line, streaming, waiting, chat.activity.as_deref());
            Turn::Theirs {
                overline: said.into(),
                after: after.map(|(words, tint)| (words.into(), tint)),
                detail: detail(&line.steps, p),
                pieces: replied(line, body, &cited, showing, view, p),
                streaming,
                actions,
                sources,
                source_tint: TEAL,
            }
        })
        .collect();
    if chat.busy && chat.lines.last().is_some_and(|line| line.mine) {
        let (model, effort) = chat
            .lines
            .last()
            .map_or((chat.model, chat.effort), |line| (line.model, line.effort));
        turns.push(Turn::Waiting {
            overline: format!(
                "{} · {} · {}…",
                model_name(model),
                effort_name(effort),
                chat.activity.as_deref().unwrap_or("thinking")
            )
            .into(),
        });
    }
    turns
}

/// What the welcome says under its title.
const ABOUT: &str = "Quick answers that can search the web. Nothing is kept: it clears with New \
chat or after 10 quiet minutes, unless you continue it in a terminal.";

/// The keys that are not obvious, each named in a stronger color.
fn keys_line() -> Text {
    let parts: [(&str, bool); 6] = [
        ("↑", true),
        (" edits your last question · ", false),
        ("Esc", true),
        (" stops a reply · ", false),
        ("Shift+Enter", true),
        (" starts a new line", false),
    ];
    let mut words = String::new();
    let mut spans = Vec::new();
    for (part, key) in parts {
        let start = words.len();
        words.push_str(part);
        if key {
            let style = TextStyle {
                bold: true,
                color: Some(SUBTEXT0),
                ..TextStyle::default()
            };
            spans.push((start..words.len(), style));
        }
    }
    Text {
        spans,
        ..Text::new(Tone::Caption(OVERLAY2), words)
    }
}

/// Something going on, as a row that fills the field with its question.
fn offer_row(index: usize, offer: &Offer, worded: Option<&String>, p: &PanelCx<'_>) -> Block {
    let (mark, tint) = match &offer.look {
        Marked::Glyph(key, tint) => (
            p.glyph(key).map(|path| Mark::Glyph(path, *tint)),
            Some(*tint),
        ),
        Marked::Icon(path) => (Some(Mark::Image(path.clone())), None),
        Marked::Letter(name) => (Some(Mark::Letter(name.clone().into(), OVERLAY2)), None),
    };
    let question = match (offer.open, worded) {
        (false, Some(worded)) => worded.clone(),
        _ => offer.question.clone(),
    };
    let title = if offer.open {
        format!("{} …", question.trim_end())
    } else {
        question.clone()
    };
    Block::Frame(
        FrameView {
            id: format!("ai-chat-offer-{index}").into(),
            look: Look::Inset,
            on_click: Some(p.on_local::<Ai>(move |_, view| view.fill(question.clone()))),
            on_hover: None,
            on_dismiss: None,
            countdown: None,
            selected: false,
            motion: Motion::Still,
            shown_height: None,
            min_height: None,
        },
        vec![Block::Item(
            Item {
                id: format!("ai-chat-offer-item-{index}").into(),
                lead: Some(Lead {
                    mark,
                    tint,
                    ..Default::default()
                }),
                overline: Some(offer.from.clone().into()),
                title: title.into(),
                trail: vec![Trail::Faint(
                    if offer.open { "Write" } else { "Ask" }.into(),
                )],
                ..Default::default()
            },
            Vec::new(),
        )],
    )
}

fn backend_look(backend: Backend) -> (state::Source, u32, &'static str) {
    match backend {
        Backend::Claude => (state::Source::Claude, PEACH, "Claude"),
        Backend::Agy => (state::Source::Agy, BLUE, "Antigravity"),
    }
}

/// What an empty chat shows: the mark, what it is for, what is going on as questions to ask,
/// ways to start, and the keys that are not obvious, rising in one after another.
fn welcome(ai: &Ai, chat: &Chat, view: &View, p: &PanelCx<'_>) -> Vec<Block> {
    let settings = ai.settings.get();
    let settings = &settings.chat;
    let windows = compositor::windows();
    let window = windows.first();
    let offers = context::offers(window, p.suggestions(), &settings.ignore_apps);
    let unworded: Vec<String> = offers
        .iter()
        .filter(|offer| !offer.open && !chat.worded.contains_key(&offer.about))
        .map(|offer| offer.about.clone())
        .collect();
    if settings.word_suggestions && !unworded.is_empty() {
        ai.chat_word(unworded);
    }
    let focused = window
        .filter(|window| !window.class.is_empty())
        .map(|window| (window.class.as_str(), context::kind(&window.class)));
    let starters = starters::shown(settings, focused, view.opens)
        .into_iter()
        .map(|starter| {
            let glyph = match starter.glyph {
                Glyph::Key(key) => p.glyph(key),
                Glyph::Path(path) => Some(path),
                Glyph::None => None,
            };
            let fill = starter.fill;
            IconButton {
                glyph,
                color: Some(starter.tint),
                ..IconButton::text(
                    starter.label,
                    false,
                    p.on_local::<Ai>(move |_, view| view.fill(fill.clone())),
                )
            }
        })
        .collect();
    let mut parts = vec![Block::Text(Text::new(Tone::Body, ABOUT))];
    if !offers.is_empty() {
        parts.push(Block::Rows(
            offers
                .iter()
                .enumerate()
                .map(|(index, offer)| offer_row(index, offer, chat.worded.get(&offer.about), p))
                .collect(),
        ));
    }
    parts.push(Block::Buttons(ButtonRow {
        lead: None,
        fill: false,
        labels: true,
        buttons: starters,
        compact: true,
        indent: 0.0,
        menu: None,
        end: false,
    }));
    parts.push(Block::Text(keys_line()));
    let (source, tint, name) = backend_look(model_backend(chat.model));
    vec![Block::Item(
        Item {
            id: "ai-chat-welcome".into(),
            lead: Some(Lead {
                mark: Some(Mark::Glyph(harness::glyph(source).to_path_buf(), tint)),
                tint: Some(tint),
                size: Some(LEAD),
                top: true,
                ..Default::default()
            }),
            overline: Some(name.into()),
            title: "Ask something quick".into(),
            ..Default::default()
        },
        vec![Block::Staggered {
            glides: false,
            blocks: parts,
        }],
    )]
}

fn choices(names: impl Iterator<Item = &'static str>) -> Vec<Choice> {
    names
        .map(|name| Choice {
            label: name.into(),
            glyph: None,
            detail: None,
            swatch: None,
        })
        .collect()
}

/// Which model answers next, and how hard it thinks.
pub(in crate::features::ai) fn picks(state: &State, view: &View, p: &PanelCx<'_>) -> Vec<Dropdown> {
    let chat = &state.chat;
    let selected_model = chat.model.min(MODELS.len() - 1);
    let efforts = &EFFORTS[..MODELS[selected_model].efforts];
    let model = Dropdown {
        id: "ai-chat-model".into(),
        choices: MODELS
            .iter()
            .map(|model| Choice {
                label: model.name.into(),
                glyph: Some(harness::glyph(model.backend.source()).to_path_buf()),
                detail: Some(model.backend.source().name().into()),
                swatch: None,
            })
            .collect(),
        selected: Some(selected_model),
        open: view.picking_model,
        height: Some(tabs::STRIP_H),
        on_toggle: p.on_local::<Ai>(|_, view| {
            view.picking_model = !view.picking_model;
            view.picking_effort = false;
        }),
        on_select: p.on_local_with::<Ai, usize>(|ai, view, index| {
            view.picking_model = false;
            ai.chat_model(index.min(MODELS.len() - 1));
        }),
    };
    let max_effort = efforts.len() - 1;
    let effort = Dropdown {
        id: "ai-chat-effort".into(),
        choices: choices(efforts.iter().map(|(name, _)| *name)),
        selected: Some(chat.effort.min(max_effort)),
        open: view.picking_effort,
        height: Some(tabs::STRIP_H),
        on_toggle: p.on_local::<Ai>(|_, view| {
            view.picking_effort = !view.picking_effort;
            view.picking_model = false;
        }),
        on_select: p.on_local_with::<Ai, usize>(move |ai, view, index| {
            view.picking_effort = false;
            ai.chat_effort(index.min(max_effort));
        }),
    };
    vec![model, effort]
}

pub(in crate::features::ai) fn panel(
    ai: &Ai,
    state: &State,
    view: &View,
    p: &PanelCx<'_>,
) -> (Vec<Button>, Vec<Block>) {
    let chat = &state.chat;
    let buttons =
        vec![Button::new("New chat", p.call::<Ai>(Ai::chat_new)).enabled(!chat.lines.is_empty())];
    let error = chat
        .error
        .as_ref()
        .map(|error| Block::caption(error.clone(), RED));
    // The turns sit on the panel itself; only the welcome has a card.
    let mut blocks = if chat.lines.is_empty() {
        let mut welcome = welcome(ai, chat, view, p);
        welcome.extend(error);
        vec![Block::Card(None, card::Size::Full, welcome)]
    } else {
        let transcript_backend = chat.lines.iter().rev().find(|line| !line.mine).map_or_else(
            || model_backend(chat.model),
            |line| model_backend(line.model),
        );
        let (source, tint, _) = backend_look(transcript_backend);
        let mut blocks = vec![Block::Transcript(Transcript {
            turns: turns(chat, view, p),
            glyph: Some(harness::glyph(source).to_path_buf()),
            color: tint,
            appear_from: view.seen_lines,
            faded_from: view.editing,
        })];
        blocks.extend(error);
        blocks
    };
    let (_, _, name) = backend_look(model_backend(chat.model));
    let written = !view.draft.trim().is_empty();
    let waiting = chat.waiting();
    // While it waits for you there is nothing to watch or stop, only something to answer.
    let working = chat.busy && waiting.is_none();
    let on_send = match waiting {
        _ if working || !written => None,
        Some(asked) => {
            let asked = asked.clone();
            Some(p.on_local::<Ai>(move |ai, view| keys::reply(ai, view, &asked)))
        }
        None => Some(p.on_local::<Ai>(keys::send)),
    };
    blocks.push(Block::Input(InputView {
        text: typed(view, p).into(),
        placeholder: if waiting.is_some() {
            "Or type your own answer…".into()
        } else {
            format!("Ask {name}…").into()
        },
        max_lines: INPUT_LINES,
        send_glyph: p.glyph("ai-send"),
        on_send,
        busy: working,
        on_stop: working.then(|| p.call::<Ai>(Ai::chat_stop)),
        focused: true,
        on_focus: None,
        ..Default::default()
    }));
    (buttons, blocks)
}
