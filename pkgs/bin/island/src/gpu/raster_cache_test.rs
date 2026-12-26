use super::*;

struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("island-{name}-{}", process::id()));
        let _ = fs::remove_dir_all(&dir);
        Self(dir)
    }

    fn cache(&self) -> RasterCache {
        RasterCache::new(Some(self.0.clone()))
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn key(name: &str) -> Key {
    (name.to_owned(), 2, 1)
}

#[test]
fn what_was_stored_is_there_for_the_next_run() {
    let folder = Folder::new("raster-kept");
    let pixels = [1, 2, 3, 4, 5, 6, 7, 8];
    assert!(!folder.cache().renew(&key("icon")));
    folder.cache().store(&key("icon"), &pixels).unwrap();
    assert!(folder.cache().renew(&key("icon")));
    assert_eq!(folder.cache().load(&key("icon")).unwrap(), pixels);
    assert_eq!(folder.cache().load(&key("other")), None);
}

#[test]
fn a_damaged_or_mistaken_file_is_not_used() {
    let folder = Folder::new("raster-damaged");
    let cache = folder.cache();
    cache.store(&key("icon"), &[0; 8]).unwrap();
    let path = cache.file(&key("icon")).unwrap();
    fs::copy(&path, cache.file(&key("other")).unwrap()).unwrap();
    assert_eq!(cache.load(&key("other")), None);
    let bytes = fs::read(&path).unwrap();
    fs::write(&path, &bytes[..bytes.len() - 1]).unwrap();
    assert!(!cache.renew(&key("icon")));
}

#[test]
fn only_what_went_unused_is_pruned() {
    let folder = Folder::new("raster-pruned");
    let cache = folder.cache();
    let old = SystemTime::now() - UNUSED_FOR * 2;
    for name in ["used", "unused"] {
        cache.store(&key(name), &[0; 8]).unwrap();
        let file = File::open(cache.file(&key(name)).unwrap()).unwrap();
        file.set_modified(old).unwrap();
    }
    assert!(cache.renew(&key("used")));
    cache.prune();
    assert!(cache.load(&key("used")).is_some());
    assert!(cache.load(&key("unused")).is_none());
}
