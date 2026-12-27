use super::*;
use crate::cleanup::containers::fixture::Fixture;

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
