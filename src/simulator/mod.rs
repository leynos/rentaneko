//! Own a seeded runner, its private configuration and bounded request evidence.

use std::{
    io::{self, BufRead, BufReader, Write},
    process::{Child, ChildStdin, Command, Stdio},
    sync::{Arc, Mutex, mpsc},
    thread,
    time::{Duration, Instant},
};

use serde_json::{Value, json};
use tempfile::TempDir;

const STARTUP_TIMEOUT: Duration = Duration::from_secs(10);
const GRACEFUL_TIMEOUT: Duration = Duration::from_secs(3);
const MAX_REQUESTS: usize = 1024;
const MAX_LINE_BYTES: usize = 16 * 1024;
const MAX_DIAGNOSTIC_BYTES: usize = 16 * 1024;

/// Configuration for one isolated simulator.
#[derive(Clone)]
pub struct SimulatorConfig {
    /// Core's initial repository state.
    pub initial_state: Value,
    /// Optional seeded comments, actors, faults and clock.
    pub comments: Value,
}

impl Default for SimulatorConfig {
    fn default() -> Self {
        Self {
            initial_state: json!({"users":[],"installations":[{"id":2000,"account":"rentaneko","app_id":1}],"organizations":[{"login":"rentaneko"}],"repositories":[],"branches":[],"blobs":[]}),
            comments: json!({}),
        }
    }
}

/// A request event without credentials, body or full URL.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RequestObservation {
    /// Per-runner sequence number.
    pub sequence: u64,
    /// HTTP method.
    pub method: String,
    /// Route path.
    pub route: String,
    /// HTTP response status.
    pub status: u16,
}

/// Snapshot of bounded request evidence.
#[derive(Clone, Debug, Default)]
pub struct ObservationSnapshot {
    /// Events retained in order.
    pub requests: Vec<RequestObservation>,
    /// Whether events were lost due to the retention bound.
    pub lost: bool,
    /// Bounded categories of discarded lines, without their payloads.
    pub diagnostics: String,
}

mod error;
pub use error::SimulatorError;

/// One running localhost server with exclusive ownership of its child.
pub struct Simulator {
    child: Option<Child>,
    stdin: Option<ChildStdin>,
    _directory: TempDir,
    base_uri: String,
    installation_id: u64,
    observations: Arc<Mutex<ObservationSnapshot>>,
    stdout_reader: Option<thread::JoinHandle<()>>,
    stderr_reader: Option<thread::JoinHandle<()>>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum ReadinessFailure {
    PrematureExit,
    MalformedReadiness,
    RunnerRefusal,
    Cancelled,
}
type Ready = Result<u16, ReadinessFailure>;

// Dropping a Tokio blocking-task handle cannot interrupt a running task.
// Wake the readiness wait explicitly when its caller abandons startup.
struct CancelStartup(mpsc::Sender<Ready>);

impl Drop for CancelStartup {
    fn drop(&mut self) { drop(self.0.send(Err(ReadinessFailure::Cancelled))); }
}

impl Simulator {
    /// Start one server using an operating-system-selected loopback port.
    ///
    /// # Parameters
    /// * `config` supplies the initial state and optional comment controls.
    ///
    /// # Returns
    /// A handle to the loopback simulator after a valid readiness event.
    ///
    /// # Errors
    /// Returns a semantic configuration, launch or readiness error.
    pub async fn start(config: SimulatorConfig) -> Result<Self, SimulatorError> {
        let mut command = Command::new("bun");
        command
            .args(["--conditions", "development", "runner/start.ts"])
            .current_dir(env!("CARGO_MANIFEST_DIR"));
        Self::launch(config, command).await
    }

    async fn launch(config: SimulatorConfig, command: Command) -> Result<Self, SimulatorError> {
        let channel = mpsc::channel();
        let _cancel = CancelStartup(channel.0.clone());
        tokio::task::spawn_blocking(move || {
            Self::start_with_command(&config, command, STARTUP_TIMEOUT, channel)
        })
        .await
        .map_err(|_| SimulatorError::Task)?
    }

