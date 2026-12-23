//! What one screen shows: the glass pouring out of its bar and everything on it. Knows nothing of
//! who is asked whether the password is right, nor of Wayland.

use std::{
    path::PathBuf,
    time::{Duration, Instant},
};

use super::{
    button::Button,
    clock::Clock,
    entry::{Entry, Phase},
    field::{self, Field},
    glass_box,
    ground::Ground,
    hang::{self, APPEARS, DROP, FALL, FIELD_AFTER, FIELD_GOES, FOOT, GAP, Hung, SIDE, STEP},
    item::{COMES_AFTER, Flight, ITEMS, Item, POUR, Place, Shows, Way, send},
    pen::{Anchor, Pen, Spot, paint},
    pick::{self, Pick},
    rest::Rest,
    settings::Settings,
    title::Scroll,
};
use crate::{
    glyphs::bundled,
    gpu::{Framing, Gpu, Painter, Sheet, Splash, Sprite, glass::Glass, inside},
    math::{mix, mixed, smooth},
    picture::Picture,
    portrait::{Ink, Portrait},
    screensaver::{Face, SHADOW},
    spring::{Spring, SpringConfig},
    stage::{CONTENT_IN, CONTENT_OUT, FOLD_SPRING, SHAPE_SPRING},
    theme::{BASE, CRUST, SUBTEXT1, SURFACE_BORDER_ALPHA, SURFACE1, TEXT},
    units::plural,
};

/// How far past the screen the poured glass reaches, and its corners, on one 900 tall.
const PAST: f32 = 60.0;
const ROUND: f32 = 60.0;
/// How softly the bar's own glass blurs, in pixels.
const BAR_BLUR: f32 = 28.0;
/// The boxes come in once the glass has room for them.
const BOXES_AFTER: Duration = Duration::from_millis(120);
/// How big they are in the bar.
const BOX_FROM: (f32, f32) = (60.0, 24.0);
const SONG: ([f32; 2], [f32; 2]) = ([800.0, 812.0], [400.0, 84.0]);
const FIELD: [f32; 2] = [800.0, 532.0];
/// Room for the song's name before its buttons.
const NAME_ROOM: f32 = 178.0;
const ART_RADIUS: f32 = 13.0;
/// A bar for a screen without one to grow out of.
const NO_BAR: (f32, [f32; 2]) = (6.0, [576.0, 38.0]);
/// How the screensaver gives way, and how once the glass goes back instead.
const MELT: SpringConfig = SpringConfig::new(34.0, 11.7, 1.0);
const MELT_FAST: SpringConfig = SpringConfig::new(900.0, 60.0, 1.0);
/// How far below its place the field starts then, and the rest.
const RISES: f32 = 108.0;
const REST_RISES: f32 = 40.0;
/// How much of the way the field has left the rest is held from its place, and at most how far.
const SWAYS: f32 = 0.5;
const SWAYS_MOST: f32 = 54.0;
/// What the foot of the glass passes is gone within so many pixels.
const AT_FOOT: f32 = 6.0;
/// The square the boot splash leaves, which a login screen pours out of: its sides and its corners.
/// `island-plymouth/frames.py` draws it in the same place.
const SQUARE: [f32; 4] = [752.0, 382.0, 848.0, 478.0];
const SQUARE_ROUND: f32 = 20.0;
/// How long the time shows in it, in seconds, before it pours.
const SQUARE_HOLDS: f32 = 0.2;
/// How far down the time, the date and the field start in it, and how big: the field's width.
const SQUARE_CLOCK: (f32, f32) = (430.0, 0.165);
const SQUARE_DATE: (f32, f32) = (434.0, 0.5);
const SQUARE_FIELD: (f32, f32) = (436.0, 120.0);
/// What the field holds comes in after the field does.
const WORDS_AFTER: Duration = Duration::from_millis(200);
/// How far the glass has poured, out of 1, once all of what is behind it has come.
const BEHIND_BY: f32 = 0.87;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Song {
    pub title: String,
    pub artist: String,
    pub art: Option<PathBuf>,
    pub playing: bool,
}

/// What every screen shows the same of.
pub struct Shared {
    pub entry: Entry,
    pub field: Field,
    pub clock: Clock,
    /// Kept as it was once nothing plays, while it fades.
    pub song: Song,
    pub has_song: bool,
    pub missed: u64,
    pub grace: Duration,
    pub settings: Settings,
}

