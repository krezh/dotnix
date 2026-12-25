mod model;
mod ui;

pub use crate::components::{
    accordion::{
        Accordion, Kind as RowKind, Lead as RowMark, Opens, Row as AccordionRow, Unfolding,
    },
    actions::{Action, Actions},
    badge::Mark,
    calendar::{CalendarView, DayMarks},
    card::{Countdown, FrameView},
    chart::Series,
    chip::Chip,
    code::{Code, CodeLine, Motion as CodeMotion},
    dropdown::{Choice, Dropdown},
    empty::{EmptyAction, EmptyView},
    gallery::{GalleryCard, GalleryView},
    heading::{AddButton, Heading},
    input::{Edit, InputView},
    item::{Field, Item, Lead, Tint, Trail, TrailButton},
    keycap::{Keycap, Keys},
    meter::{Meter, Shape as MeterShape},
    picks::{Pick, Picks, Rows, Share},
    player::PlayerView,
    prompt::{Change, PromptView, Reveal},
    route::{Progress as RouteProgress, Stop, StopState},
    search::{
        FileRow, Filters, Preview, RowIcon, SearchPreview, SearchRow, SearchView, Sheet, SheetCard,
        SheetRow,
    },
    slider::{Slider, SliderLabel},
    stepper::Stepper,
    swatches::{Swatch, Swatches},
    table::{Cell, Column, Row as TableRow, Table, Width},
    tabs::TabLabel,
    text::{Style as TextStyle, Text, Tone},
    tick::Tick,
    transcript::{Detail, Entry, Piece, Source, Transcript, Turn},
};

pub use model::{
    ActionTile, Block, Button, ButtonRow, ChartView, Cover, Glass, Grow, Handler, Header,
    HeaderLead, HeaderStatus, Hero, IconButton, Listed, Pages, PanelView, Passing, Place, Placed,
    Point, RowLead, Seek, Segments, Split, Views, Warning, on,
};
pub use smol_str::SmolStr as SharedString;
pub use ui::Ui;

pub use model::PLACED_MARGIN;
