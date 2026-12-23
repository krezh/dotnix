use super::{Backend, Kept};

#[test]
fn the_next_island_knows_what_was_left() {
    let path = std::env::temp_dir().join(format!("island-kept-chats-{}.json", std::process::id()));
    let mut kept = Kept::open(Some(path.clone()));
    kept.add(Backend::Claude, "a");
    kept.add(Backend::Claude, "a");
    kept.add(Backend::Agy, "b");
    kept.remove("a");

    let mut next = Kept::open(Some(path.clone()));
    assert_eq!(next.take(), [(Backend::Agy, "b".to_owned())]);
    assert!(!path.exists());
    assert!(Kept::open(Some(path)).take().is_empty());
}