impl Shared {
    fn shows(&self) -> Shows {
        Shows {
            song: self.has_song,
            art: self.has_song && self.song.art.is_some(),
            artist: !self.song.artist.is_empty(),
            missed: self.missed > 0,
        }
    }
}

/// A box of glass growing out of the bar: its middle, its size and how much of it is there.
struct Grown {
    x: Spring,
    y: Hung,
    size: [Spring; 2],
    shown: Spring,
}

impl Grown {
    fn new([x, y, w, h]: [f32; 4]) -> Self {
        let pours = |value| Spring::new(value, POUR, 0.02);
        Self {
            x: pours(x),
            y: Hung::new(y),
            size: [pours(w), pours(h)],
            shown: Spring::new(0.0, CONTENT_IN, 0.002),
        }
    }

    /// Sends it there, going up or down as `falls`; `comes` is how it comes in, and when.
    fn aim(
        &mut self,
        [x, y, w, h]: [f32; 4],
        falls: SpringConfig,
        comes: Option<(SpringConfig, Duration)>,
        goes: SpringConfig,
        now: Instant,
    ) {
        let [wide, tall] = &mut self.size;
        for (spring, to) in [(&mut self.x, x), (wide, w), (tall, h)] {
            send(spring, to, POUR, Duration::ZERO, now);
        }
        self.y.aim(y, falls);
        match comes {
            Some((config, hold)) => send(&mut self.shown, 1.0, config, hold, now),
            None => send(&mut self.shown, 0.0, goes, Duration::ZERO, now),
        }
    }

    /// The springs of all but how high it is.
    fn springs(&mut self) -> [&mut Spring; 4] {
        let [wide, tall] = &mut self.size;
        [&mut self.x, wide, tall, &mut self.shown]
    }

    fn settle(&mut self) {
        self.y.put(self.y.to());
        for spring in self.springs() {
            spring.reset(spring.target());
        }
    }

    fn advance(&mut self, dt: f32, now: Instant) {
        for spring in self.springs() {
            spring.advance(dt, now);
        }
    }

    fn is_settled(&self) -> bool {
        let springs = [&self.x, &self.size[0], &self.size[1], &self.shown];
        self.y.is_settled() && springs.into_iter().all(Spring::is_settled)
    }

    fn middle(&self) -> (f32, f32) {
        (self.x.value(), self.y.at())
    }

    fn size(&self) -> (f32, f32) {
        let [wide, tall] = &self.size;
        (wide.value().max(0.0), tall.value().max(0.0))
    }

    fn strength(&self) -> f32 {
        self.shown.value().clamp(0.0, 1.0)
    }
}

/// Where the bar shows the song, or else the bar.
fn song_in(portrait: &Portrait) -> [f32; 4] {
    let part = portrait.parts.iter().find(|part| part.widget == "media");
    part.map_or(portrait.body, |part| part.rect)
}

/// Where a box grows from and goes back to, in the middle of `rect`.
fn boxed_in([x, y, w, h]: [f32; 4]) -> [f32; 4] {
    [x + w / 2.0, y + h / 2.0, BOX_FROM.0, BOX_FROM.1]
}

pub struct View {
    /// It has the password field and all the rest, not just the time.
    pub main: bool,
    ground: Ground,
    portrait: Portrait,
    flights: Vec<Flight>,
    buttons: Vec<Button>,
    /// The icon of what plays.
    pause: Option<PathBuf>,
    /// Left, top, right, foot and corners of the glass.
    body: [Spring; 5],
    /// How far the glass has poured, how far the windows have gone and how dark it is.
    pour: Spring,
    away: Spring,
    tint: Spring,
    field: Grown,
    /// The hover on the field.
    glass: Glass<()>,
    pointer: Option<(f32, f32)>,
    /// A press that began on the field holds it.
    held: bool,
    /// How wide the field has to be for what it says.
    wide: f32,
    song: Grown,
    /// How far the date is below the time, and the field below the date.
    gap: Spring,
    drop: Spring,
    rest: Rest,
    /// How far the screensaver has given way to it.
    melt: Spring,
    /// It is still as the screensaver left it.
    waits: bool,
    /// It came from the screensaver, so the rest follows the field.
    sways: bool,
    /// Its parts hang from each other, rather than falling out of the bar together.
    hangs: bool,
    /// The session picker, on a login screen.
    pub pick: Option<Pick>,
    /// The glass is the boot splash's, on black, until it has all poured.
    splash: bool,
    /// How many seconds the square stands still yet.
    holds: f32,
    /// How much of what is in the field shows.
    words: Spring,
}

