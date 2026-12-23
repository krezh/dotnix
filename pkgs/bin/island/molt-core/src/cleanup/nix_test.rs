use super::*;

#[test]
fn keeps_only_store_paths_from_gc_output() {
    let output = b"finding roots...\n/nix/store/abc-one\nnot a path\n/nix/store/def-two\n";
    assert_eq!(
        dead_store_paths(output),
        ["/nix/store/abc-one", "/nix/store/def-two"]
    );
}

#[test]
fn reads_nix_store_sizes_in_path_order() {
    let paths = vec![
        "/nix/store/abc-one".to_owned(),
        "/nix/store/def-two".to_owned(),
    ];
    assert_eq!(parse_path_sizes(&paths, b"42\n7\n").unwrap(), [42, 7]);
    assert!(parse_path_sizes(&paths, b"42\n").is_err());
    assert!(parse_path_sizes(&paths, b"42\n7\n9\n").is_err());
}

#[test]
fn reads_database_sizes_in_path_order_and_skips_collected_paths() {
    let database =
        std::env::temp_dir().join(format!("molt-nix-db-test-{}.sqlite", std::process::id()));
    let _ = fs::remove_file(&database);
    let connection = Connection::open(&database).unwrap();
    connection
            .execute_batch(
                "CREATE TABLE ValidPaths (id INTEGER PRIMARY KEY, path TEXT UNIQUE NOT NULL, narSize INTEGER);
                 INSERT INTO ValidPaths (path, narSize) VALUES
                     ('/nix/store/abc-one', 42),
                     ('/nix/store/def-two', 7),
                     ('/nix/store/ghi-unsized', NULL);",
            )
            .unwrap();
    drop(connection);
    let paths = [
        "/nix/store/def-two",
        "/nix/store/zzz-collected",
        "/nix/store/abc-one",
        "/nix/store/ghi-unsized",
    ]
    .map(str::to_owned);

    let sizes = database_sizes(database.to_str().unwrap(), &paths).unwrap();

    assert_eq!(sizes, [Some(7), None, Some(42), None]);
    assert!(database_sizes("/nonexistent/db.sqlite", &paths).is_err());
    fs::remove_file(&database).unwrap();
}

#[test]
fn identifies_profile_generations() {
    assert_eq!(
        generation_name(Path::new("/nix/var/nix/profiles/system-42-link")),
        Some(("system".to_owned(), 42))
    );
    assert_eq!(generation_name(Path::new("profile-link")), None);
}
