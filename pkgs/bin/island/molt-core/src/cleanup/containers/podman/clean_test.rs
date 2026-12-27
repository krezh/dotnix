use super::*;
use crate::cleanup::containers::fixture::{Fixture, plain};

#[test]
fn deletes_only_listed_still_unused_volumes_before_pruning() {
    let fixture = Fixture::new();
    let (socket, server) = fixture.serve(vec![
        plain("200 OK", r#"{"Images":[],"Containers":[],"Volumes":[
            {"VolumeName":"keep","Links":1,"Size":900},
            {"VolumeName":"new","Links":0,"Size":300},
            {"VolumeName":"tmp","Links":0,"Size":70}]}"#),
        plain("204 No Content", ""),
        plain("200 OK", r#"{"ReclaimedSpace":50,"ContainerPruneReports":null,"ImagePruneReports":[{"Id":"abc","Size":50}]}"#),
    ]);
    let bytes = clean_at(&socket, &["keep", "tmp"], &AtomicBool::new(false)).unwrap();
    assert_eq!(bytes, 120);
    assert_eq!(
        server.join().unwrap(),
        [
            "GET /v6.2.1/libpod/system/df HTTP/1.1",
            "DELETE /v6.2.1/libpod/volumes/tmp HTTP/1.1",
            "POST /v6.2.1/libpod/system/prune?all=true&volumes=false HTTP/1.1",
        ]
    );
}

#[test]
fn prune_reports_individual_failures_even_on_http_success() {
    let fixture = Fixture::new();
    let (socket, server) = fixture.serve(vec![plain(
        "200 OK",
        r#"{"ReclaimedSpace":0,"ContainerPruneReports":[{"Id":"abc","Err":"busy"}]}"#,
    )]);
    let error = clean_at(&socket, &[], &AtomicBool::new(false)).unwrap_err();
    assert!(error.contains("busy"));
    assert_eq!(server.join().unwrap().len(), 1);
}

#[test]
fn volume_recheck_requires_an_explicit_link_count() {
    let fixture = Fixture::new();
    let (socket, server) = fixture.serve(vec![plain(
        "200 OK",
        r#"{"Images":[],"Containers":[],"Volumes":[{"VolumeName":"data","Size":123}]}"#,
    )]);
    let error = clean_at(&socket, &["data"], &AtomicBool::new(false)).unwrap_err();
    assert!(error.contains("Links"));
    assert_eq!(
        server.join().unwrap(),
        ["GET /v6.2.1/libpod/system/df HTTP/1.1"]
    );
}

#[test]
fn cancelled_cleanup_stops_before_contacting_the_socket() {
    let fixture = Fixture::new();
    let error = clean_at(
        &fixture.root.join("missing.sock"),
        &[],
        &AtomicBool::new(true),
    )
    .unwrap_err();
    assert_eq!(error, crate::command::CANCELLED);
}
