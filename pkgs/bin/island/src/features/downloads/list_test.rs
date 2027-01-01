use super::*;
use crate::features::downloads::state::Stage;

fn download(id: u64, stage: Stage) -> Download {
    Download {
        id,
        name: "a".to_owned(),
        stage,
        total: 2,
        done: 1,
        rate: 0,
    }
}

const FINISHED: Stage = Stage::Finished { at: 0, gone: false };

#[test]
fn a_row_with_a_bar_is_taller() {
    let mut rows = Rows::default();
    let all = [download(2, Stage::Active), download(1, FINISHED)];
    layout(&mut rows, &all, false);
    assert_eq!(rows.drawn_y(), [0.0, 80.0]);
    assert_eq!(rows.full_height(), 136.0);
}

#[test]
fn a_bar_folds_away_as_its_download_ends() {
    let mut rows = Rows::default();
    layout(&mut rows, &[download(1, Stage::Active)], false);
    layout(&mut rows, &[download(1, FINISHED)], true);
    assert_eq!(rows.rows()[0].extra.value(), 1.0, "still whole");
    assert!(!rows.is_settled());
    for _ in 0..600 {
        rows.advance(1.0 / 120.0, Instant::now());
    }
    assert!(rows.is_settled());
    assert_eq!(rows.rows()[0].extra.value(), 0.0);
}

#[test]
fn nothing_left_takes_no_room() {
    let mut rows = Rows::default();
    layout(&mut rows, &[], false);
    assert!(rows.is_empty());
    assert_eq!(rows.full_height(), 0.0);
}
