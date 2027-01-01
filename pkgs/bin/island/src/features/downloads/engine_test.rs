use super::*;

#[test]
fn a_progress_line_says_how_far_it_is() {
    assert_eq!(
        read("[#5795db 2.5MiB/24.0MiB(11%) CN:9 DL:1.5KiB ETA:7s]"),
        Some(News::Progress {
            done: 2_621_440,
            total: 25_165_824,
            rate: 1536
        })
    );
    assert_eq!(
        read("[#5795db 0B/0B CN:0 DL:0B]"),
        Some(News::Progress {
            done: 0,
            total: 0,
            rate: 0
        })
    );
}

#[test]
fn a_file_and_how_it_ended_are_read_whole() {
    let path = PathBuf::from("/d/A [notice] b | é.iso");
    assert_eq!(
        read("FILE: /d/A [notice] b | é.iso"),
        Some(News::File(path.clone()))
    );
    assert_eq!(
        read("01/01 16:18:38 [notice] Download complete: /d/A [notice] b | é.iso"),
        Some(News::Complete(path))
    );
    assert_eq!(
        read("01/01 16:21:21 [notice] Download ef3be8b2db0c3c5c failed: HTTP 403"),
        Some(News::Failed("HTTP 403".to_owned()))
    );
}

#[test]
fn anything_else_is_no_news() {
    for line in [
        "",
        " *** Download Progress Summary ***",
        "01/01 16:18:38 [notice] Shutting down",
        "[#5795db SEED(1.0)]",
        "[#5795db many/24.0MiB DL:0B]",
        "[#",
    ] {
        assert_eq!(read(line), None, "{line}");
    }
}

#[test]
fn only_what_was_begun_is_gone_on_with_or_written_over() {
    let link = "https://h.org/a";
    assert_eq!(input(link, &Start::Fresh), "https://h.org/a\n");
    assert_eq!(
        input(link, &Start::Resume("a b".to_owned())),
        "https://h.org/a\n  out=a b\n  continue=true\n"
    );
    assert_eq!(
        input(link, &Start::Over("a b".to_owned())),
        "https://h.org/a\n  out=a b\n  allow-overwrite=true\n"
    );
}
