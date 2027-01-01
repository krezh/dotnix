//! What a tooltip shows, in the one shape every tooltip has: a name with its glyph, a quiet note and
//! its state, over rows that each join a label to its value with a bar in the value's color. There is
//! no way to give one plain text; `STYLE.md` says which part takes what.

use std::path::{Path, PathBuf};

use crate::{panel::SharedString, theme::SUBTEXT0};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Tooltip {
    groups: Vec<Group>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Group {
    glyph: Option<(PathBuf, u32)>,
    name: SharedString,
    note: SharedString,
    pills: Vec<Pill>,
    rows: Vec<Row>,
    /// Its one row stands in the heading's place, led by the glyph.
    single: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pill {
    pub text: SharedString,
    pub color: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Figure {
    Text(SharedString, u32),
    Pill(Pill),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    label: SharedString,
    color: u32,
    value: SharedString,
    tinted: bool,
    figure: Option<Figure>,
    detail: SharedString,
    percent: Option<u8>,
    apart: bool,
}

impl Tooltip {
    /// Names what is under the pointer. A state, a count or a second fact goes in a part of its own.
    pub fn named(name: impl Into<SharedString>) -> Self {
        Self::of(Group {
            name: name.into(),
            ..Group::default()
        })
    }

    /// One fact on one line, its label as strong as a name.
    pub fn fact(row: Row) -> Self {
        Self::of(Group {
            rows: vec![row],
            single: true,
            ..Group::default()
        })
    }

    /// Rows alone, where what they are about is named beside them, such as a chart's.
    pub fn reading(rows: Vec<Row>) -> Self {
        Self::of(Group {
            rows,
            ..Group::default()
        })
    }

    fn of(group: Group) -> Self {
        Self {
            groups: vec![group],
        }
    }

    fn change(mut self, change: impl FnOnce(&mut Group)) -> Self {
        if let Some(group) = self.groups.last_mut() {
            change(group);
        }
        self
    }

    /// In the feature's color, or gray while it is off.
    pub fn glyph(self, path: Option<&Path>, color: u32) -> Self {
        self.change(|group| group.glyph = path.map(|path| (path.to_path_buf(), color)))
    }

    /// A small fact beside the name.
    pub fn note(self, note: impl Into<SharedString>) -> Self {
        self.change(|group| group.note = note.into())
    }

    /// How it stands, at the right edge.
    pub fn pill(self, text: impl Into<SharedString>, color: u32) -> Self {
        self.change(|group| group.pills.push(Pill::new(text, color)))
    }

    pub fn row(self, row: Row) -> Self {
        self.rows([row])
    }

    pub fn rows(self, rows: impl IntoIterator<Item = Row>) -> Self {
        self.change(|group| group.rows.extend(rows))
    }

    /// Rows set a little apart from those before them.
    pub fn apart(self, rows: impl IntoIterator<Item = Row>) -> Self {
        self.change(|group| {
            let first = group.rows.len();
            group.rows.extend(rows);
            if let Some(row) = group.rows.get_mut(first) {
                row.apart = first > 0;
            }
        })
    }

    /// Everything of `other` below a rule, such as the next account.
    pub fn and(mut self, other: Self) -> Self {
        self.groups.extend(other.groups);
        self
    }

    pub fn groups(&self) -> &[Group] {
        &self.groups
    }

    pub fn is_empty(&self) -> bool {
        self.groups
            .iter()
            .all(|group| group.name.is_empty() && group.rows.is_empty())
    }
}

impl Group {
    pub fn mark(&self) -> Option<(&Path, u32)> {
        self.glyph
            .as_ref()
            .map(|(path, color)| (path.as_path(), *color))
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn aside(&self) -> &str {
        &self.note
    }

    pub fn pills(&self) -> &[Pill] {
        &self.pills
    }

    pub fn rows(&self) -> &[Row] {
        &self.rows
    }

    pub fn single(&self) -> bool {
        self.single
    }
}

impl Pill {
    fn new(text: impl Into<SharedString>, color: u32) -> Self {
        Self {
            text: text.into(),
            color,
        }
    }
}

impl Row {
    /// What it is, and what stands on the other side of the bar. `color` says how the value stands,
    /// or is the one its kind has everywhere.
    pub fn new(label: impl Into<SharedString>, color: u32, value: impl Into<SharedString>) -> Self {
        Self {
            label: label.into(),
            color,
            value: value.into(),
            tinted: false,
            figure: None,
            detail: SharedString::default(),
            percent: None,
            apart: false,
        }
    }

    /// How much of something is used, the share drawn beside it.
    pub fn meter(
        label: impl Into<SharedString>,
        color: u32,
        value: impl Into<SharedString>,
        percent: u8,
    ) -> Self {
        Self {
            percent: Some(percent.min(100)),
            ..Self::new(label, color, value).tinted()
        }
    }

    /// Draws the value in the bar's color, such as a level.
    pub fn tinted(mut self) -> Self {
        self.tinted = true;
        self
    }

    /// At the right edge, such as how loud a device is.
    pub fn figure(mut self, text: impl Into<SharedString>, color: u32) -> Self {
        let text = text.into();
        self.figure = (!text.is_empty()).then_some(Figure::Text(text, color));
        self
    }

    /// A second fact at the right edge.
    pub fn quiet(self, text: impl Into<SharedString>) -> Self {
        self.figure(text, SUBTEXT0)
    }

    /// A state at the right edge.
    pub fn pill(mut self, text: impl Into<SharedString>, color: u32) -> Self {
        self.figure = Some(Figure::Pill(Pill::new(text, color)));
        self
    }

    /// A quieter line under the value, for what the right edge has no room for.
    pub fn detail(mut self, text: impl Into<SharedString>) -> Self {
        self.detail = text.into();
        self
    }

    pub fn label(&self) -> &str {
        &self.label
    }

    pub fn color(&self) -> u32 {
        self.color
    }

    pub fn value(&self) -> &str {
        &self.value
    }

    pub fn is_tinted(&self) -> bool {
        self.tinted
    }

    pub fn end(&self) -> Option<&Figure> {
        self.figure.as_ref()
    }

    pub fn under(&self) -> &str {
        &self.detail
    }

    pub fn percent(&self) -> Option<u8> {
        self.percent
    }

    pub fn is_apart(&self) -> bool {
        self.apart
    }
}

#[cfg(test)]
impl Figure {
    pub fn text(&self) -> &str {
        match self {
            Self::Text(text, _) | Self::Pill(Pill { text, .. }) => text,
        }
    }

    pub fn color(&self) -> u32 {
        match self {
            Self::Text(_, color) | Self::Pill(Pill { color, .. }) => *color,
        }
    }
}

#[cfg(test)]
#[path = "tooltip_test.rs"]
mod tests;
