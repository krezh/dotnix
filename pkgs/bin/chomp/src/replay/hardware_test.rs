use super::{CaptureFilter, alloc_zeroed_video_frame, frame_dimensions, frame_rate};
use crate::replay::vaapi::{empty_video_frame, tests::assert_writable};
use ffmpeg_next::{self as ffmpeg, Rescale, codec, filter, format::Pixel};

#[test]
fn video_dimensions_and_rate_must_fit_ffmpeg_fields() {
    let max = i32::MAX as u32;
    assert_eq!(frame_dimensions(max, max).unwrap(), (i32::MAX, i32::MAX));
    assert!(frame_dimensions(max + 1, 1).is_err());
    assert!(frame_dimensions(1, max + 1).is_err());
    assert!(frame_rate(max + 1).is_err());
    assert!(frame_rate(max / 2 + 1).is_err());
    let (rate, gop) = frame_rate(60).unwrap();
    assert_eq!((rate.0, rate.1, gop), (60, 1, 120));
}

fn software_filter(chain: &str) -> CaptureFilter {
    (*super::FFMPEG).unwrap();
    let mut graph = filter::Graph::new();
    graph
        .add(
            &filter::find("buffer").unwrap(),
            "in",
            "video_size=16x16:pix_fmt=yuv420p:time_base=1/25:pixel_aspect=1/1",
        )
        .unwrap();
    CaptureFilter::connect(graph, chain, "").unwrap()
}

#[test]
fn capture_filter_reuses_graph_without_copying_or_retaining_previous_pixels() {
    let mut filter = software_filter("null");
    let mut seen = Vec::new();
    for pts in [7, 11] {
        let mut input = alloc_zeroed_video_frame(Pixel::YUV420P, 16, 16).unwrap();
        input.set_pts(Some(pts));
        input.data_mut(0)[0] = pts as u8;
        let planes = [0, 1, 2].map(|i| input.data(i).as_ptr());
        filter
            .process(input, |output| {
                assert_eq!(planes, [0, 1, 2].map(|i| output.data(i).as_ptr()));
                // A retained graph reference would prevent writing the output in place.
                assert_writable(output);
                seen.push((output.pts(), output.data(0)[0]));
                Ok(())
            })
            .unwrap();
    }
    assert_eq!(seen, [(Some(7), 7), (Some(11), 11)]);
}

#[test]
fn reused_frame_drains_delayed_and_multiple_filter_outputs() {
    let mut filter = software_filter("fps=50");
    let mut seen = Vec::new();
    for pts in 0..3 {
        let mut input = alloc_zeroed_video_frame(Pixel::YUV420P, 16, 16).unwrap();
        input.set_pts(Some(pts));
        input.data_mut(0)[0] = 40 + pts as u8;
        filter
            .process(input, |output| {
                seen.push((output.pts().unwrap(), output.data(0)[0]));
                Ok(())
            })
            .unwrap();
    }
    assert_eq!(seen, [(0, 40), (1, 40), (2, 41), (3, 41)]);
}

pub(crate) fn encoded_samples(
    pts_ms: &[i64],
) -> (ffmpeg::encoder::video::Encoder, Vec<ffmpeg::Packet>) {
    (*super::FFMPEG).unwrap();
    let codec = ffmpeg::encoder::find(codec::Id::MPEG4).unwrap();
    let mut video = codec::Context::new_with_codec(codec)
        .encoder()
        .video()
        .unwrap();
    video.set_format(Pixel::YUV420P);
    video.set_width(16);
    video.set_height(16);
    video.set_time_base((1, 1000));
    video.set_frame_rate(Some((25, 1)));
    video.set_max_b_frames(0);
    video.set_flags(codec::Flags::GLOBAL_HEADER);
    let mut encoder = video.open().unwrap();
    let mut packets = Vec::with_capacity(pts_ms.len());
    for &pts in pts_ms {
        let mut input = alloc_zeroed_video_frame(Pixel::YUV420P, 16, 16).unwrap();
        input.set_pts(Some(pts));
        encoder.send_frame(&input).unwrap();
        let mut packet = ffmpeg::Packet::empty();
        encoder.receive_packet(&mut packet).unwrap();
        // Match VA-API's unknown duration regardless of what the software encoder supplies.
        packet.set_duration(0);
        packets.push(packet);
    }
    encoder.send_eof().unwrap();
    (encoder, packets)
}

pub(crate) fn assert_decodable_mp4(path: &std::path::Path, pts_ms: &[i64], duration_ms: i64) {
    let mut file = ffmpeg::format::input(path).unwrap();
    let stream = file.streams().best(ffmpeg::media::Type::Video).unwrap();
    let time_base = stream.time_base();
    assert_eq!(stream.duration().rescale(time_base, (1, 1000)), duration_ms);
    let mut decoder = codec::Context::from_parameters(stream.parameters())
        .unwrap()
        .decoder()
        .video()
        .unwrap();
    let mut decoded = empty_video_frame().unwrap();
    let mut timestamps = Vec::with_capacity(pts_ms.len());
    let mut drain = |decoder: &mut ffmpeg::decoder::Video| loop {
        match decoder.receive_frame(&mut decoded) {
            Ok(()) => {
                assert_eq!((decoded.width(), decoded.height()), (16, 16));
                timestamps.push(decoded.pts().unwrap().rescale(time_base, (1, 1000)));
            }
            Err(ffmpeg::Error::Other { errno }) if errno == libc::EAGAIN => break,
            Err(ffmpeg::Error::Eof) => break,
            Err(error) => panic!("Failed to decode MP4: {error}"),
        }
    };
    for (index, (_, packet)) in file.packets().enumerate() {
        let end = pts_ms.get(index + 1).copied().unwrap_or(duration_ms);
        assert_eq!(
            packet.duration().rescale(time_base, (1, 1000)),
            end - pts_ms[index]
        );
        decoder.send_packet(&packet).unwrap();
        drain(&mut decoder);
    }
    decoder.send_eof().unwrap();
    drain(&mut decoder);
    assert_eq!(timestamps, pts_ms);
}
