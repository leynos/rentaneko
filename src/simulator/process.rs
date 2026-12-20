//! Bounded shutdown of the exclusively owned child process group.

use std::process::ExitStatus;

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
///
/// # Returns
/// True only for a successful exit before forced termination.
///
/// # Errors
/// Returns an error if waiting or force reaping fails.
pub(super) fn stop_child(mut child: Child) -> Result<bool, SimulatorError> {
    if let Some(status) = wait_until(&mut child, Instant::now() + GRACEFUL_TIMEOUT)? {
        return Ok(status.success());
    }
    // Give a process that ignored stdin one bounded chance to handle SIGTERM.
    send_group_signal(&child, TerminationSignal::Graceful);
    if let Some(status) = wait_until(&mut child, Instant::now() + TERMINATION_TIMEOUT)? {
        return Ok(status.success());
    }
    force_reap(child)?;
    Ok(false)
}

fn force_reap(mut child: Child) -> Result<(), SimulatorError> {
    send_group_signal(&child, TerminationSignal::Force);
    child.kill()?;
    if wait_until(&mut child, Instant::now() + Duration::from_secs(1))?.is_none() {
        thread::spawn(move || {
            drop(child.wait());
        });
        return Err(SimulatorError::Shutdown(
            "forced child did not reap within deadline",
        ));
    }
    Ok(())
}

fn wait_until(child: &mut Child, deadline: Instant) -> Result<Option<ExitStatus>, SimulatorError> {
    loop {
        if let Some(status) = child.try_wait()? {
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
