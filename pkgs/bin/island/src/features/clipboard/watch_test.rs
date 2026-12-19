use std::{
    io::{self, Write},
    time::{Duration, Instant},
};

use crate::pipe::readable;

#[test]
fn readable_respects_deadline_and_detects_ready_pipe() {
    let (reader, mut writer) = io::pipe().unwrap();
    let expired = Instant::now() - Duration::from_millis(1);
    assert!(readable(&reader, expired).is_err());
    assert!(readable(&reader, Instant::now() + Duration::from_millis(5)).is_err());

    writer.write_all(b"x").unwrap();
    assert!(readable(&reader, Instant::now() + Duration::from_millis(50)).is_ok());
}
