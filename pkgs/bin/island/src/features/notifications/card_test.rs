use std::time::{Duration, Instant, SystemTime};

use super::*;
use crate::{
    components::{measure::Measure, stack::opening},
    features::notifications::{missed_list::Body, notification::Expire},
    panel::Placed,
};

fn notification(id: u32) -> Notification {
    Notification {
        id,
        app: "App".to_owned(),
        summary: "Hello".to_owned(),
        body: "Message".to_owned(),
        critical: false,
        icon: None,
        image: None,
        lead: None,
        transient: false,
        resident: false,
        expire: Expire::Default,
        actions: Vec::new(),
        received: SystemTime::UNIX_EPOCH,
        posted: None,
    }
}

fn layout(rows: &MissedList) -> Placed {
    let looks = rows
        .rows()
        .iter()
        .map(|row| match row.notification() {
            Some(_) => RowLook::Card(Look {
                lead: None,
                corner: None,
                hidden: false,
                activate: panel::on(|_| {}),
                dismiss: panel::on(|_| {}),
                invoke: Vec::new(),
                countdown: None,
            }),
            None => RowLook::Head(HeadLook {
                toggle: panel::on(|_| {}),
                clear: panel::on(|_| {}),
                more: None,
                close: None,
            }),
        })
        .collect();
    let empty = crate::panel::EmptyView {
        min_width: None,
        tint: None,
        glyph: None,
        title: "Nothing missed".into(),
        text: "".into(),
        action: None,
        height: None,
    };
    let Block::Placed(placed) = missed(rows, looks, empty) else {
        panic!("missed list must keep its empty-state viewport");
    };
    placed
}

fn from(app: &str, id: u32) -> Notification {
    Notification {
        app: app.to_owned(),
        ..notification(id)
    }
}

fn settle(rows: &mut MissedList) {
    let now = Instant::now();
    for frame in 0..=240 {
        rows.advance(
            1.0 / 60.0,
            now + Duration::from_secs_f32(frame as f32 / 60.0),
        );
    }
}

#[test]
fn an_apps_cards_fold_under_its_heading_until_opened() {
    let now = Instant::now();
    let mut rows = MissedList::default();
    let items = [
        from("Sonarr", 1),
        from("Firefox", 2),
        from("Sonarr", 3),
        from("Sonarr", 4),
    ];
    rows.sync(&items, false, now);
    let order: Vec<_> = rows
        .rows()
        .iter()
        .map(|row| match &row.body {
            Body::Head { app, count, .. } => format!("{app} ({count})"),
            Body::Card(card) => card.id.to_string(),
        })
        .collect();
    assert_eq!(
        order,
        ["Sonarr (3)", "1", "3", "4", "2"],
        "grouped, newest app first"
    );
    let depths: Vec<_> = rows.rows().iter().map(|row| row.depth).collect();
    assert_eq!(depths, [0, 0, 1, 2, 0]);
    let front = rows.rows()[1].y.target();
    assert!(
        rows.rows()[2..4]
            .iter()
            .all(|row| row.y.target() == front && row.alpha.target() == 0.0),
        "tucked out of sight behind the front card"
    );
    assert_eq!(
        rows.rows()[1].peeks,
        2,
        "two edges show below the front card"
    );
    assert_eq!(rows.rows()[1].edges[1].target(), 1.0);
    let folded = rows.visible_height();
    let shown = |rows: &MissedList| {
        let placed = layout(rows);
        placed
            .blocks
            .iter()
            .filter(|(place, _)| place.drawn.is_some())
            .count()
    };
    assert_eq!(shown(&rows), 2);

    rows.toggle("Sonarr");
    settle(&mut rows);
    assert!(
        rows.rows()
            .iter()
            .all(|row| row.depth == 0 && row.clip.is_none())
    );
    assert!(rows.rows().iter().all(|row| row.alpha.target() == 1.0));
    assert_eq!(shown(&rows), 0, "no edges once spread out");
    // Two more cards, and no edges showing below the front one.
    let spread = folded + 2.0 * (missed_height(&from("Sonarr", 3), 1) + stack::GAP)
        - stack::PEEKS.iter().sum::<f32>();
    assert!((rows.visible_height() - spread).abs() < 0.01);

    rows.toggle("Sonarr");
    settle(&mut rows);
    assert_eq!(rows.visible_height(), folded);
}

