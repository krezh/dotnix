use super::*;
use crate::cleanup::containers::fixture::{Fixture, chunked, plain};

fn percent_decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut decoded = Vec::new();
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'%' {
            let hex = std::str::from_utf8(&bytes[index + 1..index + 3]).unwrap();
            decoded.push(u8::from_str_radix(hex, 16).unwrap());
            index += 3;
        } else {
            decoded.push(bytes[index]);
            index += 1;
        }
    }
    String::from_utf8(decoded).unwrap()
}

#[test]
fn prune_sums_space_reclaimed_across_steps() {
    let fixture = Fixture::new();
    let (socket, server) = fixture.serve(vec![
        plain(
            "200 OK",
            r#"{"ContainersDeleted":["a"],"SpaceReclaimed":1}"#,
        ),
        plain("200 OK", r#"{"NetworksDeleted":[]}"#),
        chunked(r#"{"VolumesDeleted":["v"],"SpaceReclaimed":20}"#),
        plain("200 OK", r#"{"ImagesDeleted":[],"SpaceReclaimed":300}"#),
        chunked(r#"{"CachesDeleted":["c"],"SpaceReclaimed":4000}"#),
    ]);

    let reclaimed = clean_at(&socket, &[], &AtomicBool::new(false)).unwrap();

    assert_eq!(reclaimed, 4321);
    let requests: Vec<String> = server
        .join()
        .unwrap()
        .iter()
        .map(|line| percent_decode(line))
        .collect();
    assert_eq!(
        requests,
        [
            "POST /v1.52/containers/prune HTTP/1.1",
            "POST /v1.52/networks/prune HTTP/1.1",
            "POST /v1.52/volumes/prune HTTP/1.1",
            r#"POST /v1.52/images/prune?filters={"dangling":["false"]} HTTP/1.1"#,
            "POST /v1.52/build/prune?all=true HTTP/1.1",
        ]
    );
}

/// A named volume only a stopped container uses is not shown, and must survive that
/// container being pruned.
#[test]
fn only_shown_volumes_still_unused_are_removed_by_name() {
    let fixture = Fixture::new();
    let usage = r#"{"VolumeUsage":{"Reclaimable":200,"Items":[
            {"Name":"unused","UsageData":{"Size":200,"RefCount":0}},
            {"Name":"since used","UsageData":{"Size":50,"RefCount":1}},
            {"Name":"database","UsageData":{"Size":900,"RefCount":1}},
            {"Name":"new","UsageData":{"Size":70,"RefCount":0}}]}}"#;
    let (socket, server) = fixture.serve(vec![
        plain("200 OK", usage),
        plain("204 No Content", ""),
        plain("200 OK", r#"{"SpaceReclaimed":1}"#),
        plain("200 OK", r#"{}"#),
        plain("200 OK", r#"{"SpaceReclaimed":2}"#),
        plain("200 OK", r#"{"SpaceReclaimed":3}"#),
        plain("200 OK", r#"{"SpaceReclaimed":4}"#),
    ]);

    let reclaimed = clean_at(&socket, &["unused", "since used"], &AtomicBool::new(false)).unwrap();

    assert_eq!(reclaimed, 210);
    let requests: Vec<String> = server
        .join()
        .unwrap()
        .iter()
        .map(|line| percent_decode(line))
        .collect();
    assert_eq!(requests[0], "GET /v1.52/system/df?verbose=1 HTTP/1.1");
    assert_eq!(requests[1], "DELETE /v1.52/volumes/unused HTTP/1.1");
    assert_eq!(requests[2], "POST /v1.52/containers/prune HTTP/1.1");
    assert!(!requests.iter().any(|line| line.contains("database")));
    assert!(
        !requests
            .iter()
            .any(|line| line.contains("filters={\"all\""))
    );
}

#[test]
fn failed_prune_step_is_reported_and_later_steps_still_run() {
    let fixture = Fixture::new();
    let (socket, server) = fixture.serve(vec![
        plain("200 OK", r#"{"SpaceReclaimed":1}"#),
        plain("500 Internal Server Error", r#"{"message":"network busy"}"#),
        plain("200 OK", r#"{"SpaceReclaimed":2}"#),
        plain("200 OK", r#"{"SpaceReclaimed":3}"#),
        plain("200 OK", r#"{"SpaceReclaimed":4}"#),
    ]);

    let error = clean_at(&socket, &[], &AtomicBool::new(false)).unwrap_err();

    assert_eq!(error, "Docker network cleanup failed: network busy");
    assert_eq!(server.join().unwrap().len(), 5);
}