impl View {
    pub fn new(output: &str, size: (f32, f32), portrait: Option<Portrait>, scale: f32) -> Self {
        let ground = Ground::new(size);
        let mut portrait = portrait.unwrap_or_else(|| Self::pill(output, &ground));
        let mut rest = Rest::new(output);
        rest.take(&mut portrait, scale);
        let [x, y, w, h] = portrait.body;
        let share = |config| Spring::new(0.0, config, 0.0005);
        let flights: Vec<_> = ITEMS
            .iter()
            .map(|item| Flight::new(*item, item.in_bar(&portrait, &ground)))
            .collect();
        let [clock, date] =
            [Item::Clock, Item::Date].map(|item| item.in_bar(&portrait, &ground).at.1);
        Self {
            main: false,
            pause: bundled("pause"),
            flights,
            gap: Spring::new(date - clock, GAP.0, 0.02),
            drop: Spring::new(y + h / 2.0 - date, DROP.0, 0.02),
            buttons: ITEMS
                .iter()
                .filter(|item| item.is_button())
                .map(|item| Button::new(*item))
                .collect(),
            body: [x, y, x + w, y + h, portrait.corner.0]
                .map(|value| Spring::new(value, POUR, 0.05)),
            pour: share(POUR),
            away: share(FOLD_SPRING),
            tint: Spring::new(portrait.opacity, FOLD_SPRING, 0.0005),
            wide: field::WIDTH * ground.k,
            field: Grown::new(boxed_in(portrait.body)),
            glass: Glass::default(),
            pointer: None,
            held: false,
            song: Grown::new(boxed_in(song_in(&portrait))),
            rest,
            melt: Spring::new(1.0, MELT, 0.001),
            waits: false,
            sways: false,
            hangs: false,
            pick: None,
            splash: false,
            holds: 0.0,
            words: Spring::new(1.0, CONTENT_IN, 0.002),
            ground,
            portrait,
        }
    }

    /// Where a bar would be on a screen with none.
    fn pill(output: &str, ground: &Ground) -> Portrait {
        let (top, [width, height]) = NO_BAR;
        Portrait {
            output: output.to_owned(),
            body: [(ground.size.0 - width) / 2.0, top, width, height],
            corner: (15.0, 2.0),
            opacity: 0.75,
            ..Portrait::default()
        }
    }

    /// Lays everything out for a screen `size` big, in logical pixels.
    pub fn resize(&mut self, size: (f32, f32)) {
        self.ground = Ground::new(size);
    }

    /// Takes the bar as it looks now, to show or go back to.
    pub fn redress(&mut self, mut portrait: Portrait, scale: f32) {
        self.rest.take(&mut portrait, scale);
        self.portrait = portrait;
    }

