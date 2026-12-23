use std::io::{BufRead, BufReader};
use std::os::unix::net::UnixListener;
use std::sync::atomic::AtomicU64;
use std::thread::{self, JoinHandle};

use super::*;

static FIXTURE_ID: AtomicU64 = AtomicU64::new(0);

struct Fixture {
    root: PathBuf,
}

impl Fixture {
    fn new() -> Self {
        let id = FIXTURE_ID.fetch_add(1, Ordering::Relaxed);
        let root = env::temp_dir().join(format!(
            "molt-docker-cleanup-test-{}-{id}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        Self { root }
    }

    /// Serves one canned response per connection and returns the request lines it saw.
    fn serve(&self, responses: Vec<String>) -> (PathBuf, JoinHandle<Vec<String>>) {
        let socket = self.root.join("docker.sock");
        let listener = UnixListener::bind(&socket).unwrap();
        let server = thread::spawn(move || {
            responses
                .into_iter()
                .map(|response| {
                    let (mut stream, _) = listener.accept().unwrap();
                    let mut reader = BufReader::new(stream.try_clone().unwrap());
                    let mut request_line = String::new();
                    reader.read_line(&mut request_line).unwrap();
                    let mut header = String::new();
                    while reader.read_line(&mut header).unwrap() > 0 && header != "\r\n" {
                        header.clear();
                    }
                    stream.write_all(response.as_bytes()).unwrap();
                    request_line.trim_end().to_owned()
                })
                .collect()
        });
        (socket, server)
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

fn plain(status: &str, body: &str) -> String {
    format!(
        "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",
        body.len()
    )
}

fn chunked(body: &str) -> String {
    let (first, second) = body.split_at(body.len() / 2);
    format!(
        "HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n{:x}\r\n{first}\r\n{:x};ext=1\r\n{second}\r\n0\r\n\r\n",
        first.len(),
        second.len()
    )
}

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
fn volume_names_are_one_path_segment() {
    assert_eq!(path_segment("my_vol-1.2"), "my_vol-1.2");
    assert_eq!(path_segment("a/b c"), "a%2Fb%20c");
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
fn docker_host_takes_precedence() {
    let fixture = Fixture::new();
    assert_eq!(
        resolve_socket(
            Some("unix:///run/user/1000/docker.sock"),
            Some("remote"),
            Some(&fixture.root)
        )
        .unwrap(),
        Path::new("/run/user/1000/docker.sock")
    );
    assert!(
        resolve_socket(Some("tcp://10.0.0.1:2376"), None, None)
            .unwrap_err()
            .contains("only unix://")
    );
}

#[test]
fn context_is_resolved_from_meta_files() {
    let fixture = Fixture::new();
    let meta = fixture.root.join("contexts/meta/0123abcd");
    fs::create_dir_all(&meta).unwrap();
    fs::write(
            meta.join("meta.json"),
            r#"{"Name":"rootless","Endpoints":{"docker":{"Host":"unix:///run/user/1000/docker.sock"}}}"#,
        )
        .unwrap();
    fs::write(
        fixture.root.join("config.json"),
        r#"{"currentContext":"rootless"}"#,
    )
    .unwrap();

    assert_eq!(
        resolve_socket(None, None, Some(&fixture.root)).unwrap(),
        Path::new("/run/user/1000/docker.sock")
    );
    assert_eq!(
        resolve_socket(None, Some("default"), Some(&fixture.root)).unwrap(),
        Path::new(DEFAULT_SOCKET)
    );
    assert!(resolve_socket(None, Some("missing"), Some(&fixture.root)).is_err());
}

#[test]
fn falls_back_to_default_socket() {
    let fixture = Fixture::new();
    assert_eq!(
        resolve_socket(None, None, Some(&fixture.root)).unwrap(),
        Path::new(DEFAULT_SOCKET)
    );
    assert_eq!(
        resolve_socket(None, None, None).unwrap(),
        Path::new(DEFAULT_SOCKET)
    );
}
