# 1.2–1.3 Manage a seeded Core process for Rust client tests

Status: IMPLEMENTED

## Purpose / big picture

Rust tests can start a private GitHub simulation, point an unmodified client at
the resulting URL, inspect redacted requests and stop the child. A live
`vk reply` exercise shows that preview and replay avoid extra writes and that
recovery finds a stored comment when its acknowledgement failed.

## Constraints

Use one lifecycle authority, `Simulator::start`. Bind only 127.0.0.1 on port
zero so the operating system chooses a free port. Never inspect or kill
unrelated processes. Keep GitHub semantics in Core. Use private synthetic
credentials, no real account, registry release, vk edits or dependency on a
neighbouring checkout in default tests. Preserve the real Octocrab checkpoint.

## Tolerances (exception triggers)

Stage intended files and run `git diff --cached --numstat 179bdee0`. Count
additions plus deletions against that base by whole file, excluding ExecPlans
from every limit. Code covers executable scripts, source, tests and features
(65 files, 9,000 lines). Configuration covers settings, workflows, manifests
and locks (14 files, 5,000 lines). Documentation covers remaining prose (14
files, 2,000 lines). No generated exemptions. Allow roughly half these
independent budgets for adversarial process tests, dependency resolution and
review after the four task implementations and client exercise. Stop at a
ceiling, a second lifecycle path, a new service or a design conflict. Mark
BLOCKED, record options, impacts and trade-offs and seek direction.

## Risks

A Git dependency may lack a built distribution. Validate the actual frozen
install and development export in isolation. Drain both pipes continuously with
bounded retention so noise cannot deadlock startup. Arm cleanup at spawn to
cover cancellation before readiness. Avoid sleeps as evidence of exit.

## Progress

- [x] 2026-12-20 18:48 UTC. Checked checkpoint, design and client fixtures.
- [x] Logisphere review complete. Conditions incorporated below.
- [x] Compile the handle and pass focused protocol tests.
- [x] Run five real vk consumer scenarios and 11 live server cases.
- [x] Verify an immutable published Core revision without a linked checkout.
- [x] Exercise the guide with rustdoc, classify startup errors, cap both vk
  streams at 1 MiB each and drain protocol output before runner exit.
- [x] Verify generated request retention, sequence gaps, diagnostic suffixes
  and line limits. Mutations disabling gap and invalid-event handling failed
  their regressions. The 12th live case refused an oversized configuration.
  With the size guard removed, the same valid configuration started a listener.
- [x] Exercise early runner exit with a helper holding output pipes. Both exit
  codes failed before the repair and passed after bounded group cleanup.

- [x] 2026-12-21. Require `SimulatorError::ReadinessTimeout` for a silent
  child. Read its PID marker, verify `ESRCH` and `ECHILD`, and bound cleanup.
  Three repetitions of the signal cases passed with an interruptible wait.
- [x] 2026-12-21. Reproduce the GraphQL schema identity failure and check a
  real query after installing one GraphQL runtime. All 14 live cases passed.

## Surprises & discoveries

The live Octocrab write initially retried HTTP 503 and consumed the one-shot
failure. The test now disables retries explicitly and asserts the first
response plus an independent read. Cancellation also needs an explicit wake-up
because aborting a running blocking task does not interrupt it.

The original checkpoint imported the package with Bun's development condition.
It had a disposable runner and a separate child owner. The library now owns the
process and replaces the original greeting.

## Decision log

On 2026-12-20, keep the runner private as designed. The launcher in Core issue
156 has independent ownership. Consume an immutable installable Core commit and
keep external vk validation explicit so ordinary CI remains self-contained. The
user authorized execution after review.

On 2026-12-21, override GraphQL to 16.14.2 in the private runner. Yoga and the
schema builder must use a single copy. Revisit the override once their
supported versions overlap. A stale nested copy required a clean install.

## Outcomes & retrospective

The diagnostic property compares the entire UTF-8 suffix after each entry.
Eleven focused tests passed. Clearing prior entries in an isolated mutation
failed on two single-character entries containing an accented e.

The current pin is Core `5ec27ad`. It validates replacement tables before
accepting comment fixtures.

The Rust process owner and private runner compile. Protocol unit tests pass.
The first real vk consumer run passed five scenarios against a local Core
checkout. The live simulator suite passed 11 of 11 cases, including malformed
configuration and listener shutdown. A frozen Bun installation of Core commit
`ba161677f223572226158c5279ed3e5cd5aec8c9` from PR 166 reproduced all 11 cases,
both live Octocrab checkpoint scenarios and all five real vk cases from an
unrelated working directory. The consumer tree matched the merged vk revision
`04a49f39`. Verify the Core merge tree before landing Rentaneko and repeat the
installation if the dependency changes.

