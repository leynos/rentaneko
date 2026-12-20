# Rentaneko

[![Ask DeepWiki](https://deepwiki.com/badge.svg)](
https://deepwiki.com/leynos/rentaneko)

Rentaneko starts a private Simulacat Core server for Rust integration tests.
Seed GitHub conversations, point a client at the loopback URL and inspect
redacted request observations when the server shuts down.

Run `bun install --frozen-lockfile`, then
`cargo test --test simulator -- --ignored` for the live process tests. The
[user guide](docs/users-guide.md#start-a-private-github-simulation) also
describes how to exercise an external `vk reply` binary.

## Documentation

- [Documentation contents](docs/contents.md)
- [User guide](docs/users-guide.md)
- [Migration to v0.2.0](docs/v0-2-0-migration-guide.md)
- [Developer guide](docs/developers-guide.md)
