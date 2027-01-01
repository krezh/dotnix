use super::*;

const MB: u64 = 1024 * 1024;

fn download(stage: Stage, done: u64, total: u64, rate: u64) -> Download {
    Download {
        id: 1,
        name: "a.iso".to_owned(),
        stage,
        total,
        done,
        rate,
    }
}

fn state(downloads: Vec<Download>) -> State {
    State {
        enabled: true,
        downloads: Arc::new(downloads),
        ..State::default()
    }
}

#[test]
fn a_line_says_how_far_it_has_come_or_how_it_ended() {
    let line = |stage, done, total, rate| download(stage, done, total, rate).line(1000);
    assert_eq!(
        line(Stage::Active, 100 * MB, 340 * MB, 2 * MB),
        "100 MB of 340 MB · 2.0 MB/s · 2m left"
    );
    assert_eq!(
        line(Stage::Active, 100 * MB, 340 * MB, 0),
        "100 MB of 340 MB"
    );
    assert_eq!(line(Stage::Active, 30 * MB, 0, MB), "30 MB · 1.0 MB/s");
    assert_eq!(line(Stage::Active, 0, 0, 0), "Starting");
    assert_eq!(
        line(Stage::Paused, 23 * MB, 200 * MB, 0),
        "Paused · 23 MB of 200 MB"
    );
    let finished = |gone| Stage::Finished { at: 980, gone };
    assert_eq!(
        line(finished(false), 86 * MB, 86 * MB, 0),
        "86 MB · just now"
    );
    assert_eq!(
        line(finished(true), 86 * MB, 86 * MB, 0),
        "86 MB · no longer in its folder"
    );
    assert_eq!(
        line(Stage::Failed(reason(6, "end of response")), 0, 0, 0),
        "Cannot download: the connection was lost"
    );
}

#[test]
fn the_droplet_sums_what_is_under_way() {
    let all = state(vec![
        download(Stage::Active, 50, 100, 7),
        download(Stage::Paused, 0, 100, 0),
        download(Stage::Active, 1000, 0, 3),
        download(Stage::Finished { at: 0, gone: false }, 900, 900, 0),
    ]);
    let overall = all.overall();
    assert_eq!(overall.words(), "25%");
    assert_eq!((overall.rate, overall.running), (10, true));
    assert_eq!(all.summary(), "2 active · 10 B/s");

    let paused = state(vec![download(Stage::Paused, 199, 200, 0)]);
    assert!(paused.is_under_way() && !paused.overall().running);
    assert_eq!(paused.overall().words(), "99%", "not rounded up to all");

    let unsized_one = state(vec![download(Stage::Active, 3 * MB, 0, 1)]);
    assert_eq!(unsized_one.overall().words(), "3.0 MB");
    assert!(!state(vec![download(Stage::Failed(String::new()), 1, 2, 0)]).is_under_way());
}

#[test]
fn only_links_the_engine_should_follow_are_taken() {
    assert_eq!(
        link("  HTTPS://h.org/a b".trim_end_matches(" b")),
        Ok("HTTPS://h.org/a".to_owned())
    );
    assert!(link("sftp://h.org/a").is_ok());
    for text in [
        "",
        "h.org/a",
        "file:///etc/passwd",
        "magnet:?xt=1",
        "ftp://h/a",
    ] {
        assert_eq!(link(text), Err(WANTED), "{text}");
    }
    for text in [
        "https://",
        "https:///a",
        "https://h.org/a b",
        "https://h/\na",
    ] {
        assert!(link(text).is_err(), "{text}");
    }
}