    /// Follows what `shared` says. `wallpaper` is whether there is one for the windows to leave
    /// behind.
    pub fn aim(&mut self, shared: &Shared, wallpaper: bool, now: Instant) {
        if self.waits {
            return;
        }
        let on = shared.entry.on();
        let main = self.main;
        if let Some(pick) = &mut self.pick {
            let hold = if self.splash {
                COMES_AFTER
            } else {
                Duration::ZERO
            };
            pick.show(on && main, hold, now);
        }
        self.fix_pick(&shared.entry);
        let melts = self.melts();
        self.splash &= on;
        send(&mut self.words, 1.0, CONTENT_IN, WORDS_AFTER, now);
        let shows = shared.shows();
        let (portrait, ground) = (&self.portrait, &self.ground);
        for flight in &mut self.flights {
            let home = flight.item.in_bar(portrait, ground);
            let place = if on {
                flight.item.on_lock(ground, self.main, portrait, shows)
            } else {
                home
            };
            let way = Way {
                on,
                hidden: home.shown == 0.0,
                melts,
            };
            flight.aim(place, way, now);
        }
        self.sways &= on;
        self.hangs = self.sways || !on;
        let k = ground.k;
        let (width, height) = ground.size;
        let body = if on {
            [
                -PAST * k,
                -PAST * k,
                width + PAST * k,
                height + PAST * k,
                ROUND * k,
            ]
        } else {
            let [x, y, w, h] = portrait.body;
            [x, y, x + w, y + h, portrait.corner.0]
        };
        let ways = [SIDE, POUR, SIDE, FOOT, POUR];
        for ((spring, value), way) in self.body.iter_mut().zip(body).zip(ways) {
            send(spring, value, way, Duration::ZERO, now);
        }
        let share = |on: bool| f32::from(u8::from(on));
        send(&mut self.pour, share(on), POUR, Duration::ZERO, now);
        let gone = share(on && wallpaper);
        send(&mut self.away, gone, FOLD_SPRING, Duration::ZERO, now);
        let tint = if on {
            shared.settings.tint
        } else {
            portrait.opacity
        };
        send(&mut self.tint, tint, FOLD_SPRING, Duration::ZERO, now);
        if melts {
            self.melt.retarget(1.0, if on { MELT } else { MELT_FAST });
        }
        let boxed = |[x, y]: [f32; 2], [w, h]: [f32; 2]| {
            let at = ground.middle(x, y);
            [at.0, at.1, w * k, h * k]
        };
        let main = on && self.main;
        let mut field = boxed(FIELD, [field::WIDTH, field::HEIGHT]);
        field[2] = self.wide.max(field[2]);
        let home = boxed_in(portrait.body);
        let comes = |shown: bool, after: Duration| {
            let comes = if melts {
                (APPEARS, after)
            } else {
                (CONTENT_IN, BOXES_AFTER)
            };
            shown.then_some(comes)
        };
        let way = |(comes, goes)| if on { comes } else { goes };
        let falls = |ways| if on && !melts { FALL } else { way(ways) };
        if self.splash {
            send(&mut self.field.size[0], field[2], FALL, Duration::ZERO, now);
        }
        self.field.aim(
            if main { field } else { home },
            falls(hang::FIELD),
            comes(main, FIELD_AFTER),
            FIELD_GOES,
            now,
        );
        let song = main && shows.song;
        let to = if main {
            boxed(SONG.0, SONG.1)
        } else {
            boxed_in(song_in(portrait))
        };
        self.song.aim(
            to,
            falls((hang::tail(0), POUR)),
            comes(song, hang::appears_after(0)),
            CONTENT_OUT,
            now,
        );
        let [clock, date] = [Item::Clock, Item::Date].map(|item| self.flight(item).y.to());
        let drop = self.field.y.to() - date;
        send(&mut self.gap, date - clock, way(GAP), Duration::ZERO, now);
        send(&mut self.drop, drop, way(DROP), Duration::ZERO, now);
        self.rest.aim(on, now);
    }

    /// Is all where it is going, as on a screen plugged in while locked.
    pub fn settle(&mut self) {
        for flight in &mut self.flights {
            flight.settle();
        }
        let body = self.body.iter_mut();
        for spring in body.chain([
            &mut self.pour,
            &mut self.away,
            &mut self.tint,
            &mut self.gap,
            &mut self.drop,
        ]) {
            spring.reset(spring.target());
        }
        self.field.settle();
        self.song.settle();
        self.rest.settle();
    }

    /// Starts as the screensaver leaves the screen: the glass over all of it already, and the
    /// time where `face` has it. Nothing moves before [`Self::rise`].
    pub fn take_over(&mut self, shared: &Shared, face: Option<&Face>, now: Instant) {
        self.aim(shared, true, now);
        self.settle();
        let k = self.ground.k;
        for flight in &mut self.flights {
            let seen = face.and_then(|face| match flight.item {
                Item::Clock => Some((face.time, face.time_size)),
                Item::Date => Some((face.date, face.date_size)),
                _ => None,
            });
            let place = flight.place();
            flight.put(match seen {
                Some((at, size)) => Place {
                    at,
                    by: size / (flight.item.size() * k),
                    shown: 1.0,
                },
                None => Place {
                    at: (place.at.0, place.at.1 + REST_RISES * k),
                    shown: 0.0,
                    ..place
                },
            });
        }
        for (grown, below) in [(&mut self.field, RISES), (&mut self.song, REST_RISES)] {
            grown.shown.reset(0.0);
            grown.y.put(grown.y.to() + below * k);
        }
        let [clock, date] = [Item::Clock, Item::Date].map(|item| self.flight(item).y.at());
        self.gap.reset(date - clock);
        self.drop.reset(self.field.y.at() - date);
        self.sways = true;
        self.hangs = true;
        self.melt.reset(0.0);
        self.waits = true;
    }

