use std::path::{Path, PathBuf};

use molt_core::build::Target;

use super::{Pending, read, write};
use crate::testing;

fn pending(boot: bool) -> Pending {
    Pending {
        target: Target::NixOs,
        output: PathBuf::from("/nix/store/new"),
        boot,
    }
}

#[test]
fn a_switch_is_done_once_it_runs_and_the_profile_points_at_it() {
    let (new, old) = (
        Some(Path::new("/nix/store/new")),
        Some(Path::new("/nix/store/old")),
    );
    let switch = pending(false);
    assert_eq!(switch.judge(new, new), Ok(None));
    assert!(switch.judge(new, old).is_err(), "rolled back");
    assert!(switch.judge(old, new).is_err());
    let boot = pending(true);
    assert_eq!(boot.judge(old, new), Ok(None));
    assert!(boot.judge(old, old).is_err());
}

#[test]
fn it_reads_back_as_written() {
    let folder = testing::scratch("pending-switch");
    let path = folder.join("state/switching.json");
    assert_eq!(read(&path), None);
    write(&path, &pending(true)).unwrap();
    assert_eq!(read(&path), Some(pending(true)));
    let _ = std::fs::remove_dir_all(folder);
}
