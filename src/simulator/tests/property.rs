//! Compare the bounded protocol history with independent reference models.

use proptest::prelude::*;

use super::*;

fn request(sequence: u64) -> String {
    format!(
        r#"{{"version":1,"event":"request","sequence":{sequence},"method":"POST","route":"/reply","status":201}}"#
    )
}

fn collect(input: &str) -> ObservationSnapshot {
    let log = Arc::new(Mutex::new(ObservationSnapshot::default()));
    let (tx, _rx) = mpsc::channel();
    read_stdout(Cursor::new(input), &tx, &log);
    log.lock().expect("read final event log").clone()
}

#[rstest::rstest]
#[case::contiguous(2, false)]
#[case::gap(3, true)]
fn request_continuity(#[case] second: u64, #[case] lost: bool) {
    let snapshot = collect(&format!("{}\n{}\n", request(1), request(second)));
    assert_eq!(snapshot.lost, lost, "loss indicator for 1 then {second}");
    assert_eq!(
        snapshot.requests,
        [1, second].map(|sequence| RequestObservation {
            sequence,
            method: "POST".to_owned(),
            route: "/reply".to_owned(),
            status: 201,
        }),
        "both requests must preserve all event fields in arrival order"
    );
}

#[rstest::rstest]
#[case::missing_route(r#","route":"/reply""#, "")]
#[case::status_overflow(r#""status":201"#, r#""status":65536"#)]
#[case::wrong_version(r#""version":1"#, r#""version":2"#)]
fn invalid_request_marks_loss_without_recording_request(
    #[case] field: &str,
    #[case] replacement: &str,
) {
    let input = request(1).replace(field, replacement);
    let snapshot = collect(&format!("{input}\n"));
    assert!(snapshot.lost, "invalid {field} must mark loss");
    assert!(
        snapshot.requests.is_empty(),
        "incomplete request must not enter history"
    );
    assert_eq!(
        snapshot.diagnostics, "discarded invalid request event\n",
        "invalid {field} must produce only a redacted category"
    );
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    #[test]
    fn bounded_history_preserves_arrival_order(
        sequences in prop_oneof![
            prop::collection::vec(0_u64..=2048, 0..=MAX_REQUESTS+64),
            prop::collection::vec(any::<u64>(), MAX_REQUESTS..=MAX_REQUESTS+64),
            (0..=MAX_REQUESTS+64).prop_map(|size| (1_u64..).take(size).collect::<Vec<_>>()),
        ],
    ) {
        let mut input = String::new();
        for &sequence in &sequences {
            input.push_str(&request(sequence));
            input.push('\n');
        }
        let snapshot = collect(&input);
        let expected = sequences.iter().skip(sequences.len().saturating_sub(MAX_REQUESTS)).copied().collect::<Vec<_>>();
        let actual = snapshot.requests.iter().map(|r| r.sequence).collect::<Vec<_>>();
        prop_assert!(actual.len() <= MAX_REQUESTS, "request history exceeded capacity");
        prop_assert_eq!(actual, expected, "eviction must retain the arrival-order suffix");
        let lost = sequences.len() > MAX_REQUESTS || sequences.iter().copied().zip(1_u64..).any(|(n, ordinal)| n != ordinal);
        prop_assert_eq!(snapshot.lost, lost, "loss must record discontinuity or eviction");
    }

    #[test]
    fn diagnostic_tail_matches_utf8_suffix(categories in prop::collection::vec((prop_oneof![Just('é'), Just('🦊'), any::<char>()], 1..=512_usize), 1..=70)) {
        let log = Arc::new(Mutex::new(ObservationSnapshot::default()));
        let mut expected = String::new();
        for (symbol, count) in categories {
            let category = symbol.to_string().repeat(count);
            protocol::record_diagnostic(&log, &category);
            let entry = format!("{category}\n");
            expected.push_str(&entry);
            if expected.len() > MAX_DIAGNOSTIC_BYTES {
                let excess = expected.len() - MAX_DIAGNOSTIC_BYTES;
                let boundary = (excess..=expected.len())
                    .find(|&index| expected.is_char_boundary(index))
                    .expect("the end of a UTF-8 string is a boundary");
                expected = expected.get(boundary..).expect("selected UTF-8 boundary").to_owned();
            }
            let snapshot = log.lock().expect("read diagnostics");
            prop_assert_eq!(&snapshot.diagnostics, &expected, "retained UTF-8 suffix differs after category of {} bytes", entry.len());
            prop_assert!(snapshot.diagnostics.len() <= MAX_DIAGNOSTIC_BYTES, "diagnostic byte budget exceeded");
        }
    }

    #[test]
    fn frame_budget_includes_terminating_newline(size in MAX_LINE_BYTES-2..=MAX_LINE_BYTES+2) {
        let frame = format!("{:<width$}\n", request(1), width=size-1);
        let snapshot = collect(&frame);
        prop_assert_eq!(snapshot.lost, size > MAX_LINE_BYTES, "incorrect loss for frame size {}", size);
        prop_assert_eq!(snapshot.requests.len(), usize::from(size <= MAX_LINE_BYTES), "incorrect classification for {} bytes",size);
    }
}

