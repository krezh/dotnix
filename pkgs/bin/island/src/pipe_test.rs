use std::{fs::File, io::Write, time::Duration};

use super::{read_within, write_within};

#[test]
fn reads_until_the_writer_closes() {
    let (reader, mut writer) = std::io::pipe().unwrap();
    writer.write_all(b"hello").unwrap();
    drop(writer);
    assert_eq!(
        read_within(reader, 64, Duration::from_secs(1)).unwrap(),
        b"hello"
    );
}

#[test]
fn reads_no_more_than_asked() {
    let (reader, mut writer) = std::io::pipe().unwrap();
    writer.write_all(b"hello").unwrap();
    assert_eq!(
        read_within(reader, 3, Duration::from_secs(1)).unwrap(),
        b"hel"
    );
}

#[test]
fn a_writer_that_never_finishes_is_given_up_on() {
    let (reader, _writer) = std::io::pipe().unwrap();
    let error = read_within(reader, 64, Duration::from_millis(20)).unwrap_err();
    assert_eq!(error.kind(), std::io::ErrorKind::TimedOut);
}

#[test]
fn a_reader_that_never_reads_is_given_up_on() {
    let (_reader, writer) = std::io::pipe().unwrap();
    let file = File::from(std::os::fd::OwnedFd::from(writer));
    let data = vec![0_u8; 1 << 20];
    let error = write_within(file, &data, Duration::from_millis(20)).unwrap_err();
    assert_eq!(error.kind(), std::io::ErrorKind::TimedOut);
}
