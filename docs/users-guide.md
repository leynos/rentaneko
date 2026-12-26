# User Guide

Start with [a private GitHub simulation](#start-a-private-github-simulation) to
run a client against a fresh, seeded server. The following sections also
describe the build and test tooling inherited from the project template.

## Generated Tooling

Generated projects use Rust 2024, a pinned nightly toolchain, strict lint
settings, and documented starter code. Library projects render `src/lib.rs`.
Application projects render `src/main.rs`, `src/lib.rs`, release automation, and
`[package.metadata.binstall]` metadata for binary installation.

Default development builds keep no incremental state and no debug information
(`[profile.dev]` sets `incremental = false` and `debug = 0`), so a debugger
sees no source-level debug information; set `CARGO_PROFILE_DEV_DEBUG=true` to
debug, or `CARGO_INCREMENTAL=1` to rebuild incrementally. `.cargo/config.toml`
also sets `[unstable] embed-metadata = false`, which builds dependencies
without embedded metadata.

Development builds use LLVM, the default codegen backend. On Linux targets,
`.cargo/config.toml` configures clang to link with `mold` so local debug builds
link quickly. Coverage generation uses `lld` instead because LLVM coverage
tools expect LLVM-compatible linker behaviour.

The `test`, `typecheck`, `build` and `lint-clippy` targets keep any exported
`RUSTFLAGS` and add `-Zthreads=8`, plus the `mold` linker flag when both the
build host and the compilation target are Linux. `make release` adds neither
flag and passes an exported `RUSTFLAGS` through. To build for another target,
set `CARGO_BUILD_TARGET` (`host-tuple` means the host's own triple); a
`--target` in `CARGO_FLAGS`, `TEST_FLAGS` or `CLIPPY_FLAGS` stops the targets
with an error, because Make cannot read it, on any host. The
[migration note](migrating-to-composed-rustflags.md) lists the changes callers
need to make.

`make coverage` assigns its own `RUSTFLAGS`: it does not keep an exported value
and adds neither standard flag, and it builds on LLVM because
`-Cinstrument-coverage` is LLVM-only.

## Makefile Targets

The generated `Makefile` exposes these public targets:

- `make all` runs formatting checks, linting, and tests.
- `make check-fmt` verifies Rust formatting.
- `make lint` runs rustdoc, Clippy, and Whitaker with warnings denied. The
  Whitaker half ignores an exported `RUSTFLAGS` and assigns its own. It is the
  aggregate of two targets you can run alone: `make lint-clippy` (rustdoc and
  Clippy, which take the build standard's flags) and `make lint-whitaker`.
  Whitaker builds with its own installer-managed toolchain, so `lint-whitaker`
  clears inherited encoded flags, target, linker and C compiler settings,
  assigns `RUSTFLAGS` the warning policy alone, selects LLVM for the
  development profile, and receives the warning policy through
  `DYLINT_RUSTFLAGS`; it takes none of the standard's development flags.
- `make test` runs `cargo nextest run` when cargo-nextest is installed and
  falls back to `cargo test` otherwise. All projects also run doctests.
- `make build` builds the debug target.
- `make release` builds the release target.
- `make coverage` writes `lcov.info` using `cargo llvm-cov` and `lld`.
- `make audit` derives the Rust workspace root with `cargo metadata`, checks
  that packages covered by the repository-owned default RustSec ignores are not
  reachable through normal or build dependencies, fails that preflight before
  auditing if any such package is reachable, and otherwise runs `cargo audit`
  once from the workspace root with the documented default advisory ignores. The
  [developer guide](developers-guide.md) lists the current default ignores.
- `make markdownlint` checks Markdown files.
- `make nixie` validates Mermaid diagrams.

Install `clang`, `lld`, `mold`, `python3`, and `cargo-audit` before running the
full generated workflow locally on Linux.

## Start a private GitHub simulation

Upgrading from `greet()`? See the [migration guide](v0-2-0-migration-guide.md).

Rust tests can start a local Simulacat Core server with `Simulator::start`.
Each handle owns its configuration, child process and loopback listener. The
operating system selects a free port. Dropping the handle closes its standard
input and reaps the child. For a test that checks the complete request trace,
call `shutdown().await` and inspect the returned observation snapshot. The
snapshot retains the most recent 1,024 requests. Check `lost` before relying on
exact counts. Discarding a truncated or oversized frame sets `lost` even when
no later event arrives. Each event contains a sequence number, method, route
template and status. GraphQL requests use the fixed route `/graphql`. The
query, variables and operation name stay out of the event. Diagnostic
categories describe discarded lines without their payloads.

`Simulator::default_runner()` constructs the Bun command with the package
directory as its working directory. Use
`Simulator::start_with_runner(config, command)` for a relocated runner. Supply
a trusted `std::process::Command` with its working directory and arguments.
Rentaneko appends the private configuration path and owns the pipes. For a
partial history, call `observations()?`. A poisoned lock reports
`SimulatorError::ObservationPoisoned`, so an unavailable history cannot be
mistaken for a successful empty trace.

Use `Simulator::installation_id()` for the first seeded installation's ID. The
default is 2000. A user-only fixture can omit installations or supply an empty
array. In that case the handle returns zero. When an installation is supplied,
a missing or invalid first ID returns `SimulatorError::Configuration` before
the runner is launched.

The operation determines which `SimulatorError` variants to handle.

- `start` and `start_with_runner` can report `Configuration`, `ProcessLaunch`,
  `ReadinessTimeout`, `PrematureExit`, `MalformedReadiness`, `RunnerRefusal` or
  `Cancelled`. Check the fixture and executable before retrying.
- `observations` and `shutdown` report `ObservationPoisoned` when a writer
  fails while holding the history lock.
- `shutdown` reports `Shutdown` for unsuccessful runner exits or incomplete
  drains. Startup and shutdown can also report `Io` or `Task` for operating
  system and worker failures.

Startup waits up to ten seconds for readiness. Shutdown closes stdin and allows
three seconds for graceful exit. On Unix, a child that ignores stdin closure
receives `SIGTERM` and has one more second to exit. Forced termination allows
up to one second for reaping. Each reader has a one-second drain limit.
Explicit shutdown reports unsuccessful runner exits and incomplete drains. It
can succeed when the runner exited successfully but a helper holding an output
pipe required forced termination. Drop performs best-effort cleanup. It cannot
report a failure. Call `shutdown().await?` explicitly in tests that need to
verify cleanup.

<!-- tested-example: simulator-lifecycle -->
```rust,ignore,standalone_crate
use rentaneko::{Simulator, SimulatorConfig};

# async fn example() -> Result<(), Box<dyn std::error::Error>> {
let simulator = Simulator::start(SimulatorConfig::default()).await?;
let origin = simulator.base_uri().to_owned();
let observations = simulator.shutdown().await?;
assert!(origin.starts_with("http://127.0.0.1:"));
assert!(!observations.lost);
# Ok(())
# }
# #[tokio::main(flavor = "current_thread")]
# async fn main() -> Result<(), Box<dyn std::error::Error>> {
#     example().await
# }
```

Supply `initial_state` and `comments` as JSON values in `SimulatorConfig` to
seed repositories, comments, synthetic Bearer users, failures and a fixed
clock. Each start uses a fresh server. Keep synthetic tokens private to the
test process. The default state includes installation 2000 for Octocrab
compatibility tests. The runner accepts configuration files up to 8 MiB. Larger
files fail before parsing.

Run `make test-live` to execute the guide example, simulator protocol tests and
Octocrab compatibility scenarios with Bun. Ordinary `make test` checks the
guide markers without starting Bun. To exercise the real client, run
`cargo run --example reply_simulation -- /absolute/path/to/vk`.
