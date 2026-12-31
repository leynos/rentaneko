//! Live process and client contracts. Run with `cargo test --test simulator -- --ignored`.

use std::{io::Write, net::TcpStream, process::Stdio, time::Duration};

use octocrab::Octocrab;
use rentaneko::{Simulator, SimulatorConfig};
use rstest::fixture;
use rstest_bdd_macros::{given, scenario, then, when};
use serde_json::{Value, json};
use tokio::{
    io::{AsyncBufReadExt, BufReader},
    process::{Child, Command},
    time::timeout,
};

type Error = Box<dyn std::error::Error + Send + Sync>;
const LIMIT: Duration = Duration::from_secs(15);
const ROUTE: &str = "/repos/acme/widgets/issues/123/comments";

struct State {
    first: Option<Simulator>,
    second: Option<Simulator>,
    address: Option<String>,
    config: Option<Value>,
    output: Option<std::process::Output>,
}

#[fixture]
fn state() -> State {
    State {
        first: None,
        second: None,
        address: None,
        config: None,
        output: None,
    }
}

#[given("two running simulators")]
async fn start_pair(state: &mut State) -> Result<(), Error> {
    let (first, second) = tokio::try_join!(
        Simulator::start(SimulatorConfig::default()),
        Simulator::start(SimulatorConfig::default())
    )?;
    assert_ne!(
        first.base_uri(),
        second.base_uri(),
        "servers shared a listener"
    );
    state.address = Some(first.base_uri().trim_start_matches("http://").to_owned());
    state.first = Some(first);
    state.second = Some(second);
    Ok(())
}

#[when("one handle is dropped")]
fn drop_first(state: &mut State) { drop(state.first.take()); }

#[then("only the other simulator still serves requests")]
async fn verify_isolation(state: &mut State) -> Result<(), Error> {
    let closed = state.address.as_ref().ok_or("missing address")?;
    assert!(
        TcpStream::connect(closed).is_err(),
        "first listener survived drop"
    );
    let live = state.second.take().ok_or("missing second server")?;
    let client = Octocrab::builder().base_uri(live.base_uri())?.build()?;
    let health: Value = timeout(LIMIT, client.get("/health", None::<&()>)).await??;
    assert_eq!(
        health.get("status"),
        Some(&json!("ok")),
        "second listener unavailable"
    );
    live.shutdown().await?;
    Ok(())
}

#[scenario(path = "tests/features/simulator.feature", name = "Separate listeners")]
#[ignore = "requires Bun and Simulacat Core"]
#[tokio::test]
async fn independent_servers(state: State) {
    assert!(state.second.is_none(), "unfinished shutdown");
}

fn runner_config(host: &str) -> Value {
    json!({"version":1,"bind":{"host":host,"port":0},"initialState":SimulatorConfig::default().initial_state})
}

// Probe the private wire boundary directly for inputs the public API excludes.
fn launch(config: &Value) -> Result<(tempfile::NamedTempFile, Child), Error> {
    let mut file = tempfile::NamedTempFile::new()?;
    file.write_all(serde_json::to_string(config)?.as_bytes())?;
    let child = Command::new("bun")
        .args(["--conditions", "development", "runner/start.ts"])
        .arg(file.path())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .spawn()?;
    Ok((file, child))
}

#[given("a config requesting a non-loopback host")]
fn unsafe_config(state: &mut State) { state.config = Some(runner_config("0.0.0.0")); }

#[when("the runner starts")]
async fn start_invalid(state: &mut State) -> Result<(), Error> {
    let (_file, mut child) = launch(state.config.as_ref().ok_or("missing config")?)?;
    // Hold stdin open to distinguish validation failure from graceful EOF.
    let _stdin = child.stdin.take().ok_or("missing stdin")?;
    state.output = Some(timeout(LIMIT, child.wait_with_output()).await??);
    Ok(())
}

#[then("it reports a versioned error and exits unsuccessfully")]
fn verify_refusal(state: &State) -> Result<(), Error> {
    let output = state.output.as_ref().ok_or("runner never exited")?;
    assert!(!output.status.success(), "unsafe bind accepted");
    let event: Value = serde_json::from_slice(&output.stdout)?;
    assert_eq!(event.get("version"), Some(&json!(1)), "invalid protocol");
    assert_eq!(event.get("event"), Some(&json!("error")), "missing error");
    Ok(())
}

#[scenario(
    path = "tests/features/simulator.feature",
    name = "Reject unsafe binding"
)]
#[ignore = "requires Bun and Simulacat Core"]
#[tokio::test]
async fn reject_unsafe_config(state: State) {
    assert!(state.output.is_some(), "no runner response");
}