fn apps(rows: &MissedList) -> Vec<String> {
    let mut apps: Vec<String> = Vec::new();
    for row in rows.rows().iter().filter(|row| !row.leaving) {
        if let Some(card) = row.notification()
            && apps.last() != Some(&card.app)
        {
            apps.push(card.app.clone());
        }
    }
    apps
}

#[test]
fn a_group_keeps_its_place_until_something_new_arrives_for_another() {
    let now = Instant::now();
    let mut rows = MissedList::default();
    rows.sync(
        &[from("Radarr", 5), from("Firefox", 4), from("Radarr", 3)],
        false,
        now,
    );
    assert_eq!(apps(&rows), ["Radarr", "Firefox"]);
    rows.sync(&[from("Firefox", 4), from("Radarr", 3)], true, now);
    assert_eq!(
        apps(&rows),
        ["Radarr", "Firefox"],
        "dismissing its newest moves nothing"
    );
    rows.sync(
        &[from("Firefox", 6), from("Firefox", 4), from("Radarr", 3)],
        true,
        now,
    );
    assert_eq!(
        apps(&rows),
        ["Firefox", "Radarr"],
        "a new arrival brings its group up"
    );
}

#[test]
fn a_lone_card_has_no_heading_and_a_dissolved_group_loses_it() {
    let now = Instant::now();
    let mut rows = MissedList::default();
    rows.sync(&[from("Sonarr", 1), from("Sonarr", 2)], false, now);
    assert!(rows.rows().iter().any(|row| row.notification().is_none()));
    rows.sync(&[from("Sonarr", 1)], true, now);
    settle(&mut rows);
    assert_eq!(rows.rows().len(), 1);
    assert_eq!(rows.rows()[0].depth, 0);
}

#[test]
fn a_line_opening_over_the_list_moves_the_list_down_as_it_opens() {
    let mut rows = MissedList::default();
    rows.sync(&[from("Sonarr", 1)], false, Instant::now());
    let top = |blocks: Vec<Block>| {
        let [Block::Placed(placed)] = blocks.as_slice() else {
            panic!("one list");
        };
        let card = placed
            .blocks
            .iter()
            .find(|(_, block)| matches!(block, Block::Frame(..)))
            .map(|(place, _)| place.y)
            .unwrap();
        (card, placed.visible.unwrap(), placed.blocks.len())
    };
    let shut = top(opening(
        layout_block(&rows),
        vec![Block::note("Trouble")],
        0.0,
    ));
    let half = top(opening(
        layout_block(&rows),
        vec![Block::note("Trouble")],
        0.5,
    ));
    let open = top(opening(
        layout_block(&rows),
        vec![Block::note("Trouble")],
        1.0,
    ));
    assert_eq!(shut.2 + 1, open.2, "the line joins the list once opening");
    assert!(shut.0 < half.0 && half.0 < open.0);
    assert!(shut.1 < half.1 && half.1 < open.1);
}

fn layout_block(rows: &MissedList) -> Block {
    Block::Placed(layout(rows))
}

#[test]
fn clearing_closes_down_to_the_empty_state_as_the_cards_go() {
    for count in [1, 3, 9] {
        let now = Instant::now();
        let mut rows = MissedList::default();
        let items: Vec<_> = (1..=count).map(notification).collect();
        rows.sync(&items, false, now);
        let occupied = layout(&rows).visible.unwrap();
        rows.sync(&[], true, now);
        let empty_height = layout(&MissedList::default()).visible.unwrap();
        assert!(empty_height > 0.0 && empty_height <= occupied);
        assert!(rows.rows().iter().any(|row| row.leaving));
        let mut before = occupied;
        for frame in 0..=120 {
            let visible = layout(&rows).visible.unwrap();
            assert!(
                visible <= before + 0.01
                    && before - visible < 80.0
                    && visible >= empty_height,
                "frame {frame} goes from {before} to {visible}"
            );
            before = visible;
            rows.advance(
                1.0 / 60.0,
                now + Duration::from_secs_f32(frame as f32 / 60.0),
            );
        }
        assert!(rows.rows().is_empty());
        let settled = layout(&rows);
        assert_eq!(settled.visible, Some(empty_height));
        assert!(
            settled
                .blocks
                .iter()
                .any(|(place, block)| { matches!(block, Block::Empty(_)) && place.opacity == 1.0 })
        );
    }
}