#[rstest::rstest]
fn oversized_diagnostic_is_replaced_with_a_bounded_label() {
    let log = Arc::new(Mutex::new(ObservationSnapshot::default()));
    protocol::record_diagnostic(&log, &"x".repeat(MAX_DIAGNOSTIC_BYTES));
    let snapshot = log.lock().expect("read bounded diagnostic");
    assert_eq!(
        snapshot.diagnostics, "discarded oversized diagnostic\n",
        "an oversized category must never exceed the diagnostic budget"
    );
}

#[rstest::rstest]
fn multibyte_diagnostic_tail_retains_earlier_suffix_after_truncation() {
    let log = Arc::new(Mutex::new(ObservationSnapshot::default()));
    let category = "🦊".repeat(2_000);
    for _ in 0..3 {
        protocol::record_diagnostic(&log, &category);
    }
    let complete = format!("{category}\n").repeat(3);
    let excess = complete.len() - MAX_DIAGNOSTIC_BYTES;
    let boundary = (excess..=complete.len())
        .find(|&index| complete.is_char_boundary(index))
        .expect("the end of a UTF-8 string is a boundary");
    let snapshot = log.lock().expect("read truncated diagnostics");
    assert_eq!(
        snapshot.diagnostics,
        complete.get(boundary..).expect("selected UTF-8 boundary"),
        "truncation must retain every UTF-8-safe byte of the diagnostic suffix"
    );
}

struct BrokenPipe;

impl io::Read for BrokenPipe {
    fn read(&mut self, _output: &mut [u8]) -> io::Result<usize> {
        Err(io::Error::new(
            io::ErrorKind::BrokenPipe,
            "sensitive details",
        ))
    }
}

#[rstest::rstest]
fn read_failure_is_distinct_from_eof() {
    let log = Arc::new(Mutex::new(ObservationSnapshot::default()));
    let (tx, rx) = mpsc::channel();
    read_stdout(BrokenPipe, &tx, &log);
    assert_eq!(
        rx.try_recv(),
        Ok(Err(ReadinessFailure::StdoutRead(io::ErrorKind::BrokenPipe))),
        "startup must preserve the I/O error kind"
    );
    let snapshot = log.lock().expect("inspect failed stream");
    assert!(snapshot.lost, "failed stream may have lost requests");
    assert_eq!(
        snapshot.diagnostics, "runner stdout read failed\n",
        "error text must not enter diagnostics"
    );
}

#[test]
fn poisoned_history_retains_the_first_request_and_marks_loss() {
    let log = Arc::new(Mutex::new(ObservationSnapshot::default()));
    poison_history(Arc::clone(&log));
    let (tx, _rx) = mpsc::channel();
    let input = format!("{}\n", request(1));
    let healthy = collect(&input);
    assert!(!healthy.lost, "the first request has no sequence gap");
    assert_eq!(healthy.requests.len(), 1, "control must retain the request");
    read_stdout(Cursor::new(input), &tx, &log);
    let recovered = log
        .lock()
        .expect_err("readers must still detect poisoning")
        .into_inner();
    assert!(recovered.lost, "recovery must mark incomplete evidence");
    assert_eq!(
        recovered.requests, healthy.requests,
        "recovery dropped the first request"
    );
}
