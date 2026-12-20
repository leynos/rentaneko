//! Route decoded runner events to readiness and observation consumers.
mod event;
mod frame;
mod history;

#[cfg(test)]
pub(super) use event::valid_port;
use event::{Event, classify};
use frame::{FrameReader, LineFrame};
use history::RequestLog;

use super::{Arc, Mutex, ObservationSnapshot, ReadinessFailure, io, mpsc};

#[cfg(test)]
pub(super) fn record_diagnostic(events: &Mutex<ObservationSnapshot>, category: &str) {
    RequestLog::lock(events).diagnostic(category);
}

pub(super) fn read_stdout(
    stdout: impl io::Read,
    ready: &mpsc::Sender<Result<u16, ReadinessFailure>>,
    events: &Arc<Mutex<ObservationSnapshot>>,
) {
    let mut pending = Some(ready);
    let mut reader = FrameReader::new(stdout);
    let failure = loop {
        let line = match reader.next_frame() {
            Ok(Some(LineFrame::Complete(line))) => line,
            Ok(Some(LineFrame::Discarded)) => {
                // The missing frame might have been a request with no successor.
                RequestLog::lock(events).discard("discarded oversized or incomplete frame");
                continue;
            }
            Ok(None) => break ReadinessFailure::PrematureExit,
            Err(error) => {
                RequestLog::lock(events).discard("runner stdout read failed");
                break ReadinessFailure::StdoutRead(error.kind());
            }
        };
        dispatch(classify(&line), &mut pending, events);
    };
    if let Some(sender) = pending {
        drop(sender.send(Err(failure)));
    }
}

fn dispatch(
    event: Event,
    pending: &mut Option<&mpsc::Sender<super::Ready>>,
    events: &Mutex<ObservationSnapshot>,
) {
    match event {
        Event::Ready(result) => {
            if let Some(sender) = pending.take() {
                drop(sender.send(result));
            } else {
                RequestLog::lock(events).diagnostic("discarded unknown event");
            }
        }
        Event::Request(request) => RequestLog::lock(events).record(request),
        Event::InvalidRequest => {
            RequestLog::lock(events).discard("discarded invalid request event");
        }
        Event::Diagnostic(category) => RequestLog::lock(events).diagnostic(category),
    }
}