#[given("a simulated failure after storage")]
async fn lost_response(state: &mut State) -> Result<(), Error> {
    state.first = Some(
        Simulator::start(SimulatorConfig {
            initial_state: json!({
                "users":[{"id":7,"login":"writer","organizations":[]}],
                "organizations":[{"login":"acme"}],
                "installations":[{"id":23,"account":"acme","app_id":1}],
                "repositories":[{"owner":"acme","name":"widgets"}],
                "branches":[{"owner":"acme","repo":"widgets","name":"main"}],"blobs":[],
                "issues":[{"owner":"acme","repo":"widgets","number":123,"title":"Test"}]
            }),
            comments: json!({
                "bearerUsers":[{"token":"synthetic-only","login":"writer"}],
                "faults":[{"method":"POST","path":ROUTE,"times":1,"status":503,"phase":"after"}]
            }),
        })
        .await?,
    );
    Ok(())
}

#[when("a client posts one reply")]
async fn send_reply(state: &State) -> Result<(), Error> {
    let server = state.first.as_ref().ok_or("missing simulator")?;
    assert_eq!(server.installation_id(), 23, "wrong installation");
    let client = Octocrab::builder()
        .base_uri(server.base_uri())?
        // Observe the first ambiguous response before any automatic retry.
        .add_retry_config(octocrab::service::middleware::retry::RetryConfig::Simple(0))
        .personal_token("synthetic-only")
        .build()?;
    let result: octocrab::Result<Value> = timeout(
        LIMIT,
        client.post(ROUTE, Some(&json!({"body":"payload-sentinel"}))),
    )
    .await?;
    let Err(octocrab::Error::GitHub { source, .. }) = result else {
        return Err("expected a GitHub error".into());
    };
    assert_eq!(source.status_code.as_u16(), 503, "wrong response status");
    Ok(())
}

#[then("the log shows one write and the list shows one new reply")]
async fn verify_write(state: &mut State) -> Result<(), Error> {
    let server = state.first.take().ok_or("missing simulator")?;
    let client = Octocrab::builder().base_uri(server.base_uri())?.build()?;
    let rows: Vec<Value> = timeout(LIMIT, client.get(ROUTE, None::<&()>)).await??;
    assert_eq!(rows.len(), 1, "expected one stored comment");
    assert_eq!(
        rows.first().and_then(|row| row.get("body")),
        Some(&json!("payload-sentinel")),
        "stored body changed"
    );
    timeout(LIMIT, async {
        while server.observations()?.requests.len() < 2 {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        Ok::<_, Error>(())
    })
    .await??;
    let observed = server.observations()?;
    let mut independent = server.observations()?;
    independent.requests.clear();
    independent.lost = !observed.lost;
    independent.diagnostics.push_str("local edit");
    let retained = server.observations()?;
    assert_eq!(retained.lost, observed.lost, "loss flag changed");
    assert_eq!(
        retained.diagnostics, observed.diagnostics,
        "diagnostics changed"
    );
    assert_eq!(
        retained.requests, observed.requests,
        "reads must leave the log intact"
    );
    let reread: Vec<Value> = timeout(LIMIT, client.get(ROUTE, None::<&()>)).await??;
    assert_eq!(reread, rows, "listener state changed after observation");
    let trace = server.shutdown().await?;
    assert!(
        trace.requests.starts_with(&observed.requests),
        "read-back or shutdown changed earlier events"
    );
    assert!(!trace.lost, "incomplete evidence");
    let events: Vec<_> = trace
        .requests
        .iter()
        .map(|event| (event.sequence, event.method.as_str(), event.status))
        .collect();
    assert_eq!(
        events,
        [(1, "POST", 503), (2, "GET", 200), (3, "GET", 200)],
        "unexpected request sequence"
    );
    assert!(
        trace
            .requests
            .iter()
            .all(|event| event.route == "/repos/:owner/:repo/issues/:number/comments"),
        "route leaked request data"
    );
    Ok(())
}

#[scenario(
    path = "tests/features/simulator.feature",
    name = "Inspect an ambiguous write"
)]
#[ignore = "requires Bun and Simulacat Core"]
#[tokio::test]
async fn ambiguous_write(state: State) {
    assert!(state.first.is_none(), "unfinished shutdown");
}

async fn ready_listener(child: &mut Child) -> Result<String, Error> {
    let stdout = child.stdout.take().ok_or("missing stdout")?;
    let mut lines = BufReader::new(stdout).lines();
    let line = timeout(LIMIT, lines.next_line())
        .await??
        .ok_or("no readiness")?;
    let event: Value = serde_json::from_str(&line)?;
    let port = event
        .get("port")
        .and_then(Value::as_u64)
        .ok_or("missing port")?;
    let address = format!("127.0.0.1:{port}");
    drop(TcpStream::connect(&address)?);
    Ok(address)
}

