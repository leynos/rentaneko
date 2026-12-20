//! Exercise a real vk binary against disposable loopback servers.
//!
//! Run with `cargo run --example reply_simulation -- /absolute/path/to/vk`
//! after installing the frozen Bun dependencies.

use std::{
    env,
    process::{Output, Stdio},
    time::Duration,
};

use camino::{Utf8Path, Utf8PathBuf};
use cap_std::fs::{Dir, Permissions, PermissionsExt};
use chrono::DateTime;
use octocrab::Octocrab;
use rentaneko::{ObservationSnapshot, Simulator, SimulatorConfig};
use serde_json::{Value, json};
use tokio::{
    io::{AsyncRead, AsyncReadExt},
    process::Command,
    time::timeout,
};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
const NOW: &str = "2026-01-02T00:00:00Z";
const TRACKING: &str = "6f1c2b9e-3d4a-4e8b-9a57-0c2d8e1f4b6a";
const TOKEN: &str = "synthetic-only";
const ISSUE: &str = "/repos/acme/widgets/issues/123/comments";
const REVIEW: &str = "/repos/acme/widgets/pulls/123/comments";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Case {
    Preview,
    Replay,
    Inline,
    Refused,
    Stored,
}

fn comment(id: u64) -> Value {
    json!({
        "owner":"acme", "repo":"widgets", "number":123, "id":id,
        "author":{"id":8,"login":"mona","type":"User"}, "body":"Review",
        "createdAt":"2026-01-01T00:00:00Z", "updatedAt":"2026-01-01T00:00:00Z"
    })
}

fn config(case: Case) -> SimulatorConfig {
    let mut nested = comment(5002);
    if let Value::Object(fields) = &mut nested {
        fields.insert("inReplyToId".into(), json!(5001));
    }
    let fault = match case {
        Case::Refused => Some(("before", ISSUE)),
        Case::Stored => Some(("after", ISSUE)),
        // Reject a direct POST to the nested comment even if Core would
        // otherwise normalize that target to the root.
        Case::Inline => Some((
            "before",
            "/repos/acme/widgets/pulls/123/comments/5002/replies",
        )),
        _ => None,
    };
    let faults: Vec<_> = fault
        .into_iter()
        .map(|(phase, path)| {
            json!({
                "phase":phase,"method":"POST","path":path,"times":1,"status":503
            })
        })
        .collect();
    // Fill exactly one page so losing the next link would duplicate the write.
    let rows: Vec<_> = (4002..4102).map(comment).collect();
    SimulatorConfig {
        initial_state: json!({
            "users":[{"id":8,"login":"mona","organizations":[]},{"id":7,"login":"writer","organizations":[]}],
            "organizations":[{"login":"acme"}],
            "installations":[{"id":2000,"account":"acme","app_id":1}],
            "repositories":[{"owner":"acme","name":"widgets"}],
            "branches":[{"owner":"acme","repo":"widgets","name":"main"}],
            "blobs":[],
            "issues":[{"owner":"acme","repo":"widgets","number":123,"title":"Test"}],
            "pullRequests":[{"owner":"acme","repo":"widgets","number":123,"title":"Test",
                "head":{"ref":"topic","sha":"a".repeat(40)},
                "base":{"ref":"main","sha":"b".repeat(40)}}]
        }),
        comments: json!({
            "canonicalOwnership":true,"issueComments":rows, "reviewComments":[comment(5001),nested],
            "bearerUsers":[{"token":TOKEN,"login":"writer"}],
            "faults":faults, "now":NOW
        }),
    }
}

async fn read_bounded(stream: impl AsyncRead + Unpin) -> std::io::Result<Vec<u8>> {
    const LIMIT: usize = 1024 * 1024;
    let mut data = Vec::new();
    stream
        .take(u64::try_from(LIMIT + 1).map_err(std::io::Error::other)?)
        .read_to_end(&mut data)
        .await?;
    if data.len() > LIMIT {
        return Err(std::io::Error::other("vk output exceeded 1 MiB"));
    }
    Ok(data)
}