The repaired Core dependency at `5ea02f753b1770d0ace3c820e06f818d98e3d573`
passed the same live tests and all five vk cases from a fresh installation. It
also passed the executable guide test. This revision uses shared comment tables
and protects raw request logs before any application handlers run.

The second Core repair, `daed3333f52713d1e094164189d176e2425ad98a`, passed the
independent frozen-install suite and the real vk example with the clock
assertion enabled. Octocrab now reads the HTTP Date on its list response and
compares the instant with both timestamps for each stored reply.

A live Bun listener now records receipt of both stdin EOF and SIGTERM,
remaining open until forced termination. The test connects before shutdown,
checks that the child has already been reaped and rejects a fresh connection
within seven seconds. The first run took 4.05 seconds. The dependency now
includes upstream tracing protection at `20ea846`.

Generated noise sequences now precede both reported errors and malformed known
events. In each case, a subsequent valid readiness frame cannot supply a port.
The single-router Core revision `0b0259d` passed the independent live suite and
real vk consumer before pinning. The first review revision used Core `bd1f1a8`
and required Bun 1.3.12. With a delayed pipe reader, Bun 1.3.11 delivered
65,536 of 1,048,576 bytes before exit. Bun 1.3.12 delivered all bytes using the
same stdout completion callback.

### Recorded acceptance runs

The forced-shutdown and non-zero signal-handler assertions both failed before
the shutdown status repair. All five shutdown checks then passed. The terminal
frame regression and generated noise checks passed. No original red run was
retained for those two checks. The live forced-kill probe observed both
signals, a reaped child and refused reconnect in 4.05 seconds.

An instrumented copy of the consumer at `48c50c7` printed only counts and exit
codes with Core `0b0259d`. Counts include the independent Octocrab read. Every
trace had `lost == false`. The example process itself exited zero.

| Scenario           | vk exit codes | GET | POST |
| ------------------ | ------------- | --- | ---- |
| Preview            | 0             | 3   | 0    |
| Replay on page two | 0, 0          | 9   | 1    |
| Inline root        | 0, 0          | 8   | 1    |
| Before storage     | 5             | 5   | 1    |
| After storage      | 0             | 6   | 1    |

## Context and orientation

At `179bdee0`, `src/lib.rs` is a stub. Read `tests/checkpoint_support/mod.rs`
and `tests/checkpoint_support/checkpoint_runner.ts` with
`tests/octocrab_compatibility_checkpoint.rs`. They demonstrate startup and a
real token request. Check `Cargo.toml`, `package.json`, both locks and the
Makefile before moving dependencies into library scope. The completed 1.1.1
plan allowed 12 files and about 400 net Rust lines for test-only work. No
comparable repeated increases were found. The new scope includes parser,
runner, process guard, public API, integration tests, hooks and guide updates.

## Conformance basis

Use `docs/terms-of-reference.md` §6, `docs/rentaneko-design.md` §§3–9 and
13–15, ADR 0001 and `docs/roadmap.md` at the above base. EP-M1 evidence A
covers 1.2.1 and 1.2.2, B covers 1.3.1 and 1.3.2, and C exercises only the
available Core hooks in 3.2.2. Leave that broader task and prerequisite 3.2.1
open. No Podbot, filesystem atomicity or complete fixture claim. External
validation uses vk revision `26117afb` and its `tests/reply_bdd/sandbox.rs` and
`tests/features/reply.feature`.

## Verification plan

### Abstract model

One startup owns one directory, child and stdin pipe. Starting transitions to
ready only after a valid line, or to cleanup on error, timeout, cancellation or
exit. Dropping a ready handle enters cleanup. Request observations belong to
one instance and never imply a write succeeded.

### Invariants and lemmas

A requires one valid v1 event to construct a usable origin. Unclassified lines
cannot change state. B requires that closing stdin reaches the child, and that
a failed graceful close leads to bounded escalation against only the owned
child. Owning resources before the first cancellable wait makes early returns
follow the same cleanup path. C requires observations from the active server
and an independent read to distinguish stored and refused writes.

### Axioms (trusted, not verified here)

Trust OS pipe closure, signal delivery on supported Unix systems and process
wait semantics, Bun's listener address, Core's committed row visibility and the
client's JSON contract. Exercise each through the actual process where
available. No guarantee covers a kernel that never schedules a killed child.

### Methods per obligation

Run `cargo test --lib` for A. Use rstest tables and proptest sequences of noise
followed by valid readiness, errors and malformed known events. Cover missing
fields, wrong versions, additive fields, foreign hosts and ports 0, 1, 65535,
65536 and fractions. Require witnesses for each classification and verify that
malformed readiness never constructs a URL.

