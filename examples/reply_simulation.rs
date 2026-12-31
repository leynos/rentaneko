//! Exercise a real vk binary against disposable loopback servers.
//!
//! Run with `cargo run --example reply_simulation -- /absolute/path/to/vk`
//! after installing the frozen Bun dependencies.

use std::env;

use camino::Utf8PathBuf;

#[path = "reply_simulation/checks.rs"]
mod checks;
#[path = "reply_simulation/fixture.rs"]
mod fixture;
#[path = "reply_simulation/process.rs"]
mod process;
#[path = "reply_simulation/readback.rs"]
mod readback;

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

fn main() -> Result<()> {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    let binary = env::args_os().nth(1).ok_or("expected path to vk")?;
    let path = Utf8PathBuf::from_os_string(binary)
        .map_err(|_| "vk path must be valid UTF-8")?
        .canonicalize_utf8()?;
    runtime.block_on(checks::exercise_issue(&path))?;
    for case in [
        Case::Preview,
        Case::Replay,
        Case::Inline,
        Case::Refused,
        Case::Stored,
    ] {
        runtime.block_on(checks::exercise(&path, case))?;
    }
    Ok(())
}
