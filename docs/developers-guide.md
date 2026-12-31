# Developer Guide

This guide explains the contributor workflow for the generated Rentaneko
project.

## Spelling policy

Run the spelling gate with:

```bash
make spelling
```

`TYPOS_CONFIG_BUILDER_VERSION` in the `Makefile` pins the
`typos-config-builder` release the gate runs (currently `v0.1.3`). Raise it
together with the regenerated `typos.toml`, never on its own.

The tracked `typos.toml` is regenerated on every run from the live shared
dictionary and the repository-specific `typos.local.toml` overlay. Never edit
generated entries by hand; add only narrow repository terminology to the
overlay. Because the dictionary is live, `typos.toml` must never be drift
checked in continuous integration.

The pinned `typos-config-builder` release refreshes the estate dictionary into
an untracked local cache only when the authoritative copy is newer. A valid
cache remains usable when the network is unavailable. The gate also enforces
the shared phrase corrections that Typos cannot match as whole phrases, because
Typos splits hyphenated phrases into separate words.

## Local Workflow

Use `make all` as the public entrypoint for formatting, linting, and tests.
`make lint` runs rustdoc, Clippy, and Whitaker. `make test` prefers
`cargo nextest run` and falls back to `cargo test` when cargo-nextest is not
available. `make audit` derives the Rust workspace root with `cargo metadata`,
logs workspace member manifests, and runs `cargo audit` once from the workspace
root. `make coverage` uses `cargo llvm-cov` with `lld`.

Install Bun 1.3.12 or newer and run `bun install --frozen-lockfile` to install
the pinned Simulacat Core revision. Run `make test-live` before merging
simulator changes. It exercises the published guide, the live simulator
protocol, forced termination with a real listener and both Octocrab scenarios.
Run `cargo run --example reply_simulation -- /absolute/path/to/vk` to verify
the client contract with a local vk binary that supports `reply`. The example
isolates credentials and uses loopback endpoints.

The Bun override pins `graphql` to 16.14.2 for the runner. Core requests
GraphQL 17, but Yoga 5.21.2 accepts GraphQL 15 or 16. Schema construction and
execution must share one module instance because Yoga checks the identity of
the schema class. Revisit the override when both packages support the same
version. After changing the lockfile, start with a fresh `node_modules` tree if
Bun retained a stale copy under `graphql-yoga/node_modules/graphql`.

Run `cargo test --test simulator graphql_executes -- --ignored` to check the
installed runtime. This live test posts a query to `/graphql` and checks the
returned root type. It also runs under `make test-live`.

The test suite runs once per pull request, in `ci.yml`'s coverage step. That
step runs the same tests `make test` runs except the doctests, which
`build-test` runs in a step of its own with
`cargo test --doc --workspace --all-features`. The repository used to carry an
`act-validation.yml` workflow that ran `make test WITH_ACT=1`, but nothing reads
`WITH_ACT` and no test is gated on Act, so that workflow ran the whole suite a
second time and was removed. The crate declares no features, so `make test`'s
`--all-features` selects the same tests as the coverage run's default.
`tests/workflow_suite_contract.rs` holds the split.

The contract reads workflows through the readers in
`tests/workflow_suite/reading.rs` (`Command`, `Workflow`, `Job`, `Step` and
`Manifest`) and `tests/workflow_suite/shell.rs`, which splits a command the way
the shell does and decides whether it runs the suite. The readers are private
to the `workflow_suite_contract` integration-test crate: its `reader_cases`,
`properties` and Linux-only `make_probe` modules call them, no other test does,
and no production code depends on them. Callers ask a value what it holds (a
job for its steps, a step for its condition, a command whether it runs the
suite) and pass the Makefile's default goal in, so a bare `make` counts as a
suite run only where that goal runs the suite. Extend the readers by adding a
spelling case to the contract, and prove it with a mutation of `ci.yml` that
the previous reader missed.

