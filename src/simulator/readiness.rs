//! Turn the first protocol result into a usable port or a redacted failure.
use super::{Duration, ReadinessFailure, Ready, Simulator, SimulatorError, io, mpsc};

impl Simulator {
    pub(super) fn wait_ready(
        &self,
        rx: &mpsc::Receiver<Ready>,
        timeout: Duration,
    ) -> Result<u16, SimulatorError> {
        match rx.recv_timeout(timeout) {
            Ok(Ok(port)) => Ok(port),
            Ok(Err(reason)) => Err(self.readiness_error(&reason)),
            Err(_) => {
                Err(self
                    .startup_diagnostics("readiness timed out", SimulatorError::ReadinessTimeout))
            }
        }
    }

    fn readiness_error(&self, reason: &ReadinessFailure) -> SimulatorError {
        match reason {
            ReadinessFailure::PrematureExit => self.startup_diagnostics(
                "runner exited before readiness",
                SimulatorError::PrematureExit,
            ),
            ReadinessFailure::MalformedReadiness => self.startup_diagnostics(
                "invalid readiness event",
                SimulatorError::MalformedReadiness,
            ),
            ReadinessFailure::RunnerRefusal => {
                self.startup_diagnostics("runner reported error", SimulatorError::RunnerRefusal)
            }
            ReadinessFailure::Cancelled => SimulatorError::Cancelled,
            ReadinessFailure::StdoutRead(kind) => SimulatorError::Io(io::Error::from(*kind)),
        }
    }
}
