//! A bar widget as data: what it shows and what answers the pointer. The frontend draws it.

use std::{
    cell::Cell,
    path::{Path, PathBuf},
    rc::Rc,
};

use crate::{
    drawing::Drawing,
    menu::MenuIcon,
    panel::{SharedString, Ui},
    picture::Picture,
    tooltip::Tooltip,
};

/// Where the pointer is across the island's surface.
#[derive(Clone, Copy)]
pub struct Pointer {
    pub x: f32,
}

pub type Press = Rc<dyn Fn(Pointer, &mut dyn Ui)>;

/// Called with how far it scrolled, in notches and parts of one.
pub type Scroll = Rc<dyn Fn(f32, &mut dyn Ui)>;

/// Takes the whole notches out of what has scrolled so far, leaving the rest for the next.
pub fn notches(scrolled: &Cell<f32>, delta: f32) -> i32 {
    let total = scrolled.get() + delta;
    let steps = total.trunc();
    scrolled.set(total - steps);
    steps as i32
}

pub enum Emphasis {
    Title,
    Small,
    /// As strong as the bar's other short labels, such as counts.
    Label,
}

pub enum Frame {
    /// Clickable as a whole, showing the hover behind everything.
    Control,
    /// Only lays out what is in it.
    Row,
}

pub struct Gauge<'a> {
    pub glyph: Option<&'a Path>,
    pub glyph_color: u32,
    pub busy: bool,
    pub level: Option<f32>,
    pub level_color: u32,
}

pub enum Part {
    Glyph(PathBuf, u32),
    Picture(Picture, f32),
    Meter {
        level: Option<f32>,
        color: u32,
    },
    /// The moving border, while `true`.
    Busy(bool),
    /// Changes in place when the text does, as wide as it is with its digits at their widest so a
    /// ticking number does not move what sits beside it.
    Text {
        text: SharedString,
        emphasis: Emphasis,
    },
    /// As wide as the widest count ("88"), so the widget keeps its width as it changes.
    Count(SharedString),
    /// Takes the room left, and scrolls when the text does not fit `slot`.
    Marquee {
        text: SharedString,
        slot: f32,
    },
    Plain(SharedString),
    /// Keeps its size when what sits beside it runs out of room.
    Fixed(Box<Part>),
    /// Marks and short text side by side, in `color`.
    Cluster {
        color: u32,
        parts: Vec<Part>,
    },
    /// A count on the part's corner, in the color; with no text, a dot that does not widen it.
    Badged {
        part: Box<Part>,
        badge: Option<(SharedString, u32)>,
    },
    Pill {
        width: f32,
        height: f32,
        color: u32,
    },
    /// A pill laid over the bottom of the widget, `lift` above its edge.
    Underline {
        width: f32,
        height: f32,
        lift: f32,
        opacity: f32,
        color: u32,
    },
    Widget(BarWidget),
    Drawing(Drawing),
    /// A glimpse of what is folded away: the last two of `pictures` small and overlapped, the
    /// last in front. Each is named by its key, as a [`BarWidget::mark`] is. `swell` grows them
    /// from their middle; `glow` lights the widget's glass, from 0 to 1.
    Peek {
        pictures: Vec<(String, Picture)>,
        swell: f32,
        glow: f32,
    },
}

/// A drop of the bar's glass hanging below a widget's middle, carrying a picture, that blends into
/// the bar as it comes near it.
#[derive(Clone)]
pub struct Drip {
    /// Its middle below the bar's middle.
    pub below: f32,
    pub radius: f32,
    /// How softly it blends into the bar.
    pub blend: f32,
    pub picture: Option<Picture>,
    /// How big its picture is.
    pub side: f32,
    pub opacity: f32,
}

impl Part {
    pub fn glyph(path: &Path, color: u32) -> Self {
        Self::Glyph(path.to_path_buf(), color)
    }

    pub fn text(text: impl Into<SharedString>, emphasis: Emphasis) -> Self {
        Self::Text {
            text: text.into(),
            emphasis,
        }
    }

    pub fn plain(text: impl Into<SharedString>) -> Self {
        Self::Plain(text.into())
    }

    pub fn count(text: impl Into<SharedString>) -> Self {
        Self::Count(text.into())
    }

    pub fn marquee(text: impl Into<SharedString>, slot: f32) -> Self {
        Self::Marquee {
            text: text.into(),
            slot,
        }
    }

    pub fn fixed(self) -> Self {
        Self::Fixed(Box::new(self))
    }
}