    /// Starts as the square the boot splash leaves on black, with the time coming in on it. Nothing
    /// pours out of it before [`Self::rise`].
    pub fn arrive(&mut self, shared: &Shared, now: Instant) {
        self.aim(shared, true, now);
        self.settle();
        if let Some(pick) = &mut self.pick {
            pick.show(false, Duration::ZERO, now);
        }
        let ground = self.ground;
        let k = ground.k;
        for flight in &mut self.flights {
            let place = flight.place();
            let (at, by) = match flight.item {
                Item::Clock => (ground.middle(800.0, SQUARE_CLOCK.0), SQUARE_CLOCK.1),
                Item::Date => (ground.middle(800.0, SQUARE_DATE.0), SQUARE_DATE.1),
                _ => (place.at, place.by),
            };
            flight.put(Place { at, by, shown: 0.0 });
            if flight.item == Item::Clock {
                flight.appear();
            }
        }
        let (y, wide) = SQUARE_FIELD;
        self.field.shown.reset(0.0);
        self.field.y.put(ground.middle(800.0, y).1);
        self.field.size[0].reset(wide * k);
        self.words.reset(0.0);
        let [left, top, right, foot] = SQUARE;
        let (left, top) = ground.middle(left, top);
        let (right, foot) = ground.middle(right, foot);
        let square = [left, top, right, foot, SQUARE_ROUND * k];
        for (spring, value) in self.body.iter_mut().zip(square) {
            spring.reset(value);
        }
        self.pour.reset(0.0);
        self.sways = false;
        self.hangs = false;
        self.waits = true;
        self.splash = true;
        self.holds = SQUARE_HOLDS;
    }

    fn flight(&self, item: Item) -> &Flight {
        // Every item has one.
        let index = ITEMS.iter().position(|other| *other == item);
        &self.flights[index.unwrap_or_default()]
    }

    /// Moves everything up or down by one step, each after what it hangs from.
    fn hang(&mut self, dt: f32, now: Instant) {
        self.gap.advance(dt, now);
        self.drop.advance(dt, now);
        let mut above = None;
        for (item, below) in [(Item::Clock, &self.gap), (Item::Date, &self.drop)] {
            let Some(flight) = self.flights.iter_mut().find(|flight| flight.item == item) else {
                continue;
            };
            flight.y.fall(above, dt, now);
            let still = !self.hangs || flight.y.is_there() && below.is_settled();
            above = (!still).then(|| flight.y.at() + below.value());
        }
        self.field.y.fall(above, dt, now);
        let sway = (self.sways && self.main && !self.field.y.is_there()).then(|| {
            let left = (self.field.y.at() - self.field.y.to()) * SWAYS;
            let most = SWAYS_MOST * self.ground.k;
            left.clamp(-most, most)
        });
        let tied = |flight: &&mut Flight| !matches!(flight.item, Item::Clock | Item::Date);
        let flights = self.flights.iter_mut().filter(tied);
        for hung in flights
            .map(|flight| &mut flight.y)
            .chain([&mut self.song.y])
        {
            hung.fall(sway.map(|sway| hung.to() + sway), dt, now);
        }
    }

    /// How much of something as `tall` shows at `y`, none of it past the foot of the glass.
    fn inside(&self, y: f32, tall: f32) -> f32 {
        ((self.body[3].value() - y - tall / 2.0) / AT_FOOT).clamp(0.0, 1.0)
    }

    /// How much what is behind the glass flows.
    pub fn flows(&self) -> f32 {
        self.pour.value().clamp(0.0, 1.0) * self.melted()
    }

    /// Lets the screensaver give way; whether it was still to.
    pub fn rise(&mut self) -> bool {
        if self.holds > 0.0 {
            return false;
        }
        std::mem::take(&mut self.waits)
    }

    fn melts(&self) -> bool {
        self.melt.value() < 1.0
    }

    /// How far the screensaver has given way to it.
    pub fn melted(&self) -> f32 {
        self.melt.value().clamp(0.0, 1.0)
    }

