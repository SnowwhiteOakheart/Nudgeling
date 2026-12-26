# Contributing to Nudgeling

Thank you for helping make Nudgeling better! Everyone participating in this
project agrees to follow our [Code of Conduct](CODE_OF_CONDUCT.md).

If you found a security vulnerability, please **do not** open a public issue.
Follow [SECURITY.md](SECURITY.md) instead.

## Ways to help

You do not need to write Rust to contribute meaningfully:

- **Report bugs** using the [Bug report](.github/ISSUE_TEMPLATE/bug_report.yml) form.
- **Test open areas** listed in [ROADMAP.md](ROADMAP.md), such as AMD/Intel Vulkan graphics, Linux X11/Wayland sessions, real cameras and updates, or the ten supported languages.
- **Share accessibility feedback** via the [Accessibility barrier](.github/ISSUE_TEMPLATE/accessibility.yml) form (see [ACCESSIBILITY.md](ACCESSIBILITY.md)).
- **Suggest improvements** using the [Feature request](.github/ISSUE_TEMPLATE/feature_request.yml) form.
- **Create figures or content packs** — see [docs/FIGURES.md](docs/FIGURES.md) and [docs/PACKS.md](docs/PACKS.md).
- **Improve documentation** or submit code pull requests.

## Architecture and golden rules

Before making structural changes, read [ARCHITECTURE.md](ARCHITECTURE.md) and
the binding contributor conventions in [AGENTS.md](AGENTS.md). The core rules
are:

1. **Three-process boundary.** AI, audio, vision, memory, tools, and OS window
   control live in `nudgeling-daemon`. The overlay (`nudgeling-stage` and its
   rendering/UI crates) runs in its own process, only renders/animates/reports
   input, runs no models, and never touches other windows. `nudgeling-setup` is
   a separate process that only prepares files for the daemon.
2. **Rust only.** Edition 2024, MSRV 1.95. No Python, game engine, or web view
   in the runtime, build steps, or tooling scripts.
3. **Protocol contract.** Changes to `nudgeling-protocol` message shapes must
   include updated golden tests (`tests/golden.rs`), a matching change in
   `nudgeling-stage` in the same change set, and a `PROTOCOL_VERSION` bump when
   not purely additive.
4. **Graceful degradation.** On missing platform support, return
   `DesktopError::Unsupported` and expose it through `Capabilities` instead of
   panicking or crashing.
5. **Respect the user's desktop in tests.** Never touch real user windows in
   tests or demos (use `MockDesktop` or the daemon-owned `TestWindow`). Run
   stages with `--headless` and the packaged app with `--unattended` using
   dedicated ports and data directories.
6. **Security tiers.** Every new tool must declare a risk tier (`safe`,
   `confirm`, or `forbidden`; see [ARCHITECTURE.md](ARCHITECTURE.md) §9). New
   capabilities that act on the system default to `confirm`.

## Getting started and verification

You need Rust 1.95 or newer. On Linux, you also need a C compiler and the ALSA
development headers.

Run the standard verification checks from `daemon/`:

```powershell
cd daemon
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo clippy -p nudgeling-desktop -p nudgeling-protocol --target x86_64-unknown-linux-gnu --all-targets -- -D warnings
```

To build user-facing packages from the repository root:

- **Windows:** `.\package.ps1`
- **Linux:** `./package-linux.sh`

Please report honestly in your pull request which checks you could not run (for
example, platform-specific tests on another OS).

## Pull request guidelines

- Keep pull requests focused on one logical change.
- Use conventional commit messages (e.g., `feat(stage): ...`, `fix(daemon): ...`, `docs: ...`).
- Follow the Rust and stage conventions in [AGENTS.md](AGENTS.md):
  - No `unwrap()`/`expect()` outside tests; `todo!()` and `unimplemented!()` are denied.
  - Use `thiserror` in library crates and `anyhow` only in application code.
  - Every public item needs a doc comment, and every `unsafe` block needs a `// SAFETY:` comment.
  - Keep platform-specific code inside `#[cfg(...)]` modules.
- **Changelog entries:** If your change is noticeable to users, add one
  plain-language line (no Markdown, no file or function names, ending with a
  period) under `## [Unreleased]` in **both** [CHANGELOG.md](CHANGELOG.md) and
  [docs/CHANGELOG.de.md](docs/CHANGELOG.de.md). Refactoring, tests, and
  documentation changes do not get changelog entries.
- **Dependencies and licenses:** Add new crates to `[workspace.dependencies]`
  first and explain heavy dependencies in the PR description. Any new license
  must allow use by an MIT-licensed program (checked against the allowlist in
  `nudgeling-setup/examples/licences.rs`).

## Licensing

By contributing code to this repository, you agree that your contributions will
be licensed under the [MIT License](LICENSE). The five bundled figures in
[avatars/README.md](avatars/README.md) are licensed separately under CC BY-NC-ND 4.0.
