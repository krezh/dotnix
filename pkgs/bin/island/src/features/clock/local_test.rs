use std::{env, process, sync::mpsc, time::Duration};

use super::*;

struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        let path = env::temp_dir().join(format!("island-local-{}-{name}", process::id()));
        fs::create_dir_all(&path).unwrap();
        Self(path)
    }

    fn write(&self, name: &str, text: &str) {
        let path = self.0.join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn takes_paths_and_not_links() {
    assert_eq!(typed(" /a/b.ics "), Some(PathBuf::from("/a/b.ics")));
    assert_eq!(typed("file:///a/my%20b.ics"), Some("/a/my b.ics".into()));
    assert_eq!(
        typed("~/b.ics"),
        paths::home().map(|home| home.join("b.ics"))
    );
    assert_eq!(typed("https://example.com/a.ics"), None);
    assert_eq!(typed("a/b.ics"), None);
}

#[test]
fn reads_a_folder_of_events() {
    let folder = Folder::new("folder");
    folder.write("work/b.ics", "B");
    folder.write("a.ics", "A");
    folder.write(".c.ics.tmp", "half written");
    folder.write(".hidden.ics", "hidden");
    folder.write("notes.txt", "notes");
    folder.write("displayname", "Work\n");
    folder.write("color", "#ff9500");
    let found = read(&folder.0).unwrap();
    let bodies: Vec<&str> = found.files.iter().map(|(_, body)| body.as_str()).collect();
    assert_eq!(bodies, ["A", "B"]);
    assert_eq!(found.name.as_deref(), Some("Work"));
    assert_eq!(found.color.as_deref(), Some("#ff9500"));
}

#[test]
fn reads_one_file_or_says_why_not() {
    let folder = Folder::new("file");
    folder.write("a.ics", "A");
    assert_eq!(read(&folder.0.join("a.ics")).unwrap().files.len(), 1);
    assert!(
        read(&folder.0.join("b.ics"))
            .unwrap_err()
            .starts_with("cannot read ")
    );
}

#[test]
fn hears_a_file_replaced_but_not_read_or_its_neighbors() {
    let folder = Folder::new("watch");
    folder.write("a.ics", "A");
    let path = folder.0.join("a.ics");
    let (sender, heard) = mpsc::channel();
    let _watching = watch(&path, move || {
        let _ = sender.send(());
    })
    .unwrap();
    read(&path).unwrap();
    folder.write("other.ics", "B");
    assert!(heard.recv_timeout(Duration::from_millis(300)).is_err());
    folder.write("new", "C");
    fs::rename(folder.0.join("new"), &path).unwrap();
    assert!(heard.recv_timeout(Duration::from_secs(10)).is_ok());
}

#[test]
fn a_file_that_cannot_be_read_leaves_the_others() {
    let folder = Folder::new("odd");
    fs::write(folder.0.join("a.ics"), b"\xe5").unwrap();
    assert!(read(&folder.0).is_err());
    folder.write("b.ics", "BEGIN:VCALENDAR");
    assert_eq!(read(&folder.0).unwrap().files.len(), 1);
}