    pub fn advance(&mut self, dt: f32, now: Instant) {
        self.holds = (self.holds - dt).max(0.0);
        if !self.waits {
            let steps = (dt / STEP).ceil().max(1.0);
            for _ in 0..steps as u32 {
                self.hang(dt / steps, now);
            }
        }
        for flight in &mut self.flights {
            flight.advance(dt, now);
        }
        for button in &mut self.buttons {
            button.advance(dt, now);
        }
        for spring in self.body.iter_mut().chain([
            &mut self.pour,
            &mut self.away,
            &mut self.tint,
            &mut self.melt,
            &mut self.words,
        ]) {
            spring.advance(dt, now);
        }
        let poured = self.body.iter().chain([&self.pour]).all(Spring::is_settled);
        self.splash &= self.waits || !poured;
        if let Some(pick) = &mut self.pick {
            pick.advance(dt, now);
        }
        self.field.advance(dt, now);
        self.song.advance(dt, now);
        self.glass.advance(dt, now);
        self.rest.advance(dt, now);
    }

    pub fn is_settled(&self) -> bool {
        self.flights.iter().all(Flight::is_settled)
            && self.buttons.iter().all(Button::is_settled)
            && self.body.iter().all(Spring::is_settled)
            && self.pour.is_settled()
            && self.away.is_settled()
            && self.tint.is_settled()
            && self.melt.is_settled()
            && self.gap.is_settled()
            && self.drop.is_settled()
            && self.field.is_settled()
            && self.glass.is_settled()
            && self.song.is_settled()
            && self.rest.is_settled()
            && self.words.is_settled()
            && self.holds == 0.0
            && self.pick.as_ref().is_none_or(Pick::is_settled)
    }

    /// Back in the bar, so near that the real one can take over.
    pub fn landed(&self) -> bool {
        self.pour.value() < 0.004
            && self.away.value() < 0.01
            && self.flights.iter().all(Flight::landed)
            && self
                .body
                .iter()
                .all(|spring| (spring.value() - spring.target()).abs() < 1.0)
    }

    pub fn away(&self) -> f32 {
        self.away.value().clamp(0.0, 1.0)
    }

    /// The glass as it is now, in a screen's own pixels.
    pub fn sheet(&self, settings: &Settings, scale: f32) -> Sheet {
        let p = self.pour.value().clamp(0.0, 1.0);
        let [x, y, right, foot, radius] =
            std::array::from_fn(|index| self.body[index].value() * scale);
        let [r, g, b] = crate::math::rgb(BASE);
        let portrait = &self.portrait;
        let blur = settings.blur * self.ground.k;
        let splash = self.splash.then(|| Splash {
            behind: smooth(0.0, BEHIND_BY, p),
            unit: self.ground.k * scale,
        });
        Sheet {
            body: [x, y, (right - x).max(1.0), (foot - y).max(1.0)],
            drops: portrait
                .drops
                .iter()
                .map(|drop| drop.map(|side| side * scale))
                .collect(),
            corner: (
                radius,
                if self.splash {
                    2.0
                } else {
                    mix(portrait.corner.1, 4.0, p)
                },
            ),
            tint: self.tint.value().clamp(0.0, 1.0),
            color: [r, g, b],
            present: if portrait.shown {
                1.0
            } else {
                smooth(0.0, 0.1, p)
            },
            blur: if self.splash {
                blur
            } else {
                mix(BAR_BLUR, blur, p)
            } * scale,
            own: smooth(0.0, 0.15, p),
            border: (
                portrait.border,
                paint(SURFACE1, f32::from(SURFACE_BORDER_ALPHA) / 255.0),
            ),
            shadow: portrait.shadow,
            splash,
        }
    }

