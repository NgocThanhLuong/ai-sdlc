# aisdlc (Rust)

One binary for the ai-sdlc tools. Design: [docs/roadmap.md](../docs/roadmap.md) section 11. No third-party crate except SQLite access (hand-written FFI) and cryptography (`sha2`, `chacha20poly1305`, `argon2`), decision RS1.

## Build and test

Everything runs in a pinned Rust image, so nothing is installed or built on the host:

```
sh dev.sh test                      # unit and CLI tests
sh dev.sh clippy --all-targets -- -D warnings
```

`dev.sh` keeps the cargo cache and `target/` in the Docker volumes `aisdlc-cargo` and `aisdlc-target`. Remove them with `docker volume rm aisdlc-cargo aisdlc-target`.

## Commands (M1 to M4, M6 to M9)

`audit verify|append`, `vault set|list|edit|delete|reveal|scrub`, `guard prompt|tool|git|scan|install-git-hooks`, `run --secret`, `run --sandbox`, `token issue|check`, `secrets check`, `hub status|index|search|stop`, `mcp`, `identity init`, `console`, `kb serve`, the dev tools `env`, `http`, `mock`, `db`, `logs`, `bench`, `research code`, and the worker hub `agents` (`agents serve` and `mcp --connect` for workers in containers). See [ai-sdlc-secrets.md](../docs/design/ai-sdlc-secrets.md) and [docs/tools.md](../docs/tools.md) (MCP tools, hub).

`dev.sh` also mounts the source tree read-only at `/repo` (`AISDLC_REPO`): `tests/mcp_cli.rs` installs the real Python engine into a temporary project from there. Without it those tests skip.

Environment: `AISDLC_HOME` (default `~/.ai-sdlc`), `AISDLC_VAULT_PASSPHRASE` (required on Linux; Windows uses DPAPI, macOS the Keychain), `AISDLC_ACTOR` (name written in the audit log).

`sh vendor.sh` copies all 69 crates into the Docker volume `aisdlc-vendor` and builds again with no network (`--network none`), to prove the project builds from that copy; `sh vendor.sh --export` writes `rust/vendor/` (gitignored, 110 MB). Whether to commit it is the owner's decision.

`sh pg-test.sh` starts a throwaway PostgreSQL 16 container and runs the client test against it (needs `postgres:16-alpine` locally).

TLS is the cargo feature `tls` (on by default). `cargo check --bins --no-default-features --target x86_64-pc-windows-msvc` is how the Windows code is type-checked in the Linux container, because `ring` needs a C compiler for its target. `sh pg-test.sh` now also tests PostgreSQL over TLS with a certificate it generates.
