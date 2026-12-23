use super::*;

#[test]
fn migrations_make_every_table() {
    let db = db::memory(MIGRATIONS);
    for table in [
        "calendar_added",
        "calendar_choice",
        "calendar_pref",
        "calendar_feed",
        "calendar_snooze",
        "calendar_reminded",
        "holiday_country",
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

#[test]
fn choices_made_before_reminders_keep_and_have_the_default() {
    let db = db::memory(MIGRATIONS);
    db.execute(
        "INSERT INTO calendar_choice (calendar, shown) VALUES ('added:1', 0)",
        [],
    )
    .unwrap();
    let kept: Option<String> = db
        .query_row("SELECT reminders FROM calendar_choice", [], |row| {
            row.get(0)
        })
        .unwrap();
    assert_eq!(kept, None);
}

#[test]
fn calendars_added_before_they_could_be_changed_keep() {
    let db = db::memory(MIGRATIONS);
    db.execute(
        "INSERT INTO calendar_added (name, color, url, added) VALUES ('Work', 'blue', 'a', 0)",
        [],
    )
    .unwrap();
    let kept: (String, Option<u32>, Option<String>) = db
        .prepare(ADDED)
        .unwrap()
        .query_row([], |row| Ok((row.get(1)?, row.get(4)?, row.get(6)?)))
        .unwrap();
    assert_eq!(kept, ("Work".to_owned(), None, None));
}