    pub fn draw(
        &mut self,
        shared: &Shared,
        (painter, gpu): (&mut Painter, &Gpu),
        scale: f32,
        now: Instant,
        out: &mut Vec<Sprite>,
    ) {
        let p = self.pour.value().clamp(0.0, 1.0);
        let k = self.ground.k;
        if self.portrait.shown {
            self.rest.draw(p, painter, gpu, out);
        }
        let (w, h) = self.song.size();
        let (x, y) = self.song.middle();
        let rect = [x - w / 2.0, y - h / 2.0, w, h];
        glass_box::draw(rect, field::RADIUS * k, self.song.strength(), k, out);
        let mut pen = Pen {
            painter,
            gpu,
            scale,
            out,
        };
        if self.main && shared.entry.on() && !self.waits {
            let says = shared.entry.says(now);
            self.wide = field::width_for(says.as_deref(), k, &mut pen);
            let [width, _] = &mut self.field.size;
            if (width.target() - self.wide).abs() > 0.5 {
                width.retarget(self.wide, SHAPE_SPRING);
            }
        }
        let grace = shared.entry.grace(now).map_or(0.0, |left| {
            left.as_secs_f32() / shared.grace.as_secs_f32().max(0.001)
        });
        let over = self.over_field();
        let (rect, radius) = shared
            .field
            .shape(self.field.middle(), self.field.size(), k);
        let strength =
            self.field.strength() * self.inside(self.field.middle().1, self.field.size().1);
        self.glass.begin(self.pointer);
        let bare = Sprite::shape(rect, [0.0; 4], radius, glass_box::POWER);
        let hover = self.glass.lit((), None, bare, over, self.held);
        self.glass.finish();
        shared.field.draw(
            self.field.middle(),
            self.field.size(),
            (strength, self.words.value().clamp(0.0, 1.0), grace),
            (k, now),
            hover,
            &mut pen,
        );
        for index in 0..self.flights.len() {
            self.draw_item(index, shared, (p, now), &mut pen);
        }
        if self.main {
            let (_, middle) = self.ground.bottom_left(pick::AT.0, pick::AT.1);
            let shown = self.inside(middle, pick::CHIP_H * k);
            if let Some(pick) = &mut self.pick {
                pick.draw(shown, &self.ground, &mut pen);
            }
        }
    }

    fn draw_item(
        &mut self,
        index: usize,
        shared: &Shared,
        (p, now): (f32, Instant),
        pen: &mut Pen<'_>,
    ) {
        let flight = &self.flights[index];
        let item = flight.item;
        let mut place = flight.place();
        let k = self.ground.k;
        place.shown *= self.inside(place.at.1, item.size() * k * place.by);
        let piece = item.piece(&self.portrait);
        let button = self.buttons.iter_mut().find(|button| button.item == item);
        let mut by = place.by;
        if let Some(button) = button {
            let live = shared.entry.on() && place.shown > 0.5;
            button.place(place.at, place.by, live, &self.ground);
            button.draw(place.shown, &self.ground, pen.out);
            by *= button.give_by();
        }
        if place.shown < 0.004 {
            return;
        }
        let spot = Spot {
            at: place.at,
            by,
            blur: 0.0,
            still: flight.still() && by == place.by,
        };
        let size = item.size() * k;
        // As the bar draws it, on its way to how the lock does.
        let (bar_tint, bar_weight) = match piece.map(|piece| &piece.ink) {
            Some(Ink::Text { color, weight, .. }) => (*color, f32::from(*weight)),
            _ => (item.tint(), 400.0),
        };
        let shade = mixed(
            paint(bar_tint, place.shown),
            paint(item.tint(), place.shown),
            p,
        );
        match item {
            Item::Clock | Item::Date => {
                let time = item == Item::Clock;
                let melted = self.melted();
                // The splash has no bar for them to have been shorter in.
                let p = if self.splash { 1.0 } else { p };
                let mut show = |spot, shade| {
                    let style = (size, bar_weight);
                    if time {
                        shared.clock.draw(style, p, spot, shade, now, pen);
                    } else {
                        shared.clock.draw_date(style, p, spot, shade, pen);
                    }
                };
                if melted < 1.0 {
                    let dark = paint(CRUST, SHADOW * (1.0 - melted) * place.shown);
                    show(spot.shadow(k), dark);
                }
                let from = paint(if time { TEXT } else { SUBTEXT1 }, place.shown);
                show(spot, mixed(from, shade, melted));
            }
            Item::Title | Item::Artist | Item::Missed => {
                let (text, weight, room) = match item {
                    Item::Title => (shared.song.title.clone(), 500.0, NAME_ROOM * k),
                    Item::Artist => (shared.song.artist.clone(), 400.0, NAME_ROOM * k),
                    _ => {
                        let missed = plural(shared.missed, "notification", "notifications");
                        (missed, 400.0, f32::MAX)
                    }
                };
                let text = if room < f32::MAX {
                    pen.shortened(&text, (size, weight as u16), room)
                } else {
                    text
                };
                let weight = if piece.is_some() {
                    mix(bar_weight, weight, p)
                } else {
                    weight
                };
                let scroll = piece.and_then(|piece| Scroll::of(piece, now));
                match scroll.filter(|_| p < 0.999) {
                    Some(scroll) => {
                        let whole = &shared.song.title;
                        scroll.draw((whole, &text), (size, weight), (room, p), spot, shade, pen);
                    }
                    None => pen.text(&text, (size, weight), Anchor::Left, spot, shade),
                }
            }
            Item::Art => self.draw_art(shared, (size, place.shown), spot, pen),
            _ => {
                let (glyph, tint) = flight.icon(&self.portrait);
                let plays = item == Item::Play && shared.song.playing;
                let shows = if plays { self.pause.as_deref() } else { glyph };
                let status = matches!(item, Item::Network | Item::Bluetooth | Item::Audio);
                let to = if status { tint } else { TEXT };
                let shade = mixed(paint(tint, place.shown), paint(to, place.shown), p);
                if let Some(path) = shows {
                    pen.glyph(path, size, spot, shade);
                }
            }
        }
    }

