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

#[cfg(unix)]
fn stubborn_listener() -> Result<(TempDir, cap_std::fs::Dir, Simulator), Box<dyn std::error::Error>>
{
    let directory = tempfile::tempdir()?;
    let markers =
        cap_std::fs::Dir::open_ambient_dir(directory.path(), cap_std::ambient_authority())?;
    let mut command = Command::new("bun");
    // Both handlers acknowledge the signal while retaining the listening socket.
    command.current_dir(directory.path()).args([
        "-e",
        r"
      const mark = name => require('node:fs').writeFileSync(name, 'seen');
      require('node:fs').writeFileSync('pid', String(process.pid));
      process.on('SIGTERM', () => mark('term'));
      process.stdin.on('end', () => mark('eof'));
      process.stdin.resume();
      const server = Bun.serve({hostname:'127.0.0.1',port:0,fetch:()=>new Response('alive')});
      console.log(JSON.stringify({version:1,event:'listening',host:'127.0.0.1',port:server.port}));
    ",
    ]);
    let runner = Simulator::start_with_command(
        &SimulatorConfig::default(),
        command,
        STARTUP_TIMEOUT,
        mpsc::channel(),
    )?;
    Ok((directory, markers, runner))
}

#[cfg(unix)]
#[rstest::rstest]
#[ignore = "requires Bun, exercised by make test-live"]
fn forced_kill_reaps_listener() {
    use std::net::{SocketAddr, TcpStream};

    use nix::{
        errno::Errno,
        sys::wait::{WaitPidFlag, waitpid},
        unistd::Pid,
    };

    let (_directory, markers, mut runner) = stubborn_listener().expect("start a bound listener");
    let pid = Pid::from_raw(
        markers
            .read_to_string("pid")
            .expect("listener PID")
            .parse()
            .expect("valid process ID"),
    );
    let address: SocketAddr = runner
        .base_uri()
        .trim_start_matches("http://")
        .parse()
        .expect("loopback address");
    let connection_timeout = Duration::from_millis(500);
    drop(
        TcpStream::connect_timeout(&address, connection_timeout)
            .expect("listener reachable before shutdown"),
    );
    let begun = Instant::now();
    assert!(
        matches!(
            runner.stop(),
            Err(SimulatorError::Shutdown("runner exited unsuccessfully"))
        ),
        "forced termination must report unclean exit"
    );
    for signal in ["eof", "term"] {
        assert_eq!(
            markers.read_to_string(signal).expect("signal marker"),
            "seen",
            "runner must acknowledge {signal}"
        );
    }
    assert_eq!(
        waitpid(pid, Some(WaitPidFlag::WNOHANG)),
        Err(Errno::ECHILD),
        "runner must already be reaped"
    );
    assert!(
        TcpStream::connect_timeout(&address, connection_timeout).is_err(),
        "reaped listener must reject a fresh connection"
    );
    assert!(
        begun.elapsed() < Duration::from_secs(7),
        "forced termination and reconnect exceeded the deadline"
    );
}

#[cfg(unix)]
#[rstest::rstest]
fn shutdown_signals_the_grandchild_too() {
    use nix::{errno::Errno, sys::signal::kill, unistd::Pid};

    let directory = tempfile::tempdir().expect("private grandchild marker directory");
    let markers =
        cap_std::fs::Dir::open_ambient_dir(directory.path(), cap_std::ambient_authority())
            .expect("open grandchild marker directory");
    let mut command = Command::new("sh");
    // The shell must reap its own child. If only the leader receives TERM,
    // clean up the survivor and report failure instead of orphaning it.
    command.current_dir(directory.path()).args([
        "-c",
        r#"
        on_term() {
            for tick in 1 2 3 4 5; do
                if ! kill -0 "$child" 2>/dev/null; then
                    wait "$child" 2>/dev/null
                    exit 0
                fi
                sleep 0.05
            done
            kill -KILL "$child" 2>/dev/null
            wait "$child" 2>/dev/null
            exit 7
        }
        trap on_term TERM
        sleep 30 &
        child=$!
        printf '%s' "$child" > grandchild.pid
        printf '%s\n' '{"version":1,"event":"listening","host":"127.0.0.1","port":4321}'
        wait "$child"
    "#,
    ]);
    let mut runner = Simulator::start_with_command(
        &SimulatorConfig::default(),
        command,
        Duration::from_secs(2),
        mpsc::channel(),
    )
    .expect("start group leader and grandchild");
    let pid = Pid::from_raw(
        markers
            .read_to_string("grandchild.pid")
            .expect("grandchild marker")
            .parse()
            .expect("numeric grandchild pid"),
    );
    assert_eq!(
        kill(pid, None),
        Ok(()),
        "grandchild must be alive before shutdown"
    );
    let stopped = runner.stop();
    assert_eq!(
        kill(pid, None),
        Err(Errno::ESRCH),
        "leader must reap the grandchild before shutdown returns"
    );
    stopped.expect("group TERM must reach the grandchild without rescue");
}

#[cfg(unix)]
#[rstest::rstest]
#[tokio::test]
async fn poisoned_history_is_never_reported_as_empty() {
    let mut command = Command::new("sh");
    command.args(["-c",r#"echo '{"version":1,"event":"listening","host":"127.0.0.1","port":1234}'; cat >/dev/null"#]);
    let runner = Simulator::start_with_runner(SimulatorConfig::default(), command)
        .await
        .expect("start a quiet runner");
    let history = Arc::clone(&runner.observations);
    let failed = thread::spawn(move || {
        let _guard = history.lock().expect("history must start unpoisoned");
        std::panic::resume_unwind(Box::new("poison the history mutex"));
    })
    .join();
    assert!(failed.is_err(), "writer must unwind while holding the lock");
    for attempt in 1..=2 {
        assert!(
            matches!(
                runner.observations(),
                Err(SimulatorError::ObservationPoisoned)
            ),
            "read {attempt} must expose the poisoned lock"
        );
    }
    assert!(
        matches!(
            runner.shutdown().await,
            Err(SimulatorError::ObservationPoisoned)
        ),
        "shutdown must propagate history failure"
    );
}

#[cfg(unix)]
#[rstest::rstest]
#[case::successful_leader("0", true)]
#[case::failed_leader("7", false)]
fn early_exit_drains_inherited_pipes(#[case] code: &str, #[case] successful: bool) {
    let mut command = Command::new("sh");
    command.args([
        "-c",
        r#"trap '' TERM
           sleep 9 &
           printf '%s\n' '{"version":1,"event":"listening","host":"127.0.0.1","port":4321}'
           exit "$1""#,
        "runner",
        code,
    ]);
    let mut runner = Simulator::start_with_command(
        &SimulatorConfig::default(),
        command,
        Duration::from_secs(2),
        mpsc::channel(),
    )
    .expect("announce readiness before exiting");
    let started = Instant::now();
    let stopped = runner.stop();
    assert!(
        started.elapsed() < Duration::from_secs(7),
        "shutdown must finish before the helper exits naturally"
    );
    if successful {
        stopped.expect("helper must release the pipes without changing the leader status");
    } else {
        assert!(
            matches!(
                stopped,
                Err(SimulatorError::Shutdown("runner exited unsuccessfully"))
            ),
            "preserve the failed exit status after draining inherited pipes"
        );
    }
}