    /// Return the URL for a GitHub client.
    ///
    /// # Returns
    /// The loopback base URI announced by the running process.
    #[must_use]
    pub fn base_uri(&self) -> &str { &self.base_uri }

    /// Return the default seeded installation identifier.
    ///
    /// # Returns
    /// The first seeded installation ID, or zero if none exists.
    #[must_use]
    pub const fn installation_id(&self) -> u64 { self.installation_id }

    /// Copy the currently received redacted events.
    ///
    /// # Returns
    /// A snapshot of events received so far. Callers can drain remaining
    /// events through [`Self::shutdown`].
    #[must_use]
    pub fn observations(&self) -> ObservationSnapshot {
        self.observations
            .lock()
            .map_or_else(|_| ObservationSnapshot::default(), |events| events.clone())
    }

    /// Stop and reap the owned child.
    ///
    /// # Returns
    /// The final snapshot after the child and both readers are cleaned up.
    ///
    /// # Errors
    /// Returns an error if waiting for the child fails.
    pub async fn shutdown(self) -> Result<ObservationSnapshot, SimulatorError> {
        tokio::task::spawn_blocking(move || {
            let mut runner = self;
            runner.stop()?;
            Ok(runner.observations())
        })
        .await
        .map_err(|_| SimulatorError::Task)?
    }

    fn start_with_command(
        config: &SimulatorConfig,
        mut command: Command,
        startup_timeout: Duration,
        channel: (mpsc::Sender<Ready>, mpsc::Receiver<Ready>),
    ) -> Result<Self, SimulatorError> {
        let directory = tempfile::tempdir().map_err(SimulatorError::Configuration)?;
        let path = directory.path().join("config.json");
        let installation_id = config
            .initial_state
            .get("installations")
            .and_then(Value::as_array)
            .and_then(|items| items.first())
            .and_then(|item| item.get("id"))
            .and_then(Value::as_u64)
            .unwrap_or(0);
        let serialized = json!({"version":1,"bind":{"host":"127.0.0.1","port":0},"initialState":&config.initial_state,"comments":&config.comments});
        let writable_dir =
            cap_std::fs::Dir::open_ambient_dir(directory.path(), cap_std::ambient_authority())
                .map_err(SimulatorError::Configuration)?;
        let mut file = writable_dir
            .create("config.json")
            .map_err(SimulatorError::Configuration)?;
        file.write_all(serialized.to_string().as_bytes())
            .map_err(SimulatorError::Configuration)?;
        command
            .arg(&path)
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
        // Cleanup is armed before any further fallible setup.
        let mut runner = Self {
            child: Some(child),
            stdin: None,
            _directory: directory,
            base_uri: String::new(),
            installation_id,
            observations: Arc::new(Mutex::new(ObservationSnapshot::default())),
            stdout_reader: None,
            stderr_reader: None,
        };
        let (tx, rx) = channel;
        runner.drain_pipes(tx)?;
        let port = match rx.recv_timeout(startup_timeout) {
            Ok(Ok(port)) => port,
            Ok(Err(reason)) => return Err(runner.readiness_error(&reason)),
            Err(_) => {
                return Err(SimulatorError::ReadinessTimeout(
                    runner.startup_diagnostics("readiness timed out"),
                ));
            }
        };
        runner.base_uri = format!("http://127.0.0.1:{port}");
        Ok(runner)
    }

    fn readiness_error(&self, reason: &ReadinessFailure) -> SimulatorError {
        match reason {
            ReadinessFailure::PrematureExit => SimulatorError::PrematureExit(
                self.startup_diagnostics("runner exited before readiness"),
            ),
            ReadinessFailure::MalformedReadiness => SimulatorError::MalformedReadiness(
                self.startup_diagnostics("invalid readiness event"),
            ),
            ReadinessFailure::RunnerRefusal => {
                SimulatorError::RunnerRefusal(self.startup_diagnostics("runner reported error"))
            }
            ReadinessFailure::Cancelled => SimulatorError::Cancelled,
        }
    }