async fn capture(command: &mut Command) -> Result<Output> {
    let mut child = command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    let stdout_pipe = child.stdout.take().ok_or("missing stdout")?;
    let stderr_pipe = child.stderr.take().ok_or("missing stderr")?;
    // Drain both streams concurrently so a full pipe cannot stall the client.
    let (status, stdout, stderr) = tokio::try_join!(
        child.wait(),
        read_bounded(stdout_pipe),
        read_bounded(stderr_pipe)
    )?;
    Ok(Output {
        status,
        stdout,
        stderr,
    })
}

async fn invoke(binary: &Utf8Path, origin: &str, case: Case) -> Result<Value> {
    let home = tempfile::tempdir()?;
    let dir = Dir::open_ambient_dir(home.path(), cap_std::ambient_authority())?;
    dir.create_dir("vk")?;
    dir.write("token", TOKEN)?;
    dir.write(
        "vk/config.toml",
        format!(
            concat!(
                "[reply]\n",
                "github_token_file = '~/token'\n",
                "lifecycle_login = 'octocat'\n",
                "api_origin = '{origin}'\n",
            ),
            origin = origin,
        ),
    )?;
    for file in ["token", "vk/config.toml"] {
        dir.set_permissions(file, Permissions::from_mode(0o600))?;
    }
    let target = if case == Case::Inline {
        "123#discussion_r5002"
    } else {
        "123#issuecomment-4002"
    };
    let mut command = Command::new(binary);
    command
        .env_clear()
        .current_dir(home.path())
        .kill_on_drop(true)
        .env("HOME", home.path())
        .env("XDG_CONFIG_HOME", home.path())
        .env("PATH", home.path())
        .args([
            "reply",
            target,
            "--repo",
            "acme/widgets",
            "-m",
            "Applied.",
            "--json",
            "--tracking-id",
            TRACKING,
        ]);
    if case == Case::Preview {
        command.arg("--dry-run");
    }
    let output = timeout(Duration::from_secs(15), capture(&mut command)).await??;
    let code = if case == Case::Refused { 5 } else { 0 };
    let stream = if output.status.success() {
        output.stdout
    } else {
        output.stderr
    };
    let document: Value = serde_json::from_slice(&stream)?;
    assert_eq!(
        output.status.code(),
        Some(code),
        "{case:?} diagnostic {:?}",
        document.get("code")
    );
    Ok(document)
}

async fn read_page(
    origin: &str,
    case: Case,
) -> Result<(Vec<Value>, DateTime<chrono::FixedOffset>)> {
    let client = Octocrab::builder().base_uri(origin)?.build()?;
    let (route, page) = if case == Case::Inline {
        (REVIEW, 1)
    } else {
        (ISSUE, 2)
    };
    let response = client
        ._get(format!("{route}?per_page=100&page={page}"))
        .await?;
    assert_eq!(
        response.status(),
        http::StatusCode::OK,
        "independent list failed"
    );
    let date = response
        .headers()
        .get(http::header::DATE)
        .ok_or("missing Date")?;
    let clock = DateTime::parse_from_rfc2822(date.to_str()?)?;
    assert_eq!(
        clock,
        DateTime::parse_from_rfc3339(NOW)?,
        "unexpected server clock"
    );
    let rows: Vec<Value> = serde_json::from_str(&client.body_to_string(response).await?)?;
    Ok((rows, clock))
}

async fn check_rows(origin: &str, case: Case, result: &Value) -> Result<()> {
    let (rows, clock) = read_page(origin, case).await?;
    let mut matches = rows.iter().filter(|row| {
        row.get("body")
            .and_then(Value::as_str)
            .is_some_and(|body| body.contains(TRACKING))
    });
    if matches!(case, Case::Refused | Case::Preview) {
        assert!(rows.is_empty(), "{case:?} unexpectedly changed storage");
        return Ok(());
    }
    let stored = matches.next().ok_or("missing tracked reply")?;
    assert!(matches.next().is_none(), "duplicate tracked reply");
    for field in ["created_at", "updated_at"] {
        let timestamp = stored
            .get(field)
            .and_then(Value::as_str)
            .ok_or("missing write timestamp")?;
        assert_eq!(
            DateTime::parse_from_rfc3339(timestamp)?,
            clock,
            "{field} differs from HTTP Date"
        );
    }
    let id = stored
        .get("id")
        .and_then(Value::as_u64)
        .ok_or("missing row ID")?;
    assert_eq!(
        result.pointer("/reply/comment_id"),
        Some(&json!(id.to_string())),
        "client reported the wrong stored ID"
    );
    assert_eq!(
        stored.pointer("/user/login"),
        Some(&json!("writer")),
        "unexpected posting identity"
    );
    if case == Case::Inline {
        assert_eq!(
            stored.get("in_reply_to_id"),
            Some(&json!(5001)),
            "reply was not attached to the root"
        );
    }
    Ok(())
}

