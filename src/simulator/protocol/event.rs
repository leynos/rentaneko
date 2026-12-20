//! Decode one runner line without performing I/O or changing observation state.
use super::super::{ReadinessFailure, RequestObservation, Value};

pub(super) enum Event {
    Ready(Result<u16, ReadinessFailure>),
    Request(RequestObservation),
    InvalidRequest,
    Diagnostic(&'static str),
}

pub(super) fn classify(line: &str) -> Event {
    let Ok(value) = serde_json::from_str::<Value>(line) else {
        return Event::Diagnostic("discarded non-JSON line");
    };
    match value.get("event").and_then(Value::as_str) {
        None => Event::Diagnostic("discarded non-event line"),
        Some("listening") => {
            Event::Ready(valid_port(&value).ok_or(ReadinessFailure::MalformedReadiness))
        }
        Some("error") => Event::Ready(Err(runner_failure(&value))),
        Some("request") => parse_request(&value).map_or(Event::InvalidRequest, Event::Request),
        Some(_) => Event::Diagnostic("discarded unknown event"),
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

pub(in crate::simulator) fn valid_port(value: &Value) -> Option<u16> {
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