Run `cargo test --test simulator -- --ignored` for B and C. Compare two
concurrent live handles, shut one down and read through the other. Exercise
invalid config, stdin EOF, both signals, early exit, noisy timeout,
cancellation and a child that confirms it ignores graceful shutdown. Observe
exit and failed reconnect within bounds, including the kill path. Check
diagnostics survive truncation without secret sentinels. Run the real Octocrab
checkpoint and compare redacted non-empty event sequences with stored comments
and the client results below. A refusal is the negative control for a stored
error.

### Formal verification decision

Use generated parser cases and coordinated process tests. The main risks are
interactions with OS pipes and Bun outside a pure model. These tests cover the
listed transitions without claiming exhaustive OS interleavings.

### Suggested BDD features

Bind these EP-M1 examples with rstest-bdd in `tests/features/simulator.feature`
and the simulator integration suite.

```gherkin
Feature: Manage isolated simulations
  Scenario: Separate listeners
    Given two running simulators
    When one handle is dropped
    Then only the other simulator still serves requests
  Scenario: Reject unsafe binding
    Given a config requesting a non-loopback host
    When the runner starts
    Then it reports a versioned error and exits unsuccessfully
  Scenario: Inspect an ambiguous write
    Given a simulated failure after storage
    When a client posts one reply
    Then the log shows one write and the list shows one new reply
```

## Plan of work

### EP-M1 Start and observe a seeded server through one Rust handle

Update the immutable Git reference in `package.json` to the pushed Core
revision with comment routes and hooks. Regenerate `bun.lock` using
`bun install`. Verify from a fresh install with no linked checkout. Retain the
package import `simulacat-core` under `bun --conditions development`. Use the
existing pin for baseline protocol work while Core is being built.

Implement a private `runner/start.ts` reading one config file. Require integer
`version` 1, object `initialState` and `bind` with host 127.0.0.1 and port 0.
Ignore unknown additive fields. Delegate seed validation to Core and pass
validated opt-in synthetic actor and fault settings to `simulation`. Bind with
`app.listen(0, "127.0.0.1")`. Check the actual address before emitting one
readiness line. On invalid input emit a safe v1 error and exit non-zero. Handle
stdin closure, SIGTERM and SIGINT even during startup and close once.

Parse UTF-8 newline-delimited JSON (NDJSON) in Rust. Keep bounded diagnostic
tails for non-JSON, non-object and unknown lines. Reject malformed known
events, and accept additive fields on valid events. Examples follow.

```json
{"version":1,"event":"listening","host":"127.0.0.1","port":49152}
```

```json
{"version":1,"event":"error","message":"Invalid bind settings"}
```

Replace the greeting and its test with the public handle and typed errors.
Offer default and seeded construction through one start implementation. Own
temporary files, child, pipe, base URI and installation ID. Keep output
draining after readiness and expose bounded redacted observations with loss
signalled. In synchronous Drop close stdin, request graceful stop, poll to a
deadline, then kill and reap with a shorter bound. Document times and error
handling. Migrate the checkpoint to this owner and remove duplicate support.
Document usage in `docs/users-guide.md` and align design and roadmap status.

## Milestones and plateaus

EP-M1 is the only milestone. Check A through C, dependency provenance and the
design against the resulting API. Mark only fully demonstrated roadmap tasks
complete. Leave Octocrab convenience wrappers and Podbot scenarios for their
own tasks.

## Concrete steps

From the root run `bun install --frozen-lockfile` and `make test` for the
baseline. For each contract add the failing unit or integration example first.
Verify the failure reason, implement minimally, rerun and refactor. After
implementing the runner, try this with stdin held open until Ctrl-C.

```sh
cfg=$(mktemp /var/tmp/rentaneko.XXXXXX)
cat > "$cfg" <<'JSON'
{"version":1,"initialState":{"users":[],"organizations":[],"repositories":[],
"branches":[],"blobs":[]},"bind":{"host":"127.0.0.1","port":0}}
JSON
bun --conditions development runner/start.ts "$cfg"
rm -f "$cfg"
```

## Validation and acceptance

Provide an explicit opt-in executable exercise, for example
`examples/reply_simulation.rs`, taking the absolute vk path. Run it against the
specified checkout without modifying tracked files.

```sh
vk_root=/data/leynos/Projects/vk.worktrees/vk-reply
cargo build --manifest-path "$vk_root/Cargo.toml" --bin vk --target-dir /var/tmp/rentaneko-vk
cargo run --example reply_simulation -- /var/tmp/rentaneko-vk/debug/vk
```

