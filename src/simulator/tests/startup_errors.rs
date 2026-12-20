//! Regression tests for semantic startup failures.
use super::*;

fn launch_for_error(command: Command) -> SimulatorError {
    let result = Simulator::start_with_command(
        &SimulatorConfig::default(),
        command,
        Duration::from_secs(2),
        mpsc::channel(),
    );
    match result {
        Err(error) => error,
        Ok(_) => panic!("invalid runner must fail startup"),
    }
}

#[rstest::rstest]
#[case::bad_host(
    r#"{"version":1,"event":"listening","host":"0.0.0.0","port":80}"#,
    ReadinessFailure::MalformedReadiness
)]
#[case::refusal(
    r#"{"version":1,"event":"error","message":"private detail"}"#,
    ReadinessFailure::RunnerRefusal
)]
fn startup_error_category(#[case] line: &str, #[case] expected: ReadinessFailure) {
    let mut command = Command::new("printf");
    command.arg("%s\n").arg(line);
    let actual = match launch_for_error(command) {
        SimulatorError::MalformedReadiness(_) => ReadinessFailure::MalformedReadiness,
        SimulatorError::RunnerRefusal(_) => ReadinessFailure::RunnerRefusal,
        _ => panic!("unexpected startup result"),
    };
    assert_eq!(
        actual, expected,
        "startup must preserve the readiness error category"
    );
}

#[rstest::rstest]
fn premature_exit_is_distinct_from_launch_failure() {
    let premature = launch_for_error(Command::new("true"));
    assert!(
        matches!(premature, SimulatorError::PrematureExit(_)),
        "exit without readiness must report premature exit"
    );
    let launch = launch_for_error(Command::new("/nonexistent/rentaneko-runner"));
    let SimulatorError::ProcessLaunch { program, source } = launch else {
        panic!("missing runner must be a process launch error");
    };
    assert_eq!(
        program, "/nonexistent/rentaneko-runner",
        "launch error must name the missing executable"
    );
    assert_eq!(
        source.kind(),
        io::ErrorKind::NotFound,
        "missing executable must preserve the not-found I/O error"
    );
}
