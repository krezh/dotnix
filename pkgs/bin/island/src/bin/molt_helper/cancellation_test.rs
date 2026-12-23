use super::*;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Instant;

static ID: AtomicU64 = AtomicU64::new(0);

#[test]
fn cancellation_reaches_active_operation() {
    let root = std::env::temp_dir().join(format!(
        "molt-cancel-test-{}-{}",
        std::process::id(),
        ID.fetch_add(1, Ordering::Relaxed)
    ));
    let operation = OperationCancellation::start("abc-123", &root).unwrap();
    cancel("abc-123", &root).unwrap();
    let deadline = Instant::now() + Duration::from_secs(1);
    while !operation.flag.load(Ordering::Relaxed) && Instant::now() < deadline {
        thread::sleep(Duration::from_millis(10));
    }
    assert!(operation.flag.load(Ordering::Relaxed));
    drop(operation);
    assert!(!root.join("abc-123").exists());
    let _ = fs::remove_dir_all(root);
}
