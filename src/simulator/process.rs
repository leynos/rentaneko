//! Bounded shutdown of the exclusively owned child process group.

use std::process::{Command, ExitStatus, Stdio};

use tempfile::TempDir;

use super::{
    Child,
    Duration,
    GRACEFUL_TIMEOUT,
    Instant,
    SimulatorError,
    TERMINATION_TIMEOUT,
    thread,
};

/// Stop the owned child, escalating from EOF to TERM to KILL.
///
/// # Parameters
/// * `child` is the exclusively owned runner process.
/// * `drained` reports whether both protocol readers finished.
///
/// # Returns
/// True if the runner itself exited successfully, even if a helper needed force.
///
/// # Errors
/// Returns an error if waiting or force reaping fails.
pub(super) fn stop_child(
    mut child: Child,
    drained: impl Fn() -> bool,
) -> Result<bool, SimulatorError> {
    if let Some(status) = wait_until(&mut child, Instant::now() + GRACEFUL_TIMEOUT, &drained)? {
        return Ok(status.success());
    }
    // Give a process that ignored stdin one bounded chance to handle SIGTERM.
    send_group_signal(&child, TerminationSignal::Graceful);
    if let Some(status) = wait_until(&mut child, Instant::now() + TERMINATION_TIMEOUT, &drained)? {
        return Ok(status.success());
    }
    force_reap(child)
}

fn force_reap(mut child: Child) -> Result<bool, SimulatorError> {
    send_group_signal(&child, TerminationSignal::Force);
    child.kill()?;
    let deadline = Instant::now() + Duration::from_secs(1);
    if let Some(status) = wait_until(&mut child, deadline, &|| true)? {
        return Ok(status.success());
    }
    thread::spawn(move || {
        drop(child.wait());
    });
    Err(SimulatorError::Shutdown(
        "forced child did not reap within deadline",
    ))
}

fn wait_until(
    child: &mut Child,
    deadline: Instant,
    drained: &impl Fn() -> bool,
) -> Result<Option<ExitStatus>, SimulatorError> {
    loop {
        // Keep the leader unreaped while a helper can still own either pipe.
        // This reserves the group ID until escalation is no longer needed.
        if drained()
            && let Some(status) = child.try_wait()?
        {
            return Ok(Some(status));
        }
        if Instant::now() >= deadline {
            return Ok(None);
        }
        thread::sleep(Duration::from_millis(10));
    }
}

#[derive(Clone, Copy)]
enum TerminationSignal {
    Graceful,
    Force,
}

#[cfg(unix)]
fn send_group_signal(child: &Child, intent: TerminationSignal) {
    use nix::{
        sys::signal::{Signal, kill},
        unistd::Pid,
    };
    if let Ok(pid) = i32::try_from(child.id()) {
        let signal = match intent {
            TerminationSignal::Graceful => Signal::SIGTERM,
            TerminationSignal::Force => Signal::SIGKILL,
        };
        // process_group(0) made this negative PID the runner's private group.
        if kill(Pid::from_raw(-pid), signal).is_err() {
            // The child may already have exited between polling and signalling.
        }
    }
}

#[cfg(not(unix))]
fn send_group_signal(_child: &Child, _intent: TerminationSignal) {}

pub(super) fn spawn_runner(
    command: &mut Command,
    directory: &TempDir,
) -> Result<Child, SimulatorError> {
    command
        .arg(directory.path().join("config.json"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        command.process_group(0);
    }
    let program = command.get_program().to_string_lossy().into_owned();
    let child = command
        .spawn()
        .map_err(|source| SimulatorError::ProcessLaunch { program, source })?;
    Ok(child)
}