A bare `make` runs the Makefile's default goal, so the suite-once contract
reads that goal from the Makefile (`default_goal_of` in
`tests/workflow_suite/reading.rs`). It applies the `.DEFAULT_GOAL` assignments
in order, as GNU make does (manual, "Other Special Variables"). `=` and `:=`
replace the value, so the last one wins. `?=` changes nothing, because make
defines `.DEFAULT_GOAL` itself, empty, before it reads a makefile. `+=` appends
a word, and an empty `+=` keeps the current value. An empty `=` or `:=`
assignment clears the value. A value of several words, which make refuses, is
not read, and the reader falls back to the first rule that is not a special or
pattern target. A tab-indented line is recipe text, not an assignment. The
reader keeps each right-hand side as written and does not expand variable
references, so `.DEFAULT_GOAL = $(GOAL)` reads as `$(GOAL)` where make would
expand it; the fixtures that pin the reader to make use literal goals.

`the_reader_agrees_with_gnu_make` pins this to make itself and not to a reading
of its manual. It runs `make -f - -pn` on each fixture and compares the goal
make settles on (the `.DEFAULT_GOAL` line of the variable database) with the
reader's. The test is compiled on Linux only. It needs GNU make on `PATH` and
skips, printing the reason, on a host where `make` is absent or is not GNU
make. CI runs it on Linux, where GNU make is the make in use. The probe removes
`MAKEFLAGS`, `GNUMAKEFLAGS` and `MAKELEVEL` from make's environment first: a
`-q` in any of them makes make exit non-zero for a target that needs updating,
and an accepted fixture would read as refused.

The contract is split so each file stays under 400 lines:
`tests/workflow_suite_contract.rs` holds the workflow and manifest contracts,
`tests/workflow_suite/reader_cases.rs` the cases that drive the readers, and
`tests/workflow_suite/make_probe.rs` the comparison with GNU make. In its
sibling `make_skip.rs` the probe (`make_version`), the decision
(`require_gnu_make`, which returns a `Skip` reason as an error) and the report
(`report_skip`, which writes to a writer the caller supplies) are separate
units, each tested on its own.

`make_skip.rs` and `make_child.rs` are Linux-only support for the GNU make
comparison and do not call the readers. `make_child.rs` runs this test binary
as a child, with `PATH` naming no `make` or with it present, and requires every
make-backed test in `make_probe` to skip with its reason or run; the child gets
none of make's flag variables, and its selection never matches the child-run
tests, so it cannot recurse; a test holds that.

`tests/workflow_suite/properties.rs` holds the exhaustive bounded checks that
stand in for generated property tests: a suite command is found after every
harmless command, joiner and prefix; two harmless commands are never a suite
run; single-quoted text never adds one; and the default goal equals a reference
fold of every sequence of up to three assignments. `make_probe.rs` compares the
reader with real GNU make over the same sequences. The vocabularies are small
and closed, so enumeration is complete and needs no generator or extra
dependency.

## Prototype API Boundaries

The prototype API is constructor-shaped. `Simulator::start` delegates to
`Simulator::start_with_runner`, the single lifecycle authority for the Bun
child process, temporary configuration, base URI, and seeded installation ID.
Higher-level helpers must compose that handle rather than spawning or tearing
down another simulator process.

The proposed `OctocrabFixture` would be a thin convenience wrapper around
`Simulator` and a real `octocrab::Octocrab` client. It would keep Podbot's
first integration test small, but its long-term stability remains a design
question until the Podbot call site proves that the wrapper earns a public API
surface.

Rentaneko owns simulator lifecycle and `octocrab` construction only. It must
not assert Podbot's token-file permissions, temporary-file cleanup, or
atomic-rename behaviour. Podbot owns those filesystem contracts and should test
them directly.

### Simulator internals

Keep lifecycle changes aligned with the [design](rentaneko-design.md).
`Simulator::start(config: SimulatorConfig)` returns a future resolving to
`Result<Simulator, SimulatorError>`. The configuration carries JSON values in
`initial_state` for repository fixtures and `comments` for conversation
fixtures, identities, clock and fault controls. The private Bun entry point
`runner/start.ts` validates the envelope, starts Core and emits versioned
events. Rust owns process supervision and decodes those events in
`src/simulator/protocol/`. The frame reader bounds input, the event module
classifies each line and the history module retains a bounded tail.
`observations()` copies the current snapshot without draining the pipes.

