//! Semantic simulator lifecycle failures with I/O sources.

use std::io;

/// Startup or shutdown failure.
#[derive(Debug, thiserror::Error)]
pub enum SimulatorError {
    /// Local process or file I/O failed.
    #[error("simulator I/O failed: {0}")]
    Io(#[from] io::Error),
    /// Writing or opening the private configuration failed.
    #[error("simulator configuration failed: {0}")]
    Configuration(#[source] io::Error),
    /// Launching the runner or preparing its pipes failed.
    #[error("simulator process launch failed for {program}: {source}")]
    ProcessLaunch {
        /// Executable selected for the runner.
        program: String,
        /// Underlying operating-system failure.
        #[source]
        source: io::Error,
    },
    /// The runner did not announce a usable endpoint before the deadline.
    #[error("simulator readiness timed out: {0}")]
    ReadinessTimeout(String),
    /// The runner exited before announcing a usable endpoint.
    #[error("simulator exited before readiness: {0}")]
    PrematureExit(String),
    /// A known readiness event had an invalid shape.
    #[error("simulator readiness event malformed: {0}")]
    MalformedReadiness(String),
    /// The runner explicitly refused startup.
    #[error("simulator runner refused startup: {0}")]
    RunnerRefusal(String),
    /// The caller cancelled startup while the worker was waiting.
    #[error("simulator startup cancelled")]
    Cancelled,
    /// The background startup task panicked or was cancelled.
    #[error("simulator startup task failed")]
    Task,
    /// The request history lock was poisoned during a concurrent update.
    #[error("simulator observation history is unavailable")]
    ObservationPoisoned,
    /// Shutdown could not confirm complete process or reader cleanup.
    #[error("simulator shutdown failed: {0}")]
    Shutdown(&'static str),
}