    fn draw_art(&self, shared: &Shared, (size, shown): (f32, f32), spot: Spot, pen: &mut Pen<'_>) {
        let Some(path) = &shared.song.art else {
            return;
        };
        let first = pen.out.len();
        let side = (size * pen.scale).round() / pen.scale;
        pen.painter.picture(
            pen.gpu,
            &Picture::File(path.clone()),
            Framing::Cover,
            [-side / 2.0, -side / 2.0, side, side],
            pen.scale,
            pen.out,
        );
        if pen.out.len() == first {
            return;
        }
        let k = self.ground.k;
        let radius = ART_RADIUS * k;
        for sprite in &mut pen.out[first..] {
            let mut rounded = sprite.rounded(radius).faded(shown);
            rounded.params[2] = glass_box::POWER;
            *sprite = if spot.still {
                rounded.moved(spot.at.0, spot.at.1)
            } else {
                rounded.flown(spot.by, spot.at, 0.0)
            };
        }
        let side = side * spot.by + 2.0 * k;
        pen.out.push(
            Sprite::ring(
                [spot.at.0 - side / 2.0, spot.at.1 - side / 2.0, side, side],
                [0.133 * shown; 4],
                radius * spot.by + k,
                glass_box::POWER,
            )
            .lined(k),
        );
    }

    /// Follows the pointer; whether that changes how anything looks.
    pub fn point(&mut self, pointer: Option<(f32, f32)>) -> bool {
        let was = self.over_field();
        self.pointer = pointer;
        let field = was || self.over_field();
        let picked = self.pick.as_mut().is_some_and(|pick| pick.point(pointer));
        self.buttons
            .iter_mut()
            .fold(field | picked, |any, button| button.point(pointer) | any)
    }

    /// Whether the pointer is on the password field, while it takes a password.
    pub fn over_field(&self) -> bool {
        let (x, y) = self.field.middle();
        let (w, h) = self.field.size();
        self.field.shown.target() > 0.0
            && self.field.strength() > 0.5
            && self
                .pointer
                .is_some_and(|at| inside([x - w / 2.0, y - h / 2.0, w, h], at))
    }

    pub fn over_button(&self) -> bool {
        self.buttons.iter().any(Button::is_over) || self.pick.as_ref().is_some_and(Pick::is_over)
    }

    /// The session picker is open, so it takes every click.
    fn picking(&self) -> bool {
        self.main && self.pick.as_ref().is_some_and(|pick| pick.open)
    }

    /// Keeps the session picked as it is from when `entry` sends the password until it is refused,
    /// so what shows is what starts.
    fn fix_pick(&mut self, entry: &Entry) {
        if let Some(pick) = &mut self.pick {
            pick.fix(matches!(
                entry.phase,
                Phase::Checking | Phase::Leaving | Phase::Open
            ));
        }
    }

    pub fn press(&mut self, entry: &Entry) -> bool {
        self.fix_pick(entry);
        if self.main
            && let Some(pick) = &mut self.pick
            && pick.press()
            && pick.open
        {
            return true;
        }
        self.held = self.over_field();
        self.buttons
            .iter_mut()
            .fold(self.held, |any, button| button.press() | any)
    }

    /// What letting go pressed.
    pub fn release(&mut self, entry: &Entry) -> Option<Item> {
        self.fix_pick(entry);
        let picking = self.picking();
        let picked = self.main && self.pick.as_mut().is_some_and(Pick::release);
        if picking || picked {
            self.held = false;
            for button in &mut self.buttons {
                button.release();
            }
            return None;
        }
        self.held = false;
        self.buttons
            .iter_mut()
            .filter_map(|button| button.release().then_some(button.item))
            .last()
    }
}

#[cfg(test)]
#[path = "view_test.rs"]
mod tests;