pub struct BarWidget {
    pub frame: Frame,
    pub parts: Vec<Part>,
    pub tip: Option<Tooltip>,
    pub gap: Option<f32>,
    /// Short, strong text.
    pub small: bool,
    pub color: Option<u32>,
    pub width: Option<f32>,
    /// Sits at its start rather than its middle.
    pub start: bool,
    /// How much of its width it takes, and of the gap before it, as it comes and goes.
    pub share: Option<f32>,
    pub padding: Option<f32>,
    pub clip: bool,
    pub opacity: Option<f32>,
    pub on_click: Option<Press>,
    pub on_right: Option<Press>,
    pub on_middle: Option<Press>,
    pub on_scroll: Option<Scroll>,
    /// Keeps a left press from reaching what lies under it, as the click opens a menu.
    pub holds_press: bool,
    /// Shown in a droplet of its own split off the bar, rather than in the bar.
    pub droplet: bool,
    /// The line round its droplet's edge, and how strong it is from 0 to 1.
    pub rim: Option<(u32, f32)>,
    /// What its droplet shows while it rests over a fullscreen window; empty, its leading mark.
    pub rest: Vec<Part>,
    /// What it says, so its droplet resting there opens again when it changes; by default, its
    /// words, marks and colors.
    pub says: Option<u64>,
    /// Names its picture, so the island carries it across when the same key shows somewhere
    /// else, such as in a menu's row of icons.
    pub mark: Option<String>,
    /// The icons a menu it hangs shows across its top, with the menu's source.
    pub icons: Option<(String, Vec<MenuIcon>)>,
    pub drip: Option<Drip>,
}

impl BarWidget {
    pub fn new(frame: Frame) -> Self {
        Self {
            frame,
            parts: Vec::new(),
            tip: None,
            gap: None,
            small: false,
            color: None,
            width: None,
            start: false,
            share: None,
            padding: None,
            clip: false,
            opacity: None,
            on_click: None,
            on_right: None,
            on_middle: None,
            on_scroll: None,
            holds_press: false,
            droplet: false,
            rim: None,
            rest: Vec::new(),
            says: None,
            mark: None,
            icons: None,
            drip: None,
        }
    }

    pub fn mark(mut self, key: impl Into<String>) -> Self {
        self.mark = Some(key.into());
        self
    }

    pub fn icons(mut self, source: impl Into<String>, icons: Vec<MenuIcon>) -> Self {
        self.icons = Some((source.into(), icons));
        self
    }

    pub fn drip(mut self, drip: Drip) -> Self {
        self.drip = Some(drip);
        self
    }

    pub fn part(mut self, part: Part) -> Self {
        self.parts.push(part);
        self
    }

    pub fn parts(mut self, parts: impl IntoIterator<Item = Part>) -> Self {
        self.parts.extend(parts);
        self
    }

    /// Nothing without a path, as a glyph the theme lacks.
    pub fn glyph(self, path: Option<&Path>, color: u32) -> Self {
        self.parts(path.map(|path| Part::glyph(path, color)))
    }

    pub fn tip(mut self, text: impl Into<SharedString>) -> Self {
        self.tip = Some(Tooltip::text(text));
        self
    }

    pub fn tooltip(mut self, tooltip: Tooltip) -> Self {
        self.tip = Some(tooltip);
        self
    }

    pub fn gap(mut self, gap: f32) -> Self {
        self.gap = Some(gap);
        self
    }

    pub fn small(mut self) -> Self {
        self.small = true;
        self
    }

    pub fn color(mut self, color: u32) -> Self {
        self.color = Some(color);
        self
    }

    pub fn width(mut self, width: f32) -> Self {
        self.width = Some(width);
        self
    }

    pub fn share(mut self, share: f32) -> Self {
        self.share = Some(share);
        self.start = true;
        self.clip = true;
        self
    }

    pub fn start(mut self) -> Self {
        self.start = true;
        self
    }

    pub fn padding(mut self, padding: f32) -> Self {
        self.padding = Some(padding);
        self
    }

    pub fn clip(mut self) -> Self {
        self.clip = true;
        self
    }

    pub fn opacity(mut self, opacity: f32) -> Self {
        self.opacity = Some(opacity);
        self
    }

    pub fn on_click(mut self, press: Press) -> Self {
        self.on_click = Some(press);
        self
    }

    pub fn on_right(mut self, press: Press) -> Self {
        self.on_right = Some(press);
        self
    }

    pub fn on_middle(mut self, press: Press) -> Self {
        self.on_middle = Some(press);
        self
    }

    pub fn on_scroll(mut self, scroll: Scroll) -> Self {
        self.on_scroll = Some(scroll);
        self
    }

    pub fn holds_press(mut self) -> Self {
        self.holds_press = true;
        self
    }

    pub fn droplet(mut self) -> Self {
        self.droplet = true;
        self
    }

    pub fn rim(mut self, color: u32, strength: f32) -> Self {
        self.rim = (strength > 0.0).then_some((color, strength));
        self
    }

    /// What its droplet shows in place of its parts while it rests over a fullscreen window.
    pub fn rests_as(mut self, part: Part) -> Self {
        self.rest.push(part);
        self
    }

    /// Its droplet resting over a fullscreen window opens again only when `news` changes, not
    /// whenever its words or marks do, as for progress that moves all the time.
    pub fn says(mut self, news: impl std::hash::Hash) -> Self {
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        news.hash(&mut hasher);
        self.says = Some(std::hash::Hasher::finish(&hasher));
        self
    }
}

#[cfg(test)]
#[path = "bar_widget_test.rs"]
mod tests;