    fn drain_pipes(&mut self, tx: mpsc::Sender<Ready>) -> Result<(), SimulatorError> {
        let owned_child = self
            .child
            .as_mut()
            .ok_or_else(|| runner_pipe_error("child missing"))?;
        self.stdin = owned_child.stdin.take();
        let stdout = owned_child
            .stdout
            .take()
            .ok_or_else(|| runner_pipe_error("stdout pipe missing"))?;
        let stderr = owned_child
            .stderr
            .take()
            .ok_or_else(|| runner_pipe_error("stderr pipe missing"))?;
        let events = Arc::clone(&self.observations);
        self.stdout_reader = Some(
            thread::Builder::new()
                .spawn(move || read_stdout(stdout, &tx, &events))
                .map_err(|source| SimulatorError::ProcessLaunch {
                    program: "runner reader".into(),
                    source,
                })?,
        );
        self.stderr_reader = Some(
            thread::Builder::new()
                .spawn(move || {
                    let mut stream = stderr;
                    drop(io::copy(&mut stream, &mut io::sink()));
                })
                .map_err(|source| SimulatorError::ProcessLaunch {
                    program: "runner reader".into(),
                    source,
                })?,
        );
        Ok(())
    }

    fn startup_diagnostics(&self, reason: &str) -> String {
        format!(
            "{reason}; discarded output: {}",
            self.observations().diagnostics
        )
    }

    fn stop(&mut self) -> Result<(), SimulatorError> {
        self.stdin.take();
        let Some(mut child) = self.child.take() else {
            return Ok(());
        };
        let deadline = Instant::now() + GRACEFUL_TIMEOUT;
        let exited_cleanly = loop {
            if let Some(status) = child.try_wait()? {
                break status.success();
            }
            if Instant::now() >= deadline {
                force_reap(child)?;
                break true;
            }
            thread::sleep(Duration::from_millis(10));
        };
        let stdout_finished = join_reader(self.stdout_reader.take());
        let stderr_finished = join_reader(self.stderr_reader.take());
        if !stdout_finished || !stderr_finished {
            return Err(SimulatorError::Shutdown("reader drain incomplete"));
        }
        if !exited_cleanly {
            return Err(SimulatorError::Shutdown("runner exited unsuccessfully"));
        }
        Ok(())
    }
}

fn runner_pipe_error(message: &'static str) -> SimulatorError {
    SimulatorError::ProcessLaunch {
        program: "runner pipe".into(),
        source: io::Error::other(message),
    }
}

fn force_reap(mut child: Child) -> Result<(), SimulatorError> {
    kill_group(&child);
    child.kill()?;
    let deadline = Instant::now() + Duration::from_secs(1);
    while child.try_wait()?.is_none() && Instant::now() < deadline {
        thread::sleep(Duration::from_millis(5));
    }
    if child.try_wait()?.is_none() {
        thread::spawn(move || {
            drop(child.wait());
        });
        return Err(SimulatorError::Shutdown(
            "forced child did not reap within deadline",
        ));
    }
    Ok(())
}

#[cfg(unix)]
fn kill_group(child: &Child) {
    use nix::{
        sys::signal::{Signal, kill},
        unistd::Pid,
    };
    if let Ok(pid) = i32::try_from(child.id()) {
        match kill(Pid::from_raw(-pid), Signal::SIGKILL) {
            Ok(()) | Err(_) => {}
        }
    }
}

#[cfg(not(unix))]
fn kill_group(_child: &Child) {}

fn join_reader(reader: Option<thread::JoinHandle<()>>) -> bool {
    if let Some(handle) = reader {
        let deadline = Instant::now() + Duration::from_secs(1);
        while !handle.is_finished() && Instant::now() < deadline {
            thread::sleep(Duration::from_millis(5));
        }
        return handle.is_finished() && handle.join().is_ok();
    }
    true
}

impl Drop for Simulator {
    fn drop(&mut self) { drop(self.stop()); }
}

mod protocol;
use protocol::read_stdout;
#[cfg(test)]
use protocol::valid_port;

#[cfg(test)]
mod tests;
