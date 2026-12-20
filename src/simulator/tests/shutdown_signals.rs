//! Verify graceful signalling only after stdin has had a chance to close.
use super::*;

#[cfg(unix)]
#[rstest::rstest]
#[case::ignores_stdin("ignore", true)]
#[case::failed_handler("fail", true)]
#[case::drains_stdin("drain", false)]
fn signal_follows_stdin_grace(#[case] mode: &str, #[case] expects_term: bool) {
    let directory = tempfile::tempdir().expect("owned marker directory");
    let markers =
        cap_std::fs::Dir::open_ambient_dir(directory.path(), cap_std::ambient_authority())
            .expect("open the test marker directory");
    let mut command = Command::new("sh");
    command.current_dir(directory.path()).args([
        "-c",
        r#"trap 'printf caught > term-handled; if [ "$1" = fail ]; then exit 7; fi; exit 0' TERM
           printf '%s\n' '{"version":1,"event":"listening","host":"127.0.0.1","port":4321}'
           if [ "$1" = drain ]; then cat >/dev/null; else while :; do sleep 1; done; fi"#,
        "runner",
        mode,
    ]);
    let mut runner = Simulator::start_with_command(
        &SimulatorConfig::default(),
        command,
        Duration::from_secs(1),
        mpsc::channel(),
    )
    .expect("fake readiness");
    let begun = Instant::now();
    let stopped = runner.stop();
    if mode == "fail" {
        assert!(
            matches!(stopped, Err(SimulatorError::Shutdown(_))),
            "non-zero TERM handler must fail shutdown"
        );
    } else {
        stopped.expect("graceful shutdown");
    }
    if expects_term {
        assert_eq!(
            markers
                .read_to_string("term-handled")
                .expect("signal marker"),
            "caught",
            "runner must handle SIGTERM before force"
        );
        assert!(
            begun.elapsed() >= GRACEFUL_TIMEOUT,
            "TERM must follow the stdin grace period"
        );
    } else {
        assert!(
            !markers
                .try_exists("term-handled")
                .expect("check signal marker"),
            "no signal before stdin-driven exit"
        );
    }
}