async fn exercise(binary: &Utf8Path, case: Case) -> Result<()> {
    let server = Simulator::start(config(case)).await?;
    let origin = server.base_uri();
    let result = invoke(binary, origin, case).await?;
    match case {
        Case::Preview => assert!(
            result.get("message").is_some() && result.get("reply").is_none(),
            "preview should contain only the composed message"
        ),
        Case::Refused => assert_eq!(
            result.get("write_state"),
            Some(&json!("unknown")),
            "refusal should leave outcome unknown"
        ),
        Case::Replay | Case::Inline => {
            assert_eq!(
                result.get("deduplicated"),
                Some(&json!(false)),
                "first submission unexpectedly deduplicated"
            );
            let replay = invoke(binary, origin, case).await?;
            assert_eq!(
                replay.get("deduplicated"),
                Some(&json!(true)),
                "replay failed to find the original reply"
            );
            assert_eq!(
                replay.pointer("/reply/comment_id"),
                result.pointer("/reply/comment_id"),
                "replay changed the ID"
            );
        }
        Case::Stored => assert_eq!(
            result.get("verified"),
            Some(&json!(true)),
            "stored reply was not recovered"
        ),
    }
    timeout(Duration::from_secs(10), check_rows(origin, case, &result)).await??;
    let trace = server.shutdown().await?;
    check_history(&trace, case);
    Ok(())
}

fn check_history(trace: &ObservationSnapshot, case: Case) {
    assert!(
        !trace.lost && !trace.requests.is_empty(),
        "incomplete evidence"
    );
    if matches!(case, Case::Refused | Case::Stored) {
        // One independent GET follows the client's own recovery search.
        let mut after = trace
            .requests
            .iter()
            .skip_while(|entry| entry.method != "POST")
            .skip(1);
        assert!(
            after
                .next()
                .is_some_and(|event| event.method == "GET" && event.route.ends_with("/comments")),
            "missing client recovery search"
        );
        assert!(after.next().is_some(), "missing independent observation");
    }
    let writes: Vec<_> = trace
        .requests
        .iter()
        .filter(|entry| entry.method == "POST")
        .map(|entry| entry.status)
        .collect();
    let expected: &[u16] = match case {
        Case::Preview => &[],
        Case::Refused | Case::Stored => &[503],
        Case::Replay | Case::Inline => &[201],
    };
    assert_eq!(writes, expected, "{case:?} POST history");
}

fn main() -> Result<()> {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    let binary = env::args_os().nth(1).ok_or("expected path to vk")?;
    let path = Utf8PathBuf::from_os_string(binary)
        .map_err(|_| "vk path must be valid UTF-8")?
        .canonicalize_utf8()?;
    for case in [
        Case::Preview,
        Case::Replay,
        Case::Inline,
        Case::Refused,
        Case::Stored,
    ] {
        runtime.block_on(exercise(&path, case))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    //! Check that bounded output capture rejects an oversized stream.

    use super::read_bounded;

    #[rstest::rstest]
    #[tokio::test]
    async fn accepts_exact_limit_and_rejects_the_next_byte() -> std::io::Result<()> {
        let bytes = vec![0_u8; 1024 * 1024];
        assert_eq!(
            read_bounded(bytes.as_slice()).await?.len(),
            bytes.len(),
            "exactly 1 MiB must succeed"
        );
        assert!(
            read_bounded(tokio::io::repeat(0)).await.is_err(),
            "the next byte must cause rejection"
        );
        Ok(())
    }
}
