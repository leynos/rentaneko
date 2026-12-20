//! Classify bounded runner output and retain redacted request evidence.

use super::{
    Arc,
    BufRead,
    BufReader,
    MAX_DIAGNOSTIC_BYTES,
    MAX_LINE_BYTES,
    MAX_REQUESTS,
    Mutex,
    ObservationSnapshot,
    ReadinessFailure,
    RequestObservation,
    Value,
    io,
    mpsc,
};

pub(super) fn read_stdout(
    stdout: impl io::Read,
    ready: &mpsc::Sender<Result<u16, ReadinessFailure>>,
    events: &Arc<Mutex<ObservationSnapshot>>,
) {
    let mut awaiting_readiness = true;
    let mut reader = BufReader::new(stdout);
    loop {
        let line = match read_line_bounded(&mut reader) {
            Ok(Some(LineFrame::Complete(line))) => line,
            Ok(Some(LineFrame::Discarded)) => {
                // The missing frame might have been a request with no successor.
                mark_lost(events);
                record_diagnostic(events, "discarded oversized or incomplete frame");
                continue;
            }
            Ok(None) => break,
            Err(_) => {
                mark_lost(events);
                break;
            }
        };
        classify_line(&line, &mut awaiting_readiness, ready, events);
    }
    if awaiting_readiness {
        drop(ready.send(Err(ReadinessFailure::PrematureExit)));
    }
}

fn classify_line(
    line: &str,
    awaiting_readiness: &mut bool,
    ready: &mpsc::Sender<Result<u16, ReadinessFailure>>,
    events: &Arc<Mutex<ObservationSnapshot>>,
) {
    let Ok(value) = serde_json::from_str::<Value>(line) else {
        record_diagnostic(events, "discarded non-JSON line");
        return;
    };
    let Some(event) = value.get("event").and_then(Value::as_str) else {
        record_diagnostic(events, "discarded non-event line");
        return;
    };
    match event {
        "listening" if *awaiting_readiness => {
            *awaiting_readiness = false;
            let port = valid_port(&value).ok_or(ReadinessFailure::MalformedReadiness);
            drop(ready.send(port));
        }
        "error" if *awaiting_readiness => {
            *awaiting_readiness = false;
            drop(ready.send(Err(runner_failure(&value))));
        }
        "request" => record_request(&value, events),
        _ => record_diagnostic(events, "discarded unknown event"),
    }
}

fn runner_failure(value: &Value) -> ReadinessFailure {
    if value.get("version").and_then(Value::as_u64) == Some(1)
        && value.get("message").and_then(Value::as_str).is_some()
    {
        ReadinessFailure::RunnerRefusal
    } else {
        ReadinessFailure::MalformedReadiness
    }
}

enum LineFrame {
    Complete(String),
    Discarded,
}

fn read_line_bounded(reader: &mut impl BufRead) -> io::Result<Option<LineFrame>> {
    let mut bytes = Vec::new();
    // Read one extra byte to distinguish a complete frame at the limit
    // from an oversized frame. Discard the remainder without buffering it.
    let limit = u64::try_from(MAX_LINE_BYTES + 1).map_err(io::Error::other)?;
    let count = io::Read::take(&mut *reader, limit).read_until(b'\n', &mut bytes)?;
    if count == 0 {
        return Ok(None);
    }
    if bytes.last() != Some(&b'\n') {
        reader.skip_until(b'\n')?;
        return Ok(Some(LineFrame::Discarded));
    }
    if count > MAX_LINE_BYTES {
        return Ok(Some(LineFrame::Discarded));
    }
    Ok(Some(
        String::from_utf8(bytes).map_or(LineFrame::Discarded, LineFrame::Complete),
    ))
}

fn record_diagnostic(events: &Arc<Mutex<ObservationSnapshot>>, category: &str) {
    if let Ok(mut log) = events.lock() {
        let entry = format!("{category}\n");
        if log.diagnostics.len() + entry.len() > MAX_DIAGNOSTIC_BYTES {
            let excess = log.diagnostics.len() + entry.len() - MAX_DIAGNOSTIC_BYTES;
            let start = log
                .diagnostics
                .char_indices()
                .map(|(index, _)| index)
                .find(|index| *index >= excess)
                .unwrap_or(log.diagnostics.len());
            log.diagnostics.drain(..start);
        }
        log.diagnostics.push_str(&entry);
    }
}

fn mark_lost(events: &Arc<Mutex<ObservationSnapshot>>) {
    if let Ok(mut log) = events.lock() {
        log.lost = true;
    }
}

fn record_request(value: &Value, events: &Arc<Mutex<ObservationSnapshot>>) {
    let Some(request) = parse_request(value) else {
        mark_lost(events);
        record_diagnostic(events, "discarded invalid request event");
        return;
    };
    if let Ok(mut log) = events.lock() {
        let expected = log
            .requests
            .last()
            .map_or(1, |prior| prior.sequence.saturating_add(1));
        if request.sequence != expected {
            log.lost = true;
        }
        if log.requests.len() == MAX_REQUESTS {
            log.requests.remove(0);
            log.lost = true;
        }
        log.requests.push(request);
    }
}

pub(super) fn valid_port(value: &Value) -> Option<u16> {
    if value.get("version")?.as_u64()? != 1 || value.get("host")?.as_str()? != "127.0.0.1" {
        return None;
    }
    u16::try_from(value.get("port")?.as_u64()?)
        .ok()
        .filter(|port| *port > 0)
}

fn parse_request(value: &Value) -> Option<RequestObservation> {
    if value.get("version")?.as_u64()? != 1 {
        return None;
    }
    Some(RequestObservation {
        sequence: value.get("sequence")?.as_u64()?,
        method: value.get("method")?.as_str()?.to_owned(),
        route: value.get("route")?.as_str()?.to_owned(),
        status: u16::try_from(value.get("status")?.as_u64()?).ok()?,
    })
}
