use super::*;
use crate::cleanup::containers::fixture::{Fixture, chunked, plain};

#[test]
fn unreachable_socket_is_reported() {
    let fixture = Fixture::new();
    let group = scan_at(&fixture.root.join("missing.sock"), &AtomicBool::new(false));
    assert!(!group.available);
}

#[test]
fn scan_totals_reclaimable_and_keeps_only_prunable_objects() {
    let fixture = Fixture::new();
    let body = r#"{
            "ImageUsage":{"Reclaimable":1000,"Items":[
                {"Id":"sha256:1234567890abcdef","RepoTags":["<none>:<none>","app:dev"],"Created":0,"Size":1000,"Containers":0},
                {"Id":"sha256:fedcba9876543210","RepoTags":["live:latest"],"Created":0,"Size":2000,"Containers":1}]},
            "ContainerUsage":{"Reclaimable":10,"Items":[
                {"Id":"c0ffee0000000000","Names":["/old"],"SizeRw":10,"State":"exited","Status":"Exited (0) 2 days ago"},
                {"Id":"beef000000000000","Names":["/web"],"SizeRw":50,"State":"running","Status":"Up 1 hour"}]},
            "VolumeUsage":{"Reclaimable":200,"Items":[
                {"Name":"unused","UsageData":{"Size":200,"RefCount":0}},
                {"Name":"data","UsageData":{"Size":900,"RefCount":1}}]},
            "BuildCacheUsage":{"Reclaimable":30,"Items":[
                {"ID":"cacheid0123456789","Description":"layer","InUse":false,"Size":30},
                {"ID":"busy0123456789","Description":"mount","InUse":true,"Size":70}]}
        }"#;
    let (socket, server) = fixture.serve(vec![chunked(body)]);

    let group = scan_at(&socket, &AtomicBool::new(false));

    assert_eq!(
        server.join().unwrap(),
        ["GET /v1.52/system/df?verbose=1 HTTP/1.1"]
    );
    assert!(group.available);
    assert_eq!(group.reclaimable, 1240);
    let labels: Vec<&str> = group.items.iter().map(|item| item.label.as_str()).collect();
    assert_eq!(labels, ["app:dev", "unused", "cacheid01234", "old"]);
    assert_eq!(group.items[0].bytes, Some(1000));
    assert!(group.items[0].detail.ends_with("· 1234567890ab"));
    assert_eq!(
        group.items[3].detail,
        "Stopped container · Exited (0) 2 days ago"
    );
}

#[test]
fn podman_compatibility_socket_is_not_counted_as_docker() {
    let fixture = Fixture::new();
    let (socket, server) = fixture.serve(vec![plain("200 OK\r\nLibpod-Api-Version: 6.2.1", "{}")]);
    let group = scan_at(&socket, &AtomicBool::new(false));
    assert!(!group.available);
    assert!(group.note.unwrap().contains("Podman"));
    server.join().unwrap();
}
