//! Validate readiness, redacted request classification and child teardown.
use std::io::Cursor;

use super::*;

#[test]
fn readiness_rejects_unusable_addresses() {
    for (event, expected) in [
        (
            json!({"version":1,"host":"127.0.0.1","port":1234}),
            Some(1234),
        ),
        (json!({"version":1,"host":"0.0.0.0","port":1234}), None),
        (json!({"version":2,"host":"127.0.0.1","port":1234}), None),
        (json!({"version":1,"host":"127.0.0.1","port":0}), None),
        (json!({"version":1,"host":"127.0.0.1","port":1.5}), None),
        (json!({"version":1,"host":"127.0.0.1","port":1}), Some(1)),
        (
            json!({"version":1,"host":"127.0.0.1","port":65535}),
            Some(65535),
        ),
        (json!({"version":1,"host":"127.0.0.1","port":65536}), None),
    ] {
        assert_eq!(
            valid_port(&event),
            expected,
            "readiness classification for {event}"
        );
    }
}

#[test]
fn malformed_known_events_do_not_create_a_server() {
    for line in [
        r#"{"version":1,"event":"listening","host":"0.0.0.0","port":80}"#,
        r#"{"version":1,"event":"error"}"#,
        r#"{"version":2,"event":"error","message":"bad"}"#,
    ] {
        let (tx, rx) = mpsc::channel();
        let log = Arc::new(Mutex::new(ObservationSnapshot::default()));
        read_stdout(Cursor::new(format!("{line}\n")), &tx, &log);
        assert!(
            rx.recv().expect("classified event").is_err(),
            "malformed event must fail startup"
        );
    }
}

#[test]
fn unknown_event_and_additive_fields_are_classified() {
    let lines = concat!(
        "{\"version\":1,\"event\":\"future\"}\n",
        "{\"version\":1,\"event\":\"listening\",\"host\":\"127.0.0.1\",\"port\":1234,\"extension\"",
        ":true}\n",
    );
    let (tx, rx) = mpsc::channel();
    let log = Arc::new(Mutex::new(ObservationSnapshot::default()));
    read_stdout(Cursor::new(lines), &tx, &log);
    assert_eq!(
        rx.recv().expect("event").expect("listening"),
        1234,
        "additive event accepted"
    );
    assert!(
        log.lock()
            .expect("log lock")
            .diagnostics
            .contains("unknown event"),
        "unknown event recorded without payload"
    );
}

proptest::proptest! {
    #[test]
    fn arbitrary_noise_cannot_create_readiness(prefix in "[a-zA-Z0-9 ]{0,256}") {
        let (tx, rx) = mpsc::channel();
        let log = Arc::new(Mutex::new(ObservationSnapshot::default()));
        read_stdout(Cursor::new(format!("{prefix}\n")), &tx, &log);
        proptest::prop_assert!(rx.recv().expect("terminal event").is_err(), "noise must not create an endpoint");
    }
}

#[test]
fn oversized_noise_is_discarded_before_readiness() {
    let input = format!(
        "{}\n{{\"version\":1,\"event\":\"listening\",\"host\":\"127.0.0.1\",\"port\":4567}}\n",
        "x".repeat(MAX_LINE_BYTES * 32)
    );
    let (tx, rx) = mpsc::channel();
    let log = Arc::new(Mutex::new(ObservationSnapshot::default()));
    read_stdout(Cursor::new(input), &tx, &log);
    assert_eq!(
        rx.recv().expect("readiness event").expect("valid port"),
        4567,
        "large noise must not prevent later readiness"
    );
}