#[ignore = "requires Bun and Simulacat Core"]
#[tokio::test]
async fn stdin_eof_closes_listener_without_a_signal() -> Result<(), Error> {
    // Match the grace period before the owner escalates to SIGTERM.
    const GRACEFUL_TIMEOUT: Duration = Duration::from_secs(3);
    let (_file, mut child) = launch(&runner_config("127.0.0.1"))?;
    let address = ready_listener(&mut child).await?;
    drop(child.stdin.take().ok_or("missing stdin")?);
    let status = timeout(GRACEFUL_TIMEOUT, child.wait()).await??;
    if status.code() != Some(0) {
        return Err(format!("ungraceful EOF shutdown {status}").into());
    }
    let Err(error) = TcpStream::connect(address) else {
        return Err("listener survived EOF".into());
    };
    if error.kind() != std::io::ErrorKind::ConnectionRefused {
        return Err(error.into());
    }
    Ok(())
}

#[cfg(unix)]
#[rstest::rstest]
#[case::interrupt(nix::sys::signal::Signal::SIGINT)]
#[case::terminate(nix::sys::signal::Signal::SIGTERM)]
#[ignore = "requires Bun and Simulacat Core"]
#[tokio::test]
async fn signal_closes_listener(#[case] signal: nix::sys::signal::Signal) -> Result<(), Error> {
    let (_file, mut child) = launch(&runner_config("127.0.0.1"))?;
    let address = ready_listener(&mut child).await?;
    let pid = i32::try_from(child.id().ok_or("missing PID")?)?;
    let _stdin = child.stdin.take().ok_or("missing stdin")?;
    nix::sys::signal::kill(nix::unistd::Pid::from_raw(pid), signal)?;
    assert!(
        timeout(LIMIT, child.wait()).await??.success(),
        "ungraceful signal shutdown"
    );
    assert!(
        TcpStream::connect(address).is_err(),
        "listener survived shutdown"
    );
    Ok(())
}

#[rstest::rstest]
#[case::oversized(json!({"padding": "must-stay-private".repeat(500_000)}))]
#[case::wrong_version(json!({"version":2}))]
#[case::array_seed(json!({"initialState":[]}))]
#[case::negative_port(json!({"bind":{"host":"127.0.0.1","port":-1}}))]
#[case::fixed_port(json!({"bind":{"host":"127.0.0.1","port":1234}}))]
#[case::malformed_comment_options(json!({"comments":[]}))]
#[case::unknown_bearer(json!({"comments":{"bearerUsers":[{"token":"must-stay-private","login":"missing"}]}}))]
#[ignore = "requires Bun and Simulacat Core"]
#[tokio::test]
async fn invalid_config_is_redacted(#[case] patch: Value) -> Result<(), Error> {
    let mut config = runner_config("127.0.0.1");
    config
        .as_object_mut()
        .ok_or("invalid base config")?
        .extend(patch.as_object().ok_or("invalid patch")?.clone());
    let (_file, mut child) = launch(&config)?;
    let _stdin = child.stdin.take().ok_or("missing stdin")?;
    let output = timeout(LIMIT, child.wait_with_output()).await??;
    assert_eq!(output.status.code(), Some(1), "incorrect refusal exit");
    let event: Value = serde_json::from_slice(&output.stdout)?;
    assert_eq!(event.get("version"), Some(&json!(1)), "invalid protocol");
    assert_eq!(
        event.get("event"),
        Some(&json!("error")),
        "expected error event"
    );
    for stream in [&output.stdout, &output.stderr] {
        assert!(
            !String::from_utf8_lossy(stream).contains("must-stay-private"),
            "configuration leaked"
        );
    }
    Ok(())
}

/// Exercise schema validation and execution through the runner's installed Yoga runtime.
#[rstest::rstest]
#[ignore = "requires Bun and Simulacat Core"]
#[tokio::test]
async fn graphql_executes_against_the_core_schema() -> Result<(), Error> {
    let server = Simulator::start(SimulatorConfig::default()).await?;
    let client = Octocrab::builder().base_uri(server.base_uri())?.build()?;
    let query = json!({"query": "query SchemaProbe { __typename }"});
    let response: Value = timeout(LIMIT, client.post("/graphql", Some(&query))).await??;
    let trace = server.shutdown().await?;
    assert!(!trace.lost, "the GraphQL request count must be reliable");
    assert_eq!(
        trace.requests,
        [rentaneko::RequestObservation {
            sequence: 1,
            method: "POST".into(),
            route: "/graphql".into(),
            status: 200,
        }],
        "the runner must identify the single GraphQL operation"
    );
    assert_eq!(
        response,
        json!({"data": {"__typename": "Query"}}),
        "Yoga must execute the schema created by Core"
    );
    Ok(())
}