Use `src/simulator/configuration.rs` for validation and serialization through
an injected writer. The process module owns launch and termination. The
readiness module translates runner events into startup results.

Write the versioned configuration to the private temporary directory before
launching the owned Bun process. Let the runner bind port zero on IPv4
loopback. Use `src/simulator/protocol/mod.rs` to drain newline-delimited JSON
(NDJSON) through bounded frames. Record diagnostic categories only. Reject
invalid readiness fields and use the loss flag when the retained request
history is incomplete.

Keep the stdin pipe open for the lifetime of the handle. Call
`shutdown().await` for complete observations. The shutdown code in
`src/simulator/process.rs` allows three seconds after EOF, then sends `SIGTERM`
to the owned Unix process group and waits one second before a forced kill. Keep
the leader unreaped while a helper holds either output pipe. This keeps the
process group identifier reserved until escalation ends. Report the leader’s
actual exit status even if a helper needed a forced kill. Check for reaping
within one further second. Keep `Drop` synchronous and best effort. Preserve
the error categories in `src/simulator/error.rs` for configuration, launch,
readiness, cancellation, worker failure and shutdown.

Run the Octocrab checkpoint with the same managed runner. Generate each test
signing key in memory with the development-only `uselesskey` crate. Pass its
transient PKCS#8 data directly to `jsonwebtoken::EncodingKey`. Never commit,
persist or log private key material.

## Tooling