#[cfg(unix)]
fn silent_child() -> io::Result<(tempfile::TempDir, cap_std::fs::Dir, Command)> {
    let directory = tempfile::tempdir()?;
    let pid_path = directory.path().join("child.pid");
    let pid_dir =
        cap_std::fs::Dir::open_ambient_dir(directory.path(), cap_std::ambient_authority())?;
    let mut command = Command::new("sh");
    command
        .args(["-c", r#"echo $$ > "$1"; exec sleep 30"#, "probe"])
        .arg(pid_path);
    Ok((directory, pid_dir, command))
}

#[cfg(unix)]
#[test]
fn startup_timeout_reaps_a_silent_child() {
    use nix::{errno::Errno, sys::signal::kill, unistd::Pid};
    let (_directory, pid_dir, command) = silent_child().expect("prepare silent child fixture");
    let begun = Instant::now();
    let result = Simulator::start_with_command(
        &SimulatorConfig::default(),
        command,
        Duration::from_millis(500),
        mpsc::channel(),
    );
    assert!(
        matches!(result, Err(SimulatorError::ReadinessTimeout(_))),
        "a live silent child must time out"
    );
    let marker = pid_dir.read_to_string("child.pid").expect("child started");
    let pid = Pid::from_raw(marker.trim().parse().expect("numeric PID"));
    assert_eq!(kill(pid, None), Err(Errno::ESRCH), "child survived timeout");
    assert_eq!(
        nix::sys::wait::waitpid(pid, Some(nix::sys::wait::WaitPidFlag::WNOHANG)),
        Err(Errno::ECHILD),
        "timeout must reap the known child"
    );
    assert!(
        begun.elapsed() < Duration::from_secs(6),
        "timeout cleanup must be bounded"
    );
}

#[cfg(unix)]
#[test]
fn forced_shutdown_reaps_child_ignoring_stdin() {
    let mut command = Command::new("sh");
    command.args([
        "-c",
        concat!(
            "printf '%s\\n' ",
            "'{\"version\":1,\"event\":\"listening\",\"host\":\"127.0.0.1\",\"port\":4321}'; ",
            "trap '' TERM; exec sleep 30",
        ),
    ]);
    let mut runner = Simulator::start_with_command(
        &SimulatorConfig::default(),
        command,
        Duration::from_secs(1),
        mpsc::channel(),
    )
    .expect("fake readiness");
    let begun = Instant::now();
    assert!(
        matches!(runner.stop(), Err(SimulatorError::Shutdown(_))),
        "forced kill cannot confirm a clean shutdown"
    );
    assert!(
        begun.elapsed() >= GRACEFUL_TIMEOUT,
        "child should require escalation"
    );
    assert!(
        begun.elapsed() < Duration::from_secs(6),
        "forced stop must be bounded"
    );
}

#[test]
fn reader_keeps_request_after_readiness() {
    let input = concat!(
        "noise\n",
        "{\"version\":1,\"event\":\"listening\",\"host\":\"127.0.0.1\",\"port\":4567}\n",
        "{\"version\":1,\"event\":\"request\",\"sequence\":1,\"method\":\"POST\",\"route\":\"/",
        "repos/a/b/issues/1/comments\",\"status\":201}\n"
    );
    let (tx, rx) = mpsc::channel();
    let log = Arc::new(Mutex::new(ObservationSnapshot::default()));
    read_stdout(Cursor::new(input), &tx, &log);
    assert_eq!(
        rx.recv().expect("readiness event").expect("valid port"),
        4567,
        "listener port"
    );
    assert_eq!(
        log.lock().expect("events lock").requests.len(),
        1,
        "request retained"
    );
}

#[cfg(unix)]
#[tokio::test(flavor = "current_thread")]
async fn cancelling_startup_does_not_leave_a_child() {
    use nix::{errno::Errno, sys::signal::kill, unistd::Pid};
    let (_directory, pid_dir, command) = silent_child().expect("prepare silent child fixture");
    let task = tokio::spawn(Simulator::start_with_runner(
        SimulatorConfig::default(),
        command,
    ));
    let deadline = Instant::now() + Duration::from_secs(2);
    while pid_dir
        .read_to_string("child.pid")
        .unwrap_or_default()
        .trim()
        .is_empty()
        && Instant::now() < deadline
    {
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    assert!(
        pid_dir.exists("child.pid"),
        "fake child must have started before cancellation"
    );
    let pid: i32 = pid_dir
        .read_to_string("child.pid")
        .expect("pid file")
        .trim()
        .parse()
        .expect("numeric pid");
    task.abort();
    let reaped_deadline = Instant::now() + Duration::from_secs(5);
    while kill(Pid::from_raw(pid), None) != Err(Errno::ESRCH) && Instant::now() < reaped_deadline {
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    assert_eq!(
        kill(Pid::from_raw(pid), None),
        Err(Errno::ESRCH),
        "cancelled startup must reap owned child"
    );
}

#[cfg(unix)]
#[test]
fn shutdown_rejects_unsuccessful_runner_exit() {
    let mut command = Command::new("sh");
    command.args(["-c",r#"echo '{"version":1,"event":"listening","host":"127.0.0.1","port":1234}'; cat >/dev/null; exit 7"#]);
    let mut server = Simulator::start_with_command(
        &SimulatorConfig::default(),
        command,
        Duration::from_secs(2),
        mpsc::channel(),
    )
    .expect("expected readiness");
    assert!(
        matches!(server.stop(), Err(SimulatorError::Shutdown(_))),
        "an unsuccessful exit must fail explicit shutdown"
    );
}

#[test]
fn observation_overflow_preserves_a_bounded_tail_and_signals_loss() {
    let mut input = String::new();
    for sequence in 1..=MAX_REQUESTS + 1 {
        input.push_str(&json!({"version":1,"event":"request","sequence":sequence,"route":"/user","method":"GET","status":200}).to_string());
        input.push('\n');
    }
    let (tx, _rx) = mpsc::channel();
    let log = Arc::new(Mutex::new(ObservationSnapshot::default()));
    read_stdout(Cursor::new(input), &tx, &log);
    let snapshot = log.lock().expect("events lock");
    assert!(snapshot.lost, "eviction must be observable");
    assert_eq!(snapshot.requests.len(), MAX_REQUESTS, "retention limit");
    assert_eq!(
        snapshot.requests.first().map(|entry| entry.sequence),
        Some(2),
        "expected oldest event evicted"
    );
}

#[rstest::rstest]
#[case::reported_error(
    r#"{"version":1,"event":"error","message":"sensitive-value"}"#,
    ReadinessFailure::RunnerRefusal
)]
#[case::missing_port(
    r#"{"version":1,"event":"listening","host":"127.0.0.1"}"#,
    ReadinessFailure::MalformedReadiness
)]
#[case::exit_before_ready("unclassified sensitive-value", ReadinessFailure::PrematureExit)]
fn startup_reports_only_safe_categories(#[case] line: &str, #[case] category: ReadinessFailure) {
    let (tx, rx) = mpsc::channel();
    let log = Arc::new(Mutex::new(ObservationSnapshot::default()));
    read_stdout(Cursor::new(format!("{line}\n")), &tx, &log);
    let outcome = rx.recv().expect("terminal event");
    assert_eq!(
        outcome,
        Err(category),
        "startup category must omit raw output"
    );
    let events = log.lock().expect("events lock");
    assert!(
        !events.diagnostics.contains("sensitive-value"),
        "diagnostics exposed raw output"
    );
}

proptest::proptest! {
    #[test]
    fn noise_cannot_hide_or_reverse_failure(prefix in proptest::collection::vec("[a-z]{1,30}", 0..20)) {
        let valid = json!({"version":1,"event":"listening","host":"127.0.0.1","port":9876});
        for (event, expected) in [
            (json!({"version":1,"event":"error","message":"refused"}), ReadinessFailure::RunnerRefusal),
            (json!({"version":1,"event":"error"}), ReadinessFailure::MalformedReadiness),
            (json!({"version":1,"event":"listening","host":"127.0.0.1"}), ReadinessFailure::MalformedReadiness),
        ] {
            let (tx,rx) = mpsc::channel();
            let log = Arc::new(Mutex::new(ObservationSnapshot::default()));
            // A later valid frame must not supply a port after terminal failure.
            let text = format!("{}\n{event}\n{valid}\n", prefix.join("\n"));
            read_stdout(Cursor::new(text), &tx, &log);
            drop(tx);
            proptest::prop_assert_eq!(rx.try_recv(), Ok(Err(expected)), "incorrect failure for {}", event);
            proptest::prop_assert_eq!(rx.try_recv(), Err(mpsc::TryRecvError::Disconnected), "unexpected port after failure");
        }
    }

    #[test]
    fn noise_sequences_do_not_hide_readiness(prefix in proptest::collection::vec("[a-z]{1,30}", 0..20)) {
        let (tx,rx)=mpsc::channel();
        let log = Arc::new(Mutex::new(ObservationSnapshot::default()));
        let text=format!("{}\n{{\"version\":1,\"event\":\"listening\",\"host\":\"127.0.0.1\",\"port\":9876}}\n",prefix.join("\n"));
        read_stdout(Cursor::new(text), &tx, &log);
        proptest::prop_assert_eq!(rx.recv().expect("terminal event"), Ok(9876), "ignore noise before readiness");
    }
}

#[cfg(unix)]
#[test]
fn noisy_timeout_bounds_diagnostics_without_exposing_payloads() {
    let mut command = Command::new("sh");
    // Drain both pipes before blocking on stdin. EOF lets the guard reap us.
    command.args([
        "-c",
        r#"i=0
while [ "$i" -lt 1500 ]; do
    echo "sensitive-value"
    echo "sensitive-value" >&2
    i=$((i + 1))
done
cat >/dev/null"#,
    ]);
    let result = Simulator::start_with_command(
        &SimulatorConfig::default(),
        command,
        Duration::from_secs(1),
        mpsc::channel(),
    );
    let Err(SimulatorError::ReadinessTimeout(message)) = result else {
        panic!("noisy child should fail readiness");
    };
    assert!(
        message.contains("readiness timed out"),
        "timeout reason missing"
    );
    assert!(
        message.contains("discarded non-JSON line"),
        "noise category missing"
    );
    assert!(
        message.len() <= MAX_DIAGNOSTIC_BYTES + 100,
        "diagnostic budget exceeded"
    );
    assert!(
        !message.contains("sensitive-value"),
        "raw diagnostic payload leaked"
    );
}

mod frame_loss;
mod property;
mod startup_errors;

mod shutdown_signals;

fn poison_history(history: Arc<Mutex<ObservationSnapshot>>) {
    let failed = thread::spawn(move || {
        let _guard = history.lock().expect("history must start unpoisoned");
        std::panic::resume_unwind(Box::new("poison the history mutex"));
    })
    .join();
    assert!(failed.is_err(), "writer must unwind while holding the lock");
}
