//! Regression tests for dropped terminal request frames.
use super::*;

#[rstest::rstest]
fn final_discarded_request_frames_mark_observation_loss() {
    let ready = "{\"version\":1,\"event\":\"listening\",\"host\":\"127.0.0.1\",\"port\":9876}\n";
    let oversized = format!(
        "{{\"version\":1,\"event\":\"request\",\"padding\":\"{}\"}}\n",
        "x".repeat(MAX_LINE_BYTES)
    );
    let truncated = "{\"version\":1,\"event\":\"request\",\"sequence\":1";
    for frame in [oversized.as_str(), truncated] {
        let (tx, rx) = mpsc::channel();
        let log = Arc::new(Mutex::new(ObservationSnapshot::default()));
        read_stdout(Cursor::new(format!("{ready}{frame}")), &tx, &log);
        assert_eq!(
            rx.recv().expect("ready"),
            Ok(9876),
            "readiness should precede the discarded frame"
        );
        let snapshot = log.lock().expect("snapshot");
        assert!(snapshot.lost, "discarded final frame must mark loss");
        assert_eq!(
            snapshot.requests,
            [],
            "discarded frame must not create a request"
        );
        assert!(
            snapshot
                .diagnostics
                .contains("discarded oversized or incomplete frame"),
            "discarded frame category must remain visible without payload"
        );
    }
}

#[rstest::rstest]
fn invalid_utf8_frame_marks_observation_loss() {
    let mut input =
        b"{\"version\":1,\"event\":\"listening\",\"host\":\"127.0.0.1\",\"port\":9876}\n".to_vec();
    input.extend_from_slice(&[b'{', 0xff, b'}', b'\n']);
    let (tx, rx) = mpsc::channel();
    let log = Arc::new(Mutex::new(ObservationSnapshot::default()));
    read_stdout(Cursor::new(input), &tx, &log);
    assert_eq!(
        rx.recv().expect("ready"),
        Ok(9876),
        "readiness should precede the discarded frame"
    );
    let snapshot = log.lock().expect("snapshot");
    assert!(snapshot.lost, "invalid UTF-8 may hide a request");
    assert_eq!(
        snapshot.requests,
        [],
        "discarded frame must not create a request"
    );
}
