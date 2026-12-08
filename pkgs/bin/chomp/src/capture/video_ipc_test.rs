use super::*;

fn sample_status() -> RecordingStatus {
    RecordingStatus {
        output: PathBuf::from("/tmp/recording.mp4"),
        clipboard: true,
        started_at_ms: 1_765_000_000_000,
        target: RecordingTarget {
            mode: RecordingMode::Screen,
            geometry: "0,0 2560x1440".to_string(),
            monitor: Some("DP-1".to_string()),
        },
    }
}

#[test]
fn status_reply_serializes_flat_fields() {
    let response = Response {
        version: PROTOCOL_VERSION,
        result: Ok(RecordingReply::Status(sample_status())),
    };

    let value = serde_json::to_value(&response).unwrap();

    assert_eq!(
        value,
        serde_json::json!({
            "version": 2,
            "result": {
                "Ok": {
                    "status": {
                        "output": "/tmp/recording.mp4",
                        "clipboard": true,
                        "started_at_ms": 1_765_000_000_000u64,
                        "mode": "screen",
                        "geometry": "0,0 2560x1440",
                        "monitor": "DP-1"
                    }
                }
            }
        })
    );
}

#[test]
fn status_reply_round_trips() {
    let encoded = serde_json::to_vec(&RecordingReply::Status(sample_status())).unwrap();

    let decoded: RecordingReply = serde_json::from_slice(&encoded).unwrap();

    match decoded {
        RecordingReply::Status(status) => assert_eq!(status, sample_status()),
        RecordingReply::Stopped { .. } => panic!("expected a status reply"),
    }
}
