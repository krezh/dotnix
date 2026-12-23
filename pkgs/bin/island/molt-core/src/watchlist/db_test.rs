use super::*;
use crate::watchlist::{ChannelStep, PrState, StepState, WatchedPr};

#[test]
fn sqlite_watchlist_crud_and_summary() {
    let conn = Connection::open_in_memory().unwrap();
    init_db(&conn).unwrap();

    assert_eq!(list_prs(&conn).unwrap(), vec![]);
    assert_eq!(summary(&conn).unwrap(), WatchlistSummary::default());

    let pr1 = WatchedPr {
        id: 0,
        owner: "NixOS".to_owned(),
        repo: "nixpkgs".to_owned(),
        pr_number: 573942,
        title: "lix fix".to_owned(),
        html_url: "https://github.com/NixOS/nixpkgs/pull/573942".to_owned(),
        pr_state: PrState::Merged,
        merge_commit: Some("982cb88".to_owned()),
        merged_at: Some("2026-10-14T09:09:52Z".to_owned()),
        channels: vec![
            ChannelStep {
                name: "master".to_owned(),
                state: StepState::Reached,
            },
            ChannelStep {
                name: "nixos-unstable".to_owned(),
                state: StepState::Pending { ahead_by: 63 },
            },
        ],
        added_at: 1000,
        last_checked: 1000,
    };
    let row_id = save_pr(&conn, &pr1).unwrap();
    assert!(row_id > 0);

    let prs = list_prs(&conn).unwrap();
    assert_eq!(prs.len(), 1);
    assert_eq!(prs[0].pr_number, 573942);
    assert_eq!(prs[0].channels.len(), 2);
    assert_eq!(summary(&conn).unwrap().total, 1);
    assert_eq!(summary(&conn).unwrap().ready_in_unstable, 0);

    // Update pr to reached
    let mut pr1_updated = pr1.clone();
    pr1_updated.channels[1].state = StepState::Reached;
    assert_eq!(save_pr(&conn, &pr1_updated).unwrap(), row_id);

    let prs = list_prs(&conn).unwrap();
    assert_eq!(prs.len(), 1);
    assert_eq!(prs[0].channels[1].state, StepState::Reached);
    assert_eq!(summary(&conn).unwrap().ready_in_unstable, 1);

    // Delete
    assert!(delete_pr(&conn, prs[0].id).unwrap());
    update_pr(&conn, row_id, &pr1_updated).unwrap();
    assert_eq!(list_prs(&conn).unwrap(), vec![]);
    assert_eq!(summary(&conn).unwrap().total, 0);
}
