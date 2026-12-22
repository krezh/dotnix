use super::*;
use crate::replay::hardware::tests::{assert_decodable_mp4, encoded_samples};

#[test]
fn recording_stream_keeps_codec_parameters_after_encoder_drop() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("capture.mp4");
    let (encoder, packets) = encoded_samples(&[7000]);
    let mut writer = VideoWriter::new(&path, encoder.as_ref(), encoder.time_base()).unwrap();
    drop(encoder);
    writer.write(packets).unwrap();
    writer.finish().unwrap();
    assert_decodable_mp4(&path, &[0], 40);
}

#[test]
fn recording_keeps_irregular_timestamps_and_displays_the_last_frame() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("capture.mp4");
    let (encoder, packets) = encoded_samples(&[7000, 7020, 7090]);
    let mut writer = VideoWriter::new(&path, encoder.as_ref(), encoder.time_base()).unwrap();
    for packet in packets {
        writer.write(vec![packet]).unwrap();
    }
    writer.finish().unwrap();
    assert_decodable_mp4(&path, &[0, 20, 90], 130);
}

fn options(bitrate: &str, encode_resolution: &str, max_fps: u32) -> RecordingOptions {
    RecordingOptions {
        bitrate: bitrate.to_string(),
        encode_resolution: encode_resolution.to_string(),
        max_fps,
        codec: "auto".to_string(),
        cursor: true,
    }
}

#[test]
fn keeps_a_configured_bitrate() {
    assert_eq!(
        resolve_bitrate(&options("15 MB", "", 60), 2560, 1440),
        "15 MB"
    );
}

#[test]
fn scales_the_bitrate_with_the_recorded_area() {
    let options = options("", "", 60);
    assert_eq!(resolve_bitrate(&options, 1920, 1080), "5 MB");
    assert_eq!(resolve_bitrate(&options, 2560, 1440), "10 MB");
    assert_eq!(resolve_bitrate(&options, 3840, 2160), "22 MB");
}

#[test]
fn sizes_the_bitrate_to_the_encoder_resolution() {
    let options = options("", "1920x1080", 60);
    let (width, height) = output_dimensions(&options, 2560, 1440).unwrap();
    assert_eq!(resolve_bitrate(&options, width, height), "5 MB");
}

struct FakeSource {
    encoder: ffmpeg::encoder::video::Encoder,
    frames: std::collections::VecDeque<Result<Vec<ffmpeg::Packet>>>,
}

impl FrameSource for FakeSource {
    fn stream(&self) -> (&ffmpeg::codec::Context, ffmpeg::Rational) {
        (self.encoder.as_ref(), self.encoder.time_base())
    }

    fn next_packets(&mut self) -> Result<Vec<ffmpeg::Packet>> {
        self.frames.pop_front().unwrap()
    }

    fn finish(&mut self) -> Result<Vec<ffmpeg::Packet>> {
        Ok(Vec::new())
    }
}

/// Runs a session over frames at 0, 20 and 40 ms with `second` between the last two.
fn session(
    path: &Path,
    second: anyhow::Error,
    stop_after: usize,
    client: Option<UnixStream>,
) -> Result<()> {
    let (encoder, packets) = encoded_samples(&[0, 20, 40]);
    let mut packets = packets.into_iter();
    let first = vec![packets.next().unwrap()];
    let mut frames: std::collections::VecDeque<_> =
        packets.map(|packet| Ok(vec![packet])).collect();
    frames.insert(1, Err(second));
    let mut source = FakeSource { encoder, frames };
    let (codec, time_base) = source.stream();
    let mut writer = VideoWriter::new(path, codec, time_base).unwrap();
    writer.write(first).unwrap();
    let mut client = client;
    let mut polls = 0;
    run_session(
        &mut source,
        writer,
        || {
            polls += 1;
            Ok((polls > stop_after).then(|| client.take().unwrap()))
        },
        Duration::ZERO,
        path,
        false,
    )
}

#[test]
fn a_capture_timeout_skips_the_frame_and_keeps_recording() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("capture.mp4");
    let (client, _reader) = UnixStream::pair().unwrap();
    let timeout = anyhow::Error::from(CaptureTimeout).context("Waiting for the compositor");
    session(&path, timeout, 3, Some(client)).unwrap();
    assert_decodable_mp4(&path, &[0, 20, 40], 80);
}

#[test]
fn a_capture_error_ends_the_recording_but_keeps_the_footage() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("capture.mp4");
    let error = session(&path, anyhow::anyhow!("monitor unplugged"), 9, None).unwrap_err();
    let shown = format!("{error:#}");
    assert!(shown.contains("saved to") && shown.contains("monitor unplugged"));
    assert_decodable_mp4(&path, &[0, 20], 60);
}

#[test]
fn a_stop_client_that_left_does_not_cost_the_footage() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("capture.mp4");
    let (client, reader) = UnixStream::pair().unwrap();
    drop(reader);
    let timeout = anyhow::Error::from(CaptureTimeout);
    assert!(session(&path, timeout, 3, Some(client)).is_err());
    assert_decodable_mp4(&path, &[0, 20, 40], 80);
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
}
