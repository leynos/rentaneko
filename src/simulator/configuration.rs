//! Serialize the versioned runner configuration into an owned directory.
use std::io::{self, Write};

use serde_json::{Value, json};
use tempfile::TempDir;

use super::{SimulatorConfig, SimulatorError};

/// An installation-free fixture is valid for clients using only user tokens.
fn installation_id(state: &Value) -> Result<u64, SimulatorError> {
    let invalid = || {
        SimulatorError::Configuration(io::Error::new(
            io::ErrorKind::InvalidInput,
            "expected an installation array with unsigned identifiers",
        ))
    };
    let Some(installations) = state.get("installations") else {
        return Ok(0);
    };
    let Some(first) = installations.as_array().ok_or_else(invalid)?.first() else {
        return Ok(0);
    };
    first.get("id").and_then(Value::as_u64).ok_or_else(invalid)
}

fn write_config(config: &SimulatorConfig, mut writer: impl Write) -> Result<(), SimulatorError> {
    let envelope = json!({
        "version": 1, "bind": {"host": "127.0.0.1", "port": 0},
        "initialState": &config.initial_state, "comments": &config.comments
    });
    writer
        .write_all(envelope.to_string().as_bytes())
        .and_then(|()| writer.flush())
        .map_err(SimulatorError::Configuration)
}

pub(super) fn prepare(config: &SimulatorConfig) -> Result<(TempDir, u64), SimulatorError> {
    let id = installation_id(&config.initial_state)?;
    let directory = tempfile::tempdir().map_err(SimulatorError::Configuration)?;
    let storage =
        cap_std::fs::Dir::open_ambient_dir(directory.path(), cap_std::ambient_authority())
            .map_err(SimulatorError::Configuration)?;
    let file = storage
        .create("config.json")
        .map_err(SimulatorError::Configuration)?;
    write_config(config, file)?;
    Ok((directory, id))
}

#[cfg(test)]
mod tests {
    //! Exercise installation parsing and injected configuration writers.
    use super::*;

    #[rstest::rstest]
    #[case(json!({"installations":[{}]}))]
    #[case(json!({"installations":[{"id":-1}]}))]
    #[case(json!({"installations":[{"id":"untrusted"}]}))]
    #[case(json!({"installations":null}))]
    fn malformed_installation_is_a_configuration_error(#[case] state: Value) {
        assert!(
            matches!(
                installation_id(&state),
                Err(SimulatorError::Configuration(_))
            ),
            "invalid supplied installation must fail before launch"
        );
    }

    #[rstest::rstest]
    #[case::omitted(json!({}))]
    #[case::empty(json!({"installations":[]}))]
    fn absent_installations_allow_user_only_fixtures(#[case] state: Value) {
        assert_eq!(
            installation_id(&state).expect("user-only fixture"),
            0,
            "user-only fixtures have no installation ID"
        );
    }

    #[rstest::rstest]
    fn writer_reports_short_storage_and_preserves_the_envelope() {
        let config = SimulatorConfig::default();
        let mut bytes = Vec::new();
        write_config(&config, &mut bytes).expect("write to memory");
        let envelope: Value = serde_json::from_slice(&bytes).expect("valid JSON");
        assert_eq!(
            envelope,
            json!({
                "version": 1, "bind": {"host": "127.0.0.1", "port": 0},
                "initialState": config.initial_state, "comments": config.comments
            }),
            "the runner must receive the loopback envelope and both fixtures"
        );
        assert!(
            matches!(
                write_config(&config, &mut [0_u8; 1][..]),
                Err(SimulatorError::Configuration(_))
            ),
            "short configuration writes must be reported"
        );
    }
}
