use super::*;
use crate::cleanup::containers::fixture::{Fixture, chunked};
use crate::cleanup::containers::items::shown_volumes;

#[test]
fn scan_counts_unique_layers_writable_data_and_unlinked_volumes() {
    let fixture = Fixture::new();
    let (socket, server) = fixture.serve(vec![chunked(r#"{
        "Images":[
            {"ImageID":"abc","Repository":"app","Tag":"dev","UniqueSize":100,"Size":500,"Containers":0},
            {"ImageID":"abc","Repository":"app","Tag":"other","UniqueSize":100,"Containers":0},
            {"ImageID":"def","Repository":"web","Tag":"prod","UniqueSize":300,"Containers":1}],
        "Containers":[
            {"Names":"old","Status":"exited","RWSize":10,"Size":500},
            {"Names":"paused","Status":"paused","RWSize":50},
            {"Names":"live","Status":"running","RWSize":60}],
        "Volumes":[{"VolumeName":"data","Links":1,"Size":400},{"VolumeName":"tmp","Links":0,"Size":70}]
    }"#)]);
    let group = PODMAN
        .usage::<DiskUsage>(&socket, &AtomicBool::new(false))
        .unwrap()
        .group();
    assert_eq!(
        server.join().unwrap(),
        ["GET /v6.2.1/libpod/system/df HTTP/1.1"]
    );
    assert_eq!(group.kind, CleanupKind::Podman);
    assert_eq!(group.reclaimable, 180);
    let labels: Vec<_> = group.items.iter().map(|item| item.label.as_str()).collect();
    assert_eq!(labels, ["app:dev", "tmp", "old"]);
    assert_eq!(shown_volumes(&group), ["tmp"]);
}