#[test]
fn cards_on_their_way_somewhere_leave_nothing_to_scroll() {
    let now = Instant::now();
    let mut rows = MissedList::default();
    let items = [
        from("Sonarr", 1),
        from("Firefox", 2),
        from("Sonarr", 3),
        from("Sonarr", 4),
    ];
    rows.sync(&items, false, now);
    rows.toggle("Sonarr");
    settle(&mut rows);
    rows.toggle("Sonarr");
    rows.advance(1.0 / 60.0, now + Duration::from_millis(16));
    let placed = layout(&rows);
    assert_eq!(
        Some(placed.still),
        placed.visible,
        "it all fits where it is going"
    );
}

#[test]
fn the_front_of_a_folded_group_uncovers_the_next_as_it_slides_off() {
    let now = Instant::now();
    let mut rows = MissedList::default();
    let items = [from("Sonarr", 1), from("Sonarr", 2), from("Sonarr", 3)];
    rows.sync(&items, false, now);
    let height = rows.visible_height();
    rows.sync(&items[1..], true, now);
    let shown = |rows: &MissedList| {
        let placed = layout(rows);
        let front = placed
            .blocks
            .iter()
            .filter(|(place, _)| place.drawn.is_none() && !place.leaving)
            .map(|(place, _)| (place.covers[0], place.y, place.opacity))
            .next_back()
            .unwrap();
        let leaving = placed
            .blocks
            .iter()
            .position(|(place, _)| place.leaving)
            .map(|at| (at, placed.blocks[at].0.offset));
        (front, leaving, placed.blocks.len())
    };
    let behind = |rows: &MissedList| {
        rows.rows()
            .iter()
            .find(|row| !row.leaving && row.depth == 0 && row.notification().is_some())
            .unwrap()
            .behind()
    };
    let rest = rows.rows()[0].y.target() + 30.0;
    let ((cover, y, opacity), leaving, count) = shown(&rows);
    assert_eq!(behind(&rows), 1.0);
    assert_eq!(y, rest + stack::PEEKS[0], "where its edge already showed");
    assert_eq!((cover.rect[0], cover.rect[2], cover.by), (0.0, LIST_W, 1.0));
    assert_eq!(
        cover.rect[1],
        -stack::PEEKS[0],
        "only its edge shows at first"
    );
    assert_eq!(opacity, 1.0, "there already, not fading in");
    assert_eq!(
        leaving,
        Some((count - 1, 0.0)),
        "the leaving one lies on top"
    );
    for frame in 0..14 {
        rows.advance(
            1.0 / 120.0,
            Instant::now() + Duration::from_secs_f32(frame as f32 / 120.0),
        );
    }
    let ((cover, moved, _), leaving, _) = shown(&rows);
    let offset = leaving.unwrap().1;
    assert!(offset > 0.0);
    assert_eq!(
        cover.rect[0], offset,
        "it shows where the front no longer is"
    );
    assert!(rest < moved && moved < y, "it comes forward as it shows");
    settle(&mut rows);
    let ((cover, y, _), leaving, _) = shown(&rows);
    assert_eq!((cover, leaving), (Default::default(), None));
    assert_eq!((y, behind(&rows)), (rest, 0.0));
    assert_eq!(rows.visible_height(), height - 8.0, "one edge fewer");
}

