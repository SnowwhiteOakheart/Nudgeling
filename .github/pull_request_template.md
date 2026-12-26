## Summary

<!-- Briefly describe what this pull request changes and why. -->

## Type of change

- [ ] Bug fix
- [ ] New feature
- [ ] Accessibility improvement
- [ ] Documentation
- [ ] Refactoring / tests

## Related issues

<!-- e.g., Fixes #123 -->

## Checklist

Please check what applies (see [CONTRIBUTING.md](../CONTRIBUTING.md) and [AGENTS.md](../AGENTS.md)):

- [ ] `cargo fmt --all --check` passes (run in `daemon/`)
- [ ] `cargo clippy --workspace --all-targets -- -D warnings` passes
- [ ] `cargo test --workspace` passes
- [ ] `cargo clippy -p nudgeling-desktop -p nudgeling-protocol --target x86_64-unknown-linux-gnu --all-targets -- -D warnings` passes
- [ ] If `nudgeling-protocol` changed: golden tests (`tests/golden.rs`) and `nudgeling-stage` are updated (and `PROTOCOL_VERSION` bumped if not purely additive)
- [ ] If user-visible behavior changed: one plain-language line added under `## [Unreleased]` in **both** `CHANGELOG.md` and `docs/CHANGELOG.de.md`
- [ ] Tests and demos do not disturb the user's windows (`MockDesktop`, `TestWindow`, `--headless`, `--unattended`)
- [ ] Any new dependencies are MIT-compatible

<!-- Note honestly if you could not run a check above (e.g., on another OS). -->

## Screenshots or recordings (if applicable)

<!-- For visual or UI changes, attach screenshots (for example from the `shots` or `pages` examples). -->
