# Migration guide: v0.1.0 to v0.2.0

## Who should read this

This guide covers the planned minor release for Rust callers of the prototype.
The placeholder `rentaneko::greet()` function has been removed. The library now
owns a local GitHub simulator for client tests.

## Impact at a glance

| Obligation         | Change                                                                 |
| ------------------ | ---------------------------------------------------------------------- |
| Required if called | Remove calls to the obsolete greeting.                                 |
| Optional           | Install Bun and the locked simulator dependency to run live tests.     |
| Recommended        | Check explicit shutdown and observation loss before counting requests. |

## 1. Remove the greeting

Remove imports of `rentaneko::greet` and any tests of its placeholder output.
There is no replacement greeting.

## 2. Start a simulator for client tests

Install Bun 1.3.12 or newer and run `bun install --frozen-lockfile`. Follow the
[executable example](users-guide.md#start-a-private-github-simulation).
Pass a `SimulatorConfig` to `Simulator::start` and point the client at the
returned handle's base URI. Handle `SimulatorError` at the test boundary. Bun
1.3.12 fixes a pipe flush race that could drop the final request event when the
runner exited.

## 3. Check the completed history

Call `shutdown().await` to drain the runner. The resulting
`ObservationSnapshot` holds redacted `RequestObservation` records. Check `lost`
before relying on exact request counts.

## What does not need to change

The default Rust test suite remains independent of Bun and GitHub credentials.
The live simulator needs only synthetic credentials.

## Migration checklist

- [ ] Remove any greeting calls.
- [ ] Install the locked Bun dependencies for live tests.
- [ ] Run `make test-live` and check the example's shutdown result.

## Common errors and fixes

| Diagnostic                                              | Fix                                                                             |
| ------------------------------------------------------- | ------------------------------------------------------------------------------- |
| `cannot find function \`greet\` in crate \`rentaneko\`` | Remove the greeting call.                                                       |
| `runner exited unsuccessfully`                          | Check the Bun installation and runner environment before trusting observations. |
