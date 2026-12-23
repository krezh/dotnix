use super::*;

fn read(line: &str) -> Request {
    let args: Vec<String> = line.split_whitespace().map(str::to_owned).collect();
    let (options, said) = cli::parse_mixed(LOGS, args, "island logs").unwrap();
    request(options, &said).unwrap()
}

#[test]
fn words_and_options_mix_in_any_order() {
    let request = read("audio=debug --grep sink tray --no-follow");
    assert_eq!(
        request.want.modules,
        [
            ("audio".to_owned(), Some(LevelFilter::DEBUG)),
            ("tray".to_owned(), None)
        ]
    );
    assert_eq!(request.want.text.as_deref(), Some("sink"));
    assert!(!request.follow);
    assert_eq!(
        request.want,
        read("--module audio=debug,tray --grep sink").want
    );
}

#[test]
fn a_stretch_of_time_shows_whole_and_an_earlier_boot_ends() {
    assert_eq!(read("").lines, Some(LINES));
    assert_eq!(read("--since 1h").lines, None);
    assert!(read("--since 1h").follow);
    assert_eq!(read("--since 1h -n 5").lines, Some(5));
    assert!(!read("--boot -1").follow);
}
