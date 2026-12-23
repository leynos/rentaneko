//! Keep the redacted diagnostic tail and the request sequence independently bounded.
use super::super::{
    MAX_DIAGNOSTIC_BYTES,
    MAX_REQUESTS,
    Mutex,
    ObservationSnapshot,
    RequestObservation,
};

/// Hold one lock per event so diagnostic and loss updates become visible together.
pub(super) struct RequestLog<'a>(std::sync::MutexGuard<'a, ObservationSnapshot>);

impl<'a> RequestLog<'a> {
    pub(super) fn lock(events: &'a Mutex<ObservationSnapshot>) -> Self {
        // Preserve poisoning for public readers while flagging incomplete evidence.
        Self(events.lock().unwrap_or_else(|poison| {
            let mut partial = poison.into_inner();
            partial.lost = true;
            partial
        }))
    }

    pub(super) fn diagnostic(&mut self, category: &str) {
        DiagnosticTail(&mut self.0.diagnostics).push(category);
    }

    pub(super) fn discard(&mut self, category: &str) {
        self.0.lost = true;
        self.diagnostic(category);
    }

    pub(super) fn record(&mut self, request: RequestObservation) {
        let expected = self
            .0
            .requests
            .last()
            .map_or(1, |prior| prior.sequence.saturating_add(1));
        if request.sequence != expected {
            self.0.lost = true;
        }
        if self.0.requests.len() == MAX_REQUESTS {
            self.0.requests.remove(0);
            self.0.lost = true;
        }
        self.0.requests.push(request);
    }
}

struct DiagnosticTail<'a>(&'a mut String);

impl DiagnosticTail<'_> {
    fn push(&mut self, category: &str) {
        let entry = format!("{category}\n");
        if entry.len() > MAX_DIAGNOSTIC_BYTES {
            self.0.clear();
            self.0.push_str("discarded oversized diagnostic\n");
            return;
        }
        if self.0.len() + entry.len() > MAX_DIAGNOSTIC_BYTES {
            let excess = self.0.len() + entry.len() - MAX_DIAGNOSTIC_BYTES;
            let start = self
                .0
                .char_indices()
                .map(|(index, _)| index)
                .find(|index| *index >= excess)
                .unwrap_or(self.0.len());
            self.0.drain(..start);
        }
        self.0.push_str(&entry);
    }
}
