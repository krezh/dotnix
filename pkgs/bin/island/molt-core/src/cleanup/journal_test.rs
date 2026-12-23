use std::sync::atomic::{AtomicU64, Ordering};

use super::*;

static FIXTURE_ID: AtomicU64 = AtomicU64::new(0);

#[test]
fn sums_journal_files_one_level_below_the_root() {
    let id = FIXTURE_ID.fetch_add(1, Ordering::Relaxed);
    let root = std::env::temp_dir().join(format!("molt-journal-test-{}-{id}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    let machine = root.join("0973a0b630bb47618257da19580125ad");
    fs::create_dir_all(&machine).unwrap();
    let journals = [
        machine.join("system.journal"),
        machine.join("system@0006-0001.journal~"),
        machine.join("user-1000@abc-0001-0002.journal"),
    ];
    for journal in &journals {
        fs::write(journal, vec![1_u8; 8192]).unwrap();
    }
    fs::write(machine.join("notes.txt"), vec![1_u8; 8192]).unwrap();
    fs::write(root.join("stray.journal"), vec![1_u8; 8192]).unwrap();
    let expected = journals
        .iter()
        .map(|journal| fs::metadata(journal).unwrap().blocks() * 512)
        .sum::<u64>();

    let mut usage = JournalUsage::default();
    usage.add_root(&root).unwrap();
    usage.add_root(&root.join("missing")).unwrap();

    assert_eq!(usage.files, 3);
    assert_eq!(usage.bytes, expected);
    fs::remove_dir_all(&root).unwrap();
}