LLVM is the default codegen backend: the estate standard dropped Cranelift,
with review due 14 May 2027 (see the
[concordat decision record](https://github.com/leynos/concordat/blob/main/docs/adrs/adr-0004-cranelift-is-not-part-of-the-rust-build-standard.md)).
The Cranelift selection in `.cargo/config.toml` is commented out. To opt in,
pass `--config 'profile.dev.codegen-backend="cranelift"'`; Cranelift does not
unwind, so no test may rely on a caught panic under it. An inherited
`CARGO_PROFILE_*_CODEGEN_BACKEND` can still select it. Every `rustflags` source
in `.cargo/config.toml` enables the parallel `rustc` frontend with
`-Zthreads=8`, and on Linux targets it also configures clang to link with
`mold` so debug builds link quickly. Cargo applies one `rustflags` source and
an assigned `RUSTFLAGS` replaces them all, so the Makefile restates both flags
as `STANDARD_RUSTFLAGS` for the targets that assign `RUSTFLAGS`, adding them to
any `RUSTFLAGS` the recipe inherits (setup-rust exports one in CI) rather than
replacing it; `lint-clippy` assigns it too. `lint-whitaker` is the exception
below. The Makefile adds `mold` only when both the host and the compilation
target (`CARGO_BUILD_TARGET`, when set) are Linux;
`CARGO_BUILD_TARGET=host-tuple` names the host's own triple, so it counts as
the host. Make reads the target from that variable alone, so a `--target` in
`CARGO_FLAGS`, `TEST_FLAGS` or `CLIPPY_FLAGS` makes the development targets
stop with an error telling the caller to set `CARGO_BUILD_TARGET` instead, on
any host, whether or not `mold` would apply. The recipes put an inherited
`RUSTFLAGS` first, ahead of the flags they append, and the contract checks that
order over generated sequences of caller flags with `proptest`. `make release`
assigns the inherited `RUSTFLAGS`, which is empty when the caller exports none
(a bare `cargo build --release` still takes both flags, because Cargo does not
select `rustflags` by profile) and coverage assigns its own, so neither takes
the standard flags. `tests/build_standard_contract.rs` holds the configuration
sources and those recipes to this. Coverage generation holds the development
profile on LLVM, because `-Cinstrument-coverage` is LLVM-only and the
development profile may select Cranelift, and uses `lld` because LLVM coverage
tooling expects LLVM-compatible linker behaviour.

CI runs the doctests outside the Makefile, in a standalone `Run doctests` step
of `ci.yml` that calls `cargo test --doc` directly, so the Makefile's
`STANDARD_RUSTFLAGS` cannot reach it. The step therefore assigns its own
`RUSTFLAGS` with `-D warnings`, the frontend flag and the Linux linker flag,
because an assigned `RUSTFLAGS` replaces every `rustflags` source in
`.cargo/config.toml`. Cranelift, which an opt-in or an inherited profile
variable can select, cannot instrument coverage, so `make coverage` also sets
`CARGO_PROFILE_DEV_CODEGEN_BACKEND=llvm` on the `cargo llvm-cov` command itself.
`tests/build_standard_contract.rs` reads both: the doctest step's flags, and
the coverage command's backend selection, and fails if either is dropped.

`clippy.toml` disallows `std::env::set_var`, `remove_var` and `set_current_dir`
because a test that changes the process-wide environment or working directory
forces the runner to serialize tests. Inject an environment object, pass a
directory in, or isolate the change to a child process with `Command::env` and
`Command::current_dir`. Do not suppress these entries for in-process test
mutation.

`make lint` runs `lint-clippy` (rustdoc and Clippy, which take the standard's
flags) and `lint-whitaker`. Whitaker builds with its own installer-managed
toolchain, which must not inherit the development flags. The route is one `env`
prefix on the Whitaker command: it clears the inherited encoded flags, target
and linker settings, assigns `RUSTFLAGS` the warning policy alone, sets
`CARGO_PROFILE_DEV_CODEGEN_BACKEND=llvm`, and also passes the warning policy
through `DYLINT_RUSTFLAGS`. Assigning `RUSTFLAGS` matters: with it unset, Cargo
still reads the repository's `rustflags` and the route would carry the parallel
frontend and the `mold` flag. The LLVM override displaces any Cranelift
selection inherited from the environment, and
`CARGO_UNSTABLE_CODEGEN_BACKEND=true` opts in the temporary Cargo project where
Dylint builds its driver, which cannot discover the root configuration that
enables the unstable profile key. The contract reads `make -n lint-whitaker` on
a Linux and a macOS host for exactly that, and the CI Whitaker step still
provisions the Cranelift component with `cranelift: 'true'`.

Cognitive complexity is not gated by Clippy. Clippy's `cognitive_complexity`
scores code after macro expansion, so it counts branching a macro generated,
and neither `Cargo.toml` nor `clippy.toml` enables it. Whitaker's experimental
`macro_aware_cognitive_complexity` gates it at `max_complexity = 9`,
CodeScene's ceiling. `dylint.toml` opts in with
`[whitaker] experimental = ["macro_aware_cognitive_complexity"]`. Fix a finding
by extracting named helpers, never by raising the threshold.

The Concordat `rust-dev-build-footprint` rule keeps default development builds
small. `Cargo.toml` sets `incremental = false` and `debug = 0` in
`[profile.dev]`, which the test profile inherits, and `.cargo/config.toml` sets
`[unstable] embed-metadata = false`, the native Cargo setting for dated
nightlies from 2026-07-31. The trade-off is that a debugger sees no symbols or
line tables in a default development build and every rebuild recompiles whole
crates. To debug, run with `CARGO_PROFILE_DEV_DEBUG=true`; to rebuild
incrementally, set `CARGO_INCREMENTAL=1`. The contract holds all three settings.

Install `clang`, `lld`, `mold`, `python3`, and `cargo-audit` before running the
full generated workflow locally on Linux.

### Security audit ignores

`make audit` includes the repo-owned default ignores `RUSTSEC-2023-0071` and
`RUSTSEC-2024-0370`. `RUSTSEC-2023-0071` currently comes from `rsa` through the
test-only `octocrab` / `jsonwebtoken` App JWT path; the advisory has no fixed
upgrade and the AWS-LC JWT backend was evaluated but did not link in this
environment. `RUSTSEC-2024-0370` comes from `proc-macro-error` through the
`rstest-bdd-macros` test harness.

The `make audit` preflight should reject those repo-owned ignores when a
package is reachable through normal or build dependencies. That keeps the
default ignores confined to test-only or tooling-only paths, rather than
masking runtime code that ships in the normal dependency graph.

Security audit jobs may add `CARGO_AUDIT_IGNORES` for further narrowly scoped
RustSec advisories that affect unused or tooling-only dependency paths. Keep
each ignore tied to a documented runtime impact analysis, and remove it when
the affected dependency leaves the graph or the project starts using the
advised runtime path.

## CodeScene coverage and the CV-005 contract

Main owns coverage publication (estate rule CV-005). A pull request measures
coverage for its own ratchet check only, in the `build-test` job of `ci.yml`
(`with-ratchet: 'true'`, `publish-artefact: 'false'`); it never contacts
CodeScene. `.github/workflows/coverage-main.yml` runs on every push to `main`
in the `codescene` environment, generates coverage again and uploads it with
`mode: upload`, guarded on `github.ref == 'refs/heads/main'` alone. The token
reaches the uploader only through its `access-token` input, never an `env`.
When the repository has no `CS_ACCESS_TOKEN` (no CodeScene project yet) the
uploader records a `CodeScene upload skipped` notice and a step-summary line
and the run still succeeds.

`make test-workflow-contracts` checks that shape. It runs the shared
`cv005-contracts check --repository .` from the commit named by
`CV005_CONTRACTS_REF` in the `Makefile` (a bump of that pin is a reviewed
change, never a silent upgrade), then the local wiring tests in
`tests/workflow_contracts`. It needs `uv`, Python 3.13 for the checker, and
`pytest` and `pyyaml`, pinned in the `Makefile`. Both runs go through the
vendored `scripts/uv_gate.py` helper (`UV_GATE`), which needs `python3` 3.9 or
newer, finds `uv` on `PATH` (outside `~/.lody`) and runs offline first with at
most one online attempt; there is no `UV` override. `make all` and CI run the
target; `.github/cv005.toml` holds the repository name and nothing else. A
Dependabot pull request merged by the automerge workflow fires no push event,
so that merge publishes nothing until the next push to `main` (shared-actions
issue 518 tracks the fix).

A `uv` that reports only `Git operation failed` for a Git source missing from
the cache is not retried online by the helper: warm the cache once by running
`uv tool run` on that source, or use a `uv` that names the offline reason.

`make lint` runs `make interrogate`, which requires a docstring on every
definition under `INTERROGATE_TARGETS` (`scripts` and `tests` by default)
through the vendored helper. Add any new Python directory to the variable, and
run `make interrogate INTERROGATE_TARGETS="-vv scripts tests"` to list each
undocumented definition.

## YAML lint

`make lint` runs `make yamllint` and `make actionlint` as prerequisites.
`make yamllint` runs `yamllint --strict` over every tracked `.yml` and `.yaml`
file, reading `.yamllint.yml`, which extends the estate base
`.yamllint-estate.yml` (a verbatim copy of the concordat canon; do not edit
it). The base ignores Helm chart templates (`**/charts/**/templates/`), so a
tracked file there is passed to yamllint but not checked, and a local `ignore`
in `.yamllint.yml` replaces that entry rather than adding to it. Run it from
the repository root, because yamllint resolves `extends` against the current
directory. `make actionlint` checks the GitHub Actions workflows, accepting the
runner labels in `.github/actionlint.yaml`, and runs ShellCheck over their Bash
and `sh` `run:` scripts when it is on `PATH` (it skips PowerShell steps).

Install the tools locally at the versions CI uses:
`uv tool install yamllint==1.38.0`, and the `actionlint` 1.7.12 and
`shellcheck` 0.11.0 release binaries (a package manager's builds can differ and
change what the lint reports). CI installs the same pinned versions with the
`install-yaml-lint` action of `leynos/shared-actions` before it runs
`make lint`. The `YAMLLINT` and `ACTIONLINT` variables name the commands when
they are not on `PATH`.

## Mutation testing

`.github/workflows/mutation-testing.yml` runs cargo-mutants daily over what
changed, and over everything when started by hand, through the shared
`shared-actions` workflow. It is informational: a surviving mutant points at a
test gap and blocks nothing.