Seed `acme/widgets` pull 123 with issue comment 4002 from mona and review
comment 5002 under root 5001. Map a fake Bearer token to writer. Clear the
child environment and set HOME and XDG_CONFIG_HOME to a private directory.
Write mode 0600 token and `vk/config.toml` files there. Under `[reply]` set
`github_token_file = '~/token'`, `lifecycle_login = 'octocat'` and `api_origin`
to the handle's loopback URI. Invoke the binary with these arguments under a
timeout.

```sh
vk reply 123#issuecomment-4002 --repo acme/widgets -m Applied. --json \
  --tracking-id 6f1c2b9e-3d4a-4e8b-9a57-0c2d8e1f4b6a
```

First append `--dry-run` and require exit 0 with zero writes. Post normally and
replay with the same ID, requiring exit 0 and one total POST. Repeat on a fresh
server for `123#discussion_r5002` and check the POST used root 5001. On fresh
servers compare pre-commit and post-commit ambiguous 5xx responses. Expect one
POST each, exit 5 with unknown outcome when absent and exit 0 after recovery
when stored. Check JSON, independent listing and request order.

Run the final gates sequentially and expect all exits zero.

```sh
bun install --frozen-lockfile
make fmt
make check-fmt
make lint
make test
make spelling
make test-workflow-contracts
make markdownlint
make nixie
```

## Idempotence and recovery

Use a new private directory and listener for each run. On interruption drop
only the owned handle. Restore the previous manifest and lock together if the
new pin fails, then verify the checkpoint. Push every gated commit, following
AGENTS.md checkpoint markers until the final EP-M1 commit.

## Artefacts and notes

Save large logs under `/var/tmp`. Add red and green results, exact revisions,
observed exit codes, redacted request counts and teardown evidence here.

## Interfaces and dependencies

Expose `Simulator`, `base_uri()`, `installation_id()` and typed startup errors
from `src/lib.rs`. Prefer existing Tokio, nix and serde_json dependencies,
adding focused serialization, temporary directory and error support as needed.
Keep configuration and evidence typed at the process boundary.

### Shared wire contract

Keep the top-level `comments` option beside `initialState` in both Rust runner
config and Core `simulation`. This avoids changing mapped fixture types in
parallel PR 137. Core validates the following optional fields. Omitted arrays
are empty. The clock defaults to system time. Use one clock for HTTP Date and
stored timestamps. Only review replies set `inReplyToId`.

```json
{
  "canonicalOwnership": true,
  "issueComments": [],
  "reviewComments": [
    {"owner":"acme","repo":"widgets","number":123,"id":5001,
     "author":{"id":7,"login":"mona","type":"User"},"body":"Review",
     "createdAt":"2026-01-01T00:00:00Z","updatedAt":"2026-01-01T00:00:00Z"}
  ],
  "bearerUsers":[{"token":"synthetic-only","login":"writer"}],
  "faults":[{"method":"POST","path":"/repos/acme/widgets/issues/123/comments",
             "times":1,"status":503,"phase":"after"}],
  "now":"2026-01-02T00:00:00Z"
}
```

Seed mona, writer and the referenced repository and pull request in
`initialState`. The vk fixture opts into canonical ownership URLs because the
client verifies these identities independently of its transport origin. The URL
for reading an individual comment remains local. Phase `before` refuses without
storage and `after` fails after storage. Pass a top-level Core `onRequest`
callback alongside `comments`. Forward the four fields as an NDJSON event. Rust
retains a bounded history and reports loss. Synchronize observation consumption
before asserting counts.

```json
{"version":1,"event":"request","sequence":1,"method":"GET","route":"/user","status":200}
```

For EP-M1 check that a next Link with `rel="next"` exists exactly when more
rows remain. Compare 100 and 101 rows at page size 100 and place the replay
match on page two for vk. Assert the recovered ID equals the unique stored
reply ID after exactly one POST, with no lost log entries. Check a fixed server
Date against the write clock and exercise the client's since filter.

## Revision note

Initial draft on 2026-12-20 defines one managed process milestone and a
separate executable validation command. Review and implementation were pending
at that point.

Review update on 2026-12-20 specifies the separate comment option, clock,
request events and second-page replay to protect parallel fixture work and make
the cross-repository validation reproducible.

Implementation update on 2026-12-21. EP-M1 is IMPLEMENTED. The Rust handle owns
the Bun process, reads bounded observations and shuts down the listener. The
default suite passed 277 tests and skipped 16. All 13 live simulator tests
passed, including stdin closure without signals. The real vk binary passed
preview, replay, inline reply and both failure scenarios.

Review update on 2026-12-21. At `713afe8`, the default suite passed 277 tests
and skipped 17. All 14 live simulator cases passed, including the GraphQL
query, listener closure on stdin EOF and the three-event trace across shutdown.
Both Octocrab cases and the five real vk cases passed. The silent-child test
requires a timeout, process disappearance and no waitable child. Hosted
build-test passed for this revision.
