use super::*;
use crate::replay::hardware::tests::{assert_decodable_mp4, encoded_samples};

#[test]
fn replay_snapshot_survives_encoder_and_ring_replacement() {
    let (encoder, packets) = encoded_samples(&[7000]);
    let parameters = ReplayParameters::from_encoder(encoder.as_ref(), encoder.time_base()).unwrap();
    let mut ring = PacketRing::new(Duration::from_secs(30));
    for packet in packets {
        ring.push(packet, 7_000_000);
    }
    let snapshot = ring.snapshot(None).unwrap();
    let saved_parameters = parameters.snapshot().unwrap();
    ring.clear();
    ring.push(packet(10, true), 8_000_000);
    drop(parameters);
    drop(encoder);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("replay.mp4");
    mux_replay(&path, &snapshot, saved_parameters).unwrap();
    assert_decodable_mp4(&path, &[0], 40);
}

#[test]
fn overlapping_saves_share_payloads_without_rebasing_or_consuming_ring_packets() {
    let (encoder, mut packets) = encoded_samples(&[7000, 7060, 7090]);
    let mut last = packets.pop().unwrap();
    last.set_duration(75);
    let parameters = ReplayParameters::from_encoder(encoder.as_ref(), encoder.time_base()).unwrap();
    let mut ring = PacketRing::new(Duration::from_secs(30));
    let payload = packets[0].data().unwrap().as_ptr();
    for packet in packets {
        let timestamp = packet.pts().unwrap() * 1000;
        ring.push(packet, timestamp);
    }
    let early = ring.snapshot(None).unwrap();
    ring.push(last, 7_090_000);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("replay.mp4");
    mux_replay(&path, &early, parameters.snapshot().unwrap()).unwrap();
    assert_decodable_mp4(&path, &[0, 60], 100);

    let later = ring.snapshot(Some(Duration::from_millis(10))).unwrap();
    let first = later.packets().next().unwrap();
    assert_eq!(first.data().unwrap().as_ptr(), payload);
    assert_eq!(first.pts(), Some(7000));
    assert_eq!(later.duration, Duration::from_millis(90));
    mux_replay(&path, &later, parameters).unwrap();
    assert_decodable_mp4(&path, &[0, 60, 90], 165);
}

#[test]
fn derives_bitrate_from_capture_size() {
    assert_eq!(
        resolve_bitrate_bytes("", 1920, 1080, 60).unwrap(),
        5_000_000
    );
    assert_eq!(
        resolve_bitrate_bytes("", 3840, 2160, 60).unwrap(),
        22_000_000
    );
}

#[test]
fn parses_configured_byte_bitrate() {
    assert_eq!(
        resolve_bitrate_bytes("12 MB", 1920, 1080, 60).unwrap(),
        12_000_000
    );
}

fn packet(size: usize, key: bool) -> ffmpeg::Packet {
    let mut packet = ffmpeg::Packet::new(size);
    if key {
        packet.set_flags(ffmpeg::codec::packet::Flags::KEY);
    }
    packet
}

#[test]
fn duration_eviction_preserves_a_decodable_keyframe() {
    let mut ring = PacketRing::new(Duration::from_secs(2));
    ring.push(packet(10, true), 0);
    ring.push(packet(10, false), 1_000_000);
    ring.push(packet(10, true), 2_000_000);
    ring.push(packet(10, false), 4_000_000);

    let snapshot = ring.snapshot(None).unwrap();
    assert_eq!(snapshot.packets().count(), 2);
    assert!(snapshot.packets().next().unwrap().is_key());
    assert_eq!(ring.buffered_duration(), Duration::from_secs(2));
}

#[test]
fn byte_eviction_advances_to_the_next_keyframe() {
    let mut ring = PacketRing::new(Duration::from_secs(30));
    ring.set_max_bytes(25);
    ring.push(packet(10, true), 0);
    let early = ring.snapshot(None).unwrap();
    ring.push(packet(10, false), 1_000_000);
    ring.push(packet(10, true), 2_000_000);

    let latest = ring.snapshot(None).unwrap();
    assert_eq!(latest.packets().count(), 1);
    assert_eq!(ring.bytes, 10);
    assert!(latest.packets().next().unwrap().is_key());
    assert_eq!(early.packets().next().unwrap().size(), 10);
}

