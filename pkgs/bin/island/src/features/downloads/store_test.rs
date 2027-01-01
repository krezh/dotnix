use super::*;

fn entry(id: u64, stage: Stage) -> Entry {
    let mut entry = Entry::new(id, "https://h.org/a.bin".to_owned(), PathBuf::from("/d"));
    entry.path = Some(PathBuf::from("/d/b.bin"));
    entry.shown.name = "b.bin".to_owned();
    entry.shown.total = 9;
    entry.shown.done = 4;
    entry.paused = stage == Stage::Paused;
    entry.shown.stage = stage;
    entry
}

fn kept(entries: &[Entry]) -> BTreeMap<u64, Kept> {
    entries
        .iter()
        .map(|entry| (entry.shown.id, Kept::of(entry)))
        .collect()
}

#[test]
fn what_was_written_comes_back_newest_first() {
    let db = db::memory(MIGRATIONS);
    let mut failed = entry(3, Stage::Failed("the disk is full".to_owned()));
    failed.code = 9;
    let all = [
        entry(1, Stage::Paused),
        entry(2, Stage::Finished { at: 7, gone: false }),
        failed,
        entry(4, Stage::Active),
    ];
    save(&db, &BTreeMap::new(), &kept(&all)).unwrap();
    let back = load(&db).unwrap();
    let stages: Vec<_> = back
        .iter()
        .map(|entry| (entry.shown.id, entry.shown.stage.clone()))
        .collect();
    assert_eq!(
        stages,
        [
            (4, Stage::Waiting),
            (3, Stage::Failed("the disk is full".to_owned())),
            (2, Stage::Finished { at: 7, gone: false }),
            (1, Stage::Paused),
        ],
        "one that ran goes on by itself"
    );
    assert_eq!(back[1].code, 9);
    assert!(back[3].paused);
    assert_eq!(
        (back[3].shown.name.as_str(), back[3].shown.done),
        ("b.bin", 4)
    );

    save(&db, &kept(&all), &kept(&all[..1])).unwrap();
    assert_eq!(load(&db).unwrap().len(), 1);
}

#[test]
fn how_far_a_running_one_is_writes_nothing() {
    let mut running = entry(1, Stage::Active);
    let before = Kept::of(&running);
    running.shown.done = 8;
    running.shown.rate = 3;
    assert_eq!(Kept::of(&running), before);
}

#[test]
fn only_the_oldest_finished_ones_are_forgotten() {
    let mut entries: Vec<Entry> = (0..=100)
        .rev()
        .map(|id| entry(id, Stage::Finished { at: 0, gone: false }))
        .collect();
    entries.push(entry(200, Stage::Paused));
    assert_eq!(surplus(&entries), [0]);
}