#[test]
fn one_dismissed_while_coming_forward_leaves_the_next_where_its_edge_was() {
    let now = Instant::now();
    let mut rows = MissedList::default();
    let items: Vec<_> = (1..=5).map(notification).collect();
    rows.sync(&items, false, now);
    let edges = |rows: &MissedList| -> Vec<(f32, f32)> {
        layout(rows)
            .blocks
            .iter()
            .filter(|(place, _)| place.drawn.is_some())
            .map(|(place, _)| (place.y + place.height, place.inset))
            .collect()
    };
    rows.sync(&items[1..], true, now);
    for frame in 0..14 {
        rows.advance(
            1.0 / 120.0,
            Instant::now() + Duration::from_secs_f32(frame as f32 / 120.0),
        );
    }
    let (bottom, inset) = edges(&rows)[0];
    rows.sync(&items[2..], true, now);
    let next = rows
        .rows()
        .iter()
        .position(|row| !row.leaving && row.depth == 0 && row.notification().is_some())
        .unwrap();
    let behind = rows.rows()[next].behind();
    assert!((stack::drawn_in(behind) - inset).abs() < 0.01);
    let placed = layout(&rows);
    let (at, _) = placed
        .blocks
        .iter()
        .rfind(|(place, _)| place.drawn.is_none() && !place.leaving)
        .unwrap();
    assert!((at.y + at.height - bottom).abs() < 0.01);
}

#[test]
fn nothing_shows_through_two_cards_leaving_one_after_the_other() {
    let now = Instant::now();
    let mut rows = MissedList::default();
    let items: Vec<_> = (1..=4).map(notification).collect();
    rows.sync(&items, false, now);
    rows.sync(&items[1..], true, now);
    rows.sync(&items[2..], true, now);
    let placed = layout(&rows);
    let covered: Vec<f32> = placed
        .blocks
        .iter()
        .filter(|(place, block)| place.drawn.is_none() && matches!(block, Block::Frame(..)))
        .map(|(place, _)| place.covers.iter().map(|cover| cover.by).sum())
        .collect();
    assert_eq!(covered.iter().filter(|by| **by == 0.0).count(), 1);
    assert_eq!(covered.iter().filter(|by| **by == 2.0).count(), 1);
}

#[test]
fn a_tall_front_leaving_shorter_ones_closes_the_list_only_as_it_goes() {
    let now = Instant::now();
    let lines = |text: &str, _: f32, _: f32| text.len() / 10 + 1;
    let mut rows = MissedList::default();
    let tall = Notification {
        body: "a line or so ".repeat(5),
        ..from("Sonarr", 1)
    };
    let items = [
        tall,
        from("Sonarr", 2),
        from("Sonarr", 3),
        from("Sonarr", 4),
        from("Radarr", 5),
    ];
    rows.sync(&items, false, now);
    rows.measure(&Measure::new(&lines));
    settle(&mut rows);
    let below = |rows: &MissedList| {
        let at = rows
            .rows()
            .iter()
            .position(|row| row.notification().is_some_and(|card| card.app == "Radarr"))
            .unwrap();
        rows.drawn()[at].0
    };
    let bottoms = |rows: &MissedList| -> Vec<f32> {
        layout(rows)
            .blocks
            .iter()
            .filter(|(place, _)| place.drawn.is_none() && place.y + 1.0 < below(rows))
            .map(|(place, _)| place.y + place.height)
            .collect()
    };
    let (height, other) = (rows.full_height(), below(&rows));
    let mut last = other;
    for gone in 1..=2 {
        rows.sync(&items[gone..], true, now);
        assert!((below(&rows) - last).abs() < 0.01, "nothing below jumps");
        for frame in 0..8 {
            rows.advance(
                1.0 / 120.0,
                Instant::now() + Duration::from_secs_f32(frame as f32 / 120.0),
            );
            let next = below(&rows);
            assert!(next <= last + 0.01, "it only closes");
            assert!(bottoms(&rows).iter().all(|bottom| *bottom < next));
            last = next;
        }
    }
    settle(&mut rows);
    assert!(rows.full_height() < height - 30.0);
    assert!((other - below(&rows) - (height - rows.full_height())).abs() < 0.01);
}