#[test]
fn oversized_gop_discards_interframes_until_the_next_keyframe() {
    let mut ring = PacketRing::new(Duration::from_secs(30));
    ring.set_max_bytes(15);
    ring.push(packet(10, true), 0);
    ring.push(packet(10, false), 1_000_000);
    ring.push(packet(10, false), 2_000_000);

    assert!(ring.snapshot(None).is_none());
    assert_eq!(ring.bytes, 0);

    ring.push(packet(10, true), 3_000_000);
    let snapshot = ring.snapshot(None).unwrap();
    assert_eq!(snapshot.packets().count(), 1);
    assert!(snapshot.packets().next().unwrap().is_key());
}

#[test]
fn snapshot_slices_from_nearest_keyframe() {
    let mut ring = PacketRing::new(Duration::from_secs(30));
    // Keyframe at 0s, P-frames at 1s, 2s
    ring.push(packet(10, true), 0);
    ring.push(packet(10, false), 1_000_000);
    ring.push(packet(10, false), 2_000_000);
    // Keyframe at 3s, P-frame at 4s
    ring.push(packet(10, true), 3_000_000);
    ring.push(packet(10, false), 4_000_000);

    let longer = ring.snapshot(Some(Duration::from_secs(2))).unwrap();
    assert_eq!(longer.packets().count(), 5);
    assert_eq!(longer.duration, Duration::from_secs(4));

    let shorter = ring.snapshot(Some(Duration::from_secs(1))).unwrap();
    assert_eq!(shorter.packets().count(), 2);
    assert!(shorter.packets().next().unwrap().is_key());
    assert_eq!(shorter.duration, Duration::from_secs(1));

    let full = ring.snapshot(None).unwrap();
    assert_eq!(full.packets().count(), 5);
    assert_eq!(full.duration, Duration::from_secs(4));
}

#[test]
fn set_duration_evicts_older_packets() {
    let mut ring = PacketRing::new(Duration::from_secs(30));
    ring.push(packet(10, true), 0);
    ring.push(packet(10, false), 10_000_000);
    ring.push(packet(10, true), 20_000_000);
    ring.push(packet(10, false), 25_000_000);

    assert_eq!(ring.buffered_duration(), Duration::from_secs(25));

    ring.set_duration(Duration::from_secs(5));
    let snapshot = ring.snapshot(None).unwrap();
    assert_eq!(snapshot.packets().count(), 2);
    assert_eq!(snapshot.duration, Duration::from_secs(5));
    assert!(snapshot.packets().next().unwrap().is_key());
}

fn tagged_window(address: &str, title: &str, focus_history_id: i64) -> TaggedWindow {
    TaggedWindow {
        address: address.to_string(),
        capture_handle: CaptureHandle::Foreign(address.to_string()),
        class: "steam_app_default".to_string(),
        title: title.to_string(),
        focus_history_id,
    }
}

fn selected<'a>(windows: &'a [TaggedWindow], current: Option<&str>) -> Option<&'a str> {
    select_target(windows, current).map(|window| window.address.as_str())
}

#[test]
fn hands_capture_from_launcher_to_game_and_keeps_it_when_focus_leaves() {
    let mut windows = vec![tagged_window("1", "Battle.net", 0)];
    assert_eq!(selected(&windows, None), Some("1"));

    windows[0].focus_history_id = 1;
    windows.push(tagged_window("2", "World of Warcraft", 0));
    assert_eq!(selected(&windows, Some("1")), Some("2"));

    windows[0].focus_history_id = 4;
    windows[1].focus_history_id = 2;
    assert_eq!(selected(&windows, Some("2")), Some("2"));

    windows.remove(1);
    assert_eq!(selected(&windows, Some("2")), Some("1"));
    assert!(select_target(&[], Some("2")).is_none());
}

#[test]
fn keeps_the_target_when_focus_leaves_every_umbriel_match() {
    let mut windows = vec![
        tagged_window("a", "Launcher", 1),
        tagged_window("b", "Game", 0),
    ];
    assert_eq!(selected(&windows, None), Some("b"));

    windows[1].focus_history_id = 1;
    assert_eq!(selected(&windows, Some("b")), Some("b"));
}

#[test]
fn ignores_never_focused_windows_until_no_focused_target_remains() {
    let mut windows = vec![
        tagged_window("1", "Battle.net", 1),
        tagged_window("2", "Game splash", -1),
    ];
    assert_eq!(selected(&windows, Some("2")), Some("1"));

    windows[0].focus_history_id = -1;
    assert_eq!(selected(&windows, Some("2")), Some("2"));
    assert_eq!(selected(&windows, None), Some("1"));
}
