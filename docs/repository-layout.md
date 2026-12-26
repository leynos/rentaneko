# Repository layout

This document describes the Rentaneko repository layout. It is the canonical
reference for where source code, tests, configuration, automation, and
long-lived documentation belong.

## Top-level tree

The tree below shows the repository structure. It is intentionally compact and
omits build output such as `target/`.

```plaintext
.
├── .cargo/
│   └── config.toml
├── .github/
│   ├── dependabot.yml
│   └── workflows/
│       ├── audit.yml
│       ├── ci.yml
│       ├── coverage-main.yml
│       └── dependabot-automerge.yml
├── docs/
│   ├── adrs/adr-0001-use-simulacat-core-for-octocrab-spike.md
│   ├── contents.md
│   ├── developers-guide.md
│   ├── rentaneko-design.md
│   ├── repository-layout.md
│   ├── roadmap.md
│   ├── rstest-bdd-users-guide.md
│   ├── terms-of-reference.md
│   ├── users-guide.md
│   └── ...
├── examples/
│   ├── reply_simulation.rs
│   └── reply_simulation/
├── runner/
│   └── start.ts
├── src/
│   ├── lib.rs
│   └── simulator/
│       ├── mod.rs
│       ├── configuration.rs
│       ├── error.rs
│       ├── process.rs
│       ├── protocol/
│       ├── readiness.rs
│       └── tests/
├── tests/
│   ├── features/
│   ├── guide.rs
│   ├── octocrab_compatibility_checkpoint.rs
│   ├── simulator.rs
│   └── ...
├── bun.lock
├── package.json
├── AGENTS.md
├── Cargo.toml
├── LICENSE
├── Makefile
├── README.md
├── clippy.toml
├── codecov.yml
└── rust-toolchain.toml
```

## Path responsibilities

- `.cargo/config.toml`: Configures Cargo defaults for local development,
  including Linux linker and code-generation settings.
- `.github/dependabot.yml`: Configures automated dependency update checks.
- `.github/workflows/ci.yml`: Runs Rentaneko's continuous
  integration checks.
- `.github/workflows/coverage-main.yml`: Publishes coverage from `main`,
  uploading to CodeScene (a missing token is recorded as a notice) and writing
  the ratchet baseline.

- `docs/`: Holds long-lived reference documentation, guides, style rules, and
  design material.
- `docs/adrs/adr-*.md`: Records accepted and proposed Architecture Decision
  Records (ADRs) for substantive design choices.
- `docs/contents.md`: Indexes the documentation set and should be updated when
  documentation files are added, renamed, or removed.
- `docs/users-guide.md`: Explains how to use Rentaneko and its
  public build and test commands.
- `docs/developers-guide.md`: Explains the contributor workflow and local
  tooling used to work on Rentaneko.
- `docs/terms-of-reference.md`: Defines the prototype problem space, users,
  scope, constraints, and open questions.
- `docs/rentaneko-design.md`: Specifies the Rentaneko walking skeleton and its
  boundary with Podbot and Simulacat Core.
- `docs/roadmap.md`: Sequences the prototype work and deferred extensions.
- `docs/rstest-bdd-users-guide.md`: Preserves the upstream `rstest-bdd` v0.5.0
  user guide as local reference material.
- `docs/repository-layout.md`: Documents the repository tree and path
  responsibilities.

- `examples/reply_simulation.rs` checks `vk issue` and `vk reply` on request.
  Modules in `examples/reply_simulation/` build fixtures, run the client, read
  back comments and check results.
- `runner/start.ts` starts the private Bun runner. It binds Core to loopback,
  reports readiness and request events, and handles shutdown.
- `package.json` pins Simulacat Core. Commit `bun.lock` with dependency changes
  so frozen installs use the tested revision.
- `src/simulator/` owns configuration, readiness, errors and child cleanup.
  Its `protocol/` modules decode bounded frames and retain observation history.
  Its `tests/` modules check internal state and process behaviour.
- `src/lib.rs`: Contains the library crate root and exported public API
  surface.

- `tests/`: Holds integration and behavioural tests that exercise public
  behaviour.
- `tests/simulator.rs` exercises the live runner and the scenarios in
  `tests/features/simulator.feature`.
- `tests/guide.rs` checks the documented client example.
- `tests/octocrab_compatibility_checkpoint.rs` checks that Octocrab can use
  the simulator through its public interface.
- `AGENTS.md`: Provides repository-specific working instructions for agents and
  contributors.
- `Cargo.toml`: Defines package metadata, dependencies, lint policy, and Cargo
  configuration.
- `LICENSE`: Records the project licence text.
- `Makefile`: Provides the public build, lint, test, coverage, and
  documentation validation commands.
- `README.md`: Introduces the project and gives the shortest useful
  getting-started path.
- `clippy.toml`: Configures Clippy lint behaviour that is not expressed
  directly in `Cargo.toml`.
- `codecov.yml`: Configures coverage reporting behaviour.
- `rust-toolchain.toml`: Pins the Rust toolchain channel and required
  components.

## Ownership boundaries

- Keep Core startup and protocol event emission in the private Bun runner at
  `runner/start.ts`. It reads the supplied configuration and serves one
  loopback listener.
- Keep configuration ownership, readiness checks, observation history and
  child cleanup in `src/simulator/`. Rust callers interact with the handle
  without managing runner pipes or signals.
- Keep Rust library code under `src/`. Add modules below `src/` when a
  feature grows beyond a small entrypoint or crate root.
- Keep black-box integration tests and externally observable workflow tests
  under `tests/`.
- Keep reusable documentation under `docs/`. Update `docs/contents.md` whenever
  a documentation file is added, renamed, or removed.
- Keep build and validation entrypoints in `Makefile`; prefer adding or
  extending a Make target over documenting an ad hoc command.
- Keep continuous integration workflow changes under `.github/workflows/` and
  dependency-update policy under `.github/dependabot.yml`.
- Do not commit generated build output such as `target/`, coverage artefacts,
  or local editor state.

## Updating this document

Update this document when the repository gains a new top-level directory, a new
long-lived documentation category, a new workflow file, or a changed ownership
boundary that would otherwise make the tree misleading.
