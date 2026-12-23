use std::{collections::HashMap, rc::Rc};

use chrono::{Datelike, Duration, Local, Months, NaiveDate};

use super::surface::control;
use crate::{
    components::calendar::{CalendarView, MOST_DOTS},
    gpu::{
        node::{BOLD, Node, SEMIBOLD, div, text},
        widget::tinted,
    },
    math::color,
    panel::Handler,
    theme::{ACCENT, ON_ACCENT, OVERLAY2, PEACH, SELECTED_ALPHA, TEXT, TINT},
    ui::{CONTROL_RADIUS, HEADER_H, HEADING_SIZE, SMALL_SIZE},
};

pub(super) fn calendar(view: CalendarView) -> Node {
    const DAY_H: f32 = 40.0;
    const TODAY: f32 = 36.0;
    const DAY_GAP: f32 = 4.0;
    const DOT: f32 = 5.0;
    const DOT_GAP: f32 = 3.0;
    /// From the day's square's bottom to its dots.
    const DOTS_Y: f32 = 5.0;
    /// How far a day's number moves up to make room for its dots.
    const NUMBER_LIFT: f32 = 6.0;
    const MORE_SIZE: f32 = 9.0;
    /// How much of its color a day of another month keeps.
    const OUTSIDE_TINT: f32 = 0.6;
    const NAMES: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];
    /// Six weeks of days.
    const GRID_H: f32 = 6.0 * DAY_H + 5.0 * DAY_GAP;
    let offset = view.offset;
    let today = Local::now().date_naive();
    let first_of_today = NaiveDate::from_ymd_opt(today.year(), today.month(), 1).unwrap_or(today);
    let first_of = |offset: i32| {
        if offset >= 0 {
            first_of_today.checked_add_months(Months::new(offset.unsigned_abs()))
        } else {
            first_of_today.checked_sub_months(Months::new(offset.unsigned_abs()))
        }
        .unwrap_or(first_of_today)
    };
    let week_start = view.week_start.num_days_from_monday();
    let marks: HashMap<NaiveDate, (&[u32], f32)> = view
        .marks
        .iter()
        .map(|marks| (marks.day, (marks.colors.as_slice(), marks.grow)))
        .collect();
    let tints: HashMap<NaiveDate, u32> = view.tints.iter().copied().collect();
    let picked = view.picked.filter(|day| *day != today);
    let selection = view.selection;
    let on_pick = view.on_pick.clone();
    let nav = |word: &'static str, handler: Handler| {
        control(None, CONTROL_RADIUS)
            .size(HEADER_H)
            .text_size(HEADING_SIZE)
            .child(text(word))
            .on_click(handler)
    };
    let back = (offset != 0 || picked.is_some()).then(|| {
        control(None, CONTROL_RADIUS)
            .h(HEADER_H)
            .px(12.0)
            .text_size(SMALL_SIZE)
            .weight(SEMIBOLD)
            .color(ACCENT)
            .child(text("Today"))
            .on_click(view.on_today.clone())
    });
    let weekdays = div().flex().children((0..7).map(|index| {
        let day = (week_start as usize + index) % 7;
        div()
            .flex_1()
            .flex()
            .justify_center()
            .text_size(SMALL_SIZE)
            .weight(SEMIBOLD)
            .color(if day >= 5 { PEACH } else { TEXT })
            .child(text(NAMES[day]))
    }));
    let grid = |month: i32| {
        let first = first_of(month);
        let back_days = (7 + first.weekday().num_days_from_monday() - week_start) % 7;
        let start = first - Duration::days(back_days.into());
        let weeks = (0..6).map(|week| {
            div().flex().gap(DAY_GAP).children((0..7).map(|weekday| {
                let date = start + Duration::days(week * 7 + weekday);
                let in_month = date.month() == first.month();
                let is_today = date == today;
                let is_picked = selection.is_none() && picked == Some(date);
                let (colors, grow) = marks.get(&date).copied().unwrap_or_default();
                let dot = DOT * grow.clamp(0.0, 1.0);
                let dots = (!colors.is_empty()).then(|| {
                    div()
                        .absolute()
                        .left(0.0)
                        .right(0.0)
                        .bottom(DOTS_Y)
                        .h(DOT)
                        .flex()
                        .items_center()
                        .justify_center()
                        .gap(DOT_GAP)
                        .children(colors.iter().take(MOST_DOTS).map(|tint| {
                            div()
                                .size(dot)
                                .flex_none()
                                .bg(color(if is_today { ON_ACCENT } else { *tint }), dot / 2.0)
                        }))
                        .when(colors.len() > MOST_DOTS, |row| {
                            row.child(
                                div()
                                    .h(DOT)
                                    .flex()
                                    .items_center()
                                    .text_size(MORE_SIZE)
                                    .weight(BOLD)
                                    .color(if is_today { ON_ACCENT } else { OVERLAY2 })
                                    .child(text("+")),
                            )
                        })
                });
                let number = div()
                    .when(dots.is_some(), |number| number.pb(NUMBER_LIFT))
                    .when_some(tints.get(&date).filter(|_| !is_today), |number, tint| {
                        number
                            .color(*tint)
                            .opacity(if in_month { 1.0 } else { OUTSIDE_TINT })
                    })
                    .child(text(date.day().to_string()));
                let square = match &on_pick {
                    Some(pick) => {
                        let pick = pick.clone();
                        let handler: Handler = Rc::new(move |ui| pick(date, ui));
                        control(None, CONTROL_RADIUS).on_click(handler)
                    }
                    None => div().flex().items_center().justify_center(),
                }
                .size(TODAY)
                .when(is_today, |cell| {
                    cell.bg(color(ACCENT), CONTROL_RADIUS).weight(BOLD)
                })
                .when(is_picked, |cell| {
                    cell.bg(tinted(TINT, SELECTED_ALPHA), CONTROL_RADIUS)
                })
                .child(number)
                .children(dots);
                div()
                    .flex_1()
                    .min_w(DAY_H)
                    .h(DAY_H)
                    .flex()
                    .items_center()
                    .justify_center()
                    .color(match (is_today, in_month) {
                        (true, _) => ON_ACCENT,
                        (false, true) => TEXT,
                        (false, false) => OVERLAY2,
                    })
                    .child(square)
            }))
        });
        // Behind the days, so it glides under them from one to the next.
        let square = selection.filter(|_| month == offset).map(|at| {
            let column = at.column.clamp(0.0, 6.0);
            div()
                .absolute()
                .left_share(column / 7.0 + 1.0 / 14.0)
                .ml(column * DAY_GAP / 7.0 - 3.0 * DAY_GAP / 7.0 - TODAY / 2.0)
                .top(at.row.clamp(0.0, 5.0) * (DAY_H + DAY_GAP) + (DAY_H - TODAY) / 2.0)
                .size(TODAY)
                .opacity(at.opacity.clamp(0.0, 1.0))
                .bg(tinted(TINT, SELECTED_ALPHA), CONTROL_RADIUS)
        });
        div().col().gap(DAY_GAP).children(square).children(weeks)
    };
    // The month settled on, or the two either side of where the slide has got to.
    let position = view.position;
    let below = position.floor() as i32;
    let mut shown: Vec<(i32, f32)> = [below, below + 1]
        .into_iter()
        .map(|month| (month, month as f32 - position))
        .filter(|(_, shift)| shift.abs() < 0.999)
        .collect();
    if shown.is_empty() {
        shown.push((offset, 0.0));
    }
    let titles = div()
        .flex_1()
        .h(HEADER_H)
        .clip()
        .children(shown.iter().map(|(month, shift)| {
            div()
                .absolute()
                .left(8.0)
                .top(shift * HEADER_H)
                .h(HEADER_H)
                .flex()
                .items_center()
                .opacity(1.0 - shift.abs())
                .text_size(HEADING_SIZE)
                .weight(SEMIBOLD)
                .nowrap()
                .child(text(first_of(*month).format("%B %Y").to_string()))
        }));
    let grids = div()
        .h(GRID_H)
        .clip()
        .children(shown.iter().map(|(month, shift)| {
            grid(*month)
                .absolute()
                .top(0.0)
                .left_share(*shift)
                .w_full()
                .opacity(1.0 - shift.abs())
        }));
    div()
        .col()
        .gap(DAY_GAP)
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .pb(6.0)
                .child(titles)
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(2.0)
                        .children(back)
                        .child(nav("‹", view.on_previous.clone()))
                        .child(nav("›", view.on_next.clone())),
                ),
        )
        .child(div().pb(4.0).child(weekdays))
        .child(grids)
}
