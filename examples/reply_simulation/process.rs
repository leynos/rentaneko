//! Run vk in an isolated home and capture its bounded output.

use std::{
    process::{Output, Stdio},
    time::Duration,
};

use camino::Utf8Path;
use cap_std::fs::{Dir, Permissions, PermissionsExt};
use serde_json::Value;
use tokio::{
    io::{AsyncRead, AsyncReadExt},
    process::Command,
    time::timeout,
};

use super::{Case, Result, TOKEN, TRACKING};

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

pub(super) async fn invoke(binary: &Utf8Path, origin: &str, case: Case) -> Result<Value> {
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

/// Run a GraphQL issue read with no access to the caller's configuration.
pub(super) async fn read_issue(binary: &Utf8Path, origin: &str, target: &str) -> Result<Output> {
    let home = tempfile::tempdir()?;
    let mut command = Command::new(binary);
    command
        .env_clear()
        .current_dir(home.path())
        .kill_on_drop(true)
        .env("HOME", home.path())
        .env("XDG_CONFIG_HOME", home.path())
        .env("PATH", home.path())
        .env("GITHUB_GRAPHQL_URL", format!("{origin}/graphql"))
        .env("GITHUB_TOKEN", TOKEN)
        .env("NO_COLOR", "1")
        .args(["issue", target]);
    timeout(Duration::from_secs(15), capture(&mut command)).await?
}
