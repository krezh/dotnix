use super::*;

#[test]
fn migrations_make_every_table() {
    let db = db::memory(MIGRATIONS);
    for table in [
        "calendar_added",
        "calendar_choice",
        "calendar_pref",
        "calendar_feed",
    ] {
        let found: i64 = db
            .query_row(
                "SELECT count(*) FROM sqlite_master WHERE type = 'table' AND name = ?1",
                params![table],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(found, 1, "{table}");
    }
}
