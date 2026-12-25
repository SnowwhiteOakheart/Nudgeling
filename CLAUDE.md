# CLAUDE.md

All project conventions live in **[AGENTS.md](AGENTS.md)** — it is binding for Claude as well.
Architecture: [ARCHITECTURE.md](ARCHITECTURE.md). Plan and what is open: [ROADMAP.md](ROADMAP.md).

Quick checks (from `daemon/`): `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`,
`cargo test --workspace`. The full list, with Linux and the packaged program, is in AGENTS.md.

Never show anything on the user's desktop to check something: use the examples and `--headless` / `--unattended`.
`demo-push` opens a real test window for a few seconds.
