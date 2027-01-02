# AGENTS.md — binding conventions for all contributors and AI agents

This file is canonical. `CLAUDE.md` only points here. Read [ARCHITECTURE.md](ARCHITECTURE.md)
before changing anything structural.

## Golden rules

1. **Process boundary is sacred.** AI, audio, vision, memory, tools and OS window control live
   in the daemon. The stage (`nudgeling-stage` and the crates it uses) only renders, animates and reports input,
   in a process of its own. It never touches windows other than its own and runs no models.
   `nudgeling-setup` is a third process that only prepares files for the daemon.
2. **Rust only.** No Python, no engine, no web view: not in the runtime, not in build steps, not in tooling scripts.
   The one exception is the surface of the phone app (`mobile/`): Kotlin, later Swift, with their build tools. Figure,
   behaviour and rules stay in Rust there too.
3. **The protocol is a contract.** Any change to `nudgeling-protocol` message shapes requires:
   updated golden tests (`tests/golden.rs`), a matching change in `nudgeling-stage` in the same
   change set, and a `PROTOCOL_VERSION` bump if it is not purely additive.
4. **Never crash on missing platform support.** Return `DesktopError::Unsupported` and expose
   it via `Capabilities`; the daemon must degrade gracefully.
5. **Never touch the user's windows in tests or demos.** Use `MockDesktop` or the
   daemon-owned `TestWindow`.
6. **The user's devices are guests.** A phone talks to the daemon only through `nudgeling-link`: no console, no paths, no windows, no
   consent. The WebSocket of the stage stays on loopback. Tests bind to 127.0.0.1 only: 0.0.0.0 lets the firewall ask the user.
7. **Security tiers apply to every new tool** (see ARCHITECTURE.md §9). New capabilities that
   act on the system default to `confirm`.

## Verification before you call something done

```powershell
cd daemon
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo clippy -p nudgeling-desktop -p nudgeling-protocol --target x86_64-unknown-linux-gnu --all-targets -- -D warnings
# On Linux/WSL also the whole workspace. Under WSLg the X11 test needs its own /tmp/.X11-unix:
#   unshare -Urm bash -c 'mount -t tmpfs tmpfs /tmp/.X11-unix && chmod 1777 /tmp/.X11-unix && cargo test --workspace'
cargo run -p nudgeling-daemon -- demo-push            # Windows: real window, own test window
```

What the user would see, without a window (see the head of each file):

```powershell
cargo run --release -p nudgeling-stage --example shots -- C:/some/folder idle walk talk menu sit push wave
cargo run --release -p nudgeling-render --example shot -- <model.glb> <out.png>       # one figure, close up
cargo run -p nudgeling-figure --example inspect -- <model.glb>                        # what the loader found
# The real window, beyond the edge of the desktop:
cargo run -p nudgeling-stage -- --monitor=-20000,0,1920,1080
```

The packaged program (after `package.ps1`), without anything on the desktop:

```powershell
.\test-package.ps1        # start, second start, backup, visitor, "Beenden"; own port and data directory
```
```powershell
.\film\studio.ps1 film    # the long film and the shorts, on a virtual screen (film/README.md)
.\test-setup.ps1          # after `package.ps1 -Setup`: install, start, remove; own folders and registry entry
```
```powershell
.\package-msix.ps1        # the package for the Microsoft Store, into dist/msix; does not touch dist/Nudgeling
.\test-msix.ps1           # checks it, and runs it invisibly inside a package that is registered for a moment (needs the developer mode)
```
```powershell
cargo run -p nudgeling-setup --example blink               # a real window that flashes in the taskbar, for a test by hand
cargo run -p nudgeling-setup --example pages -- <folder>   # every page of the assistant as a picture (from daemon/)
cargo run -p nudgeling-stage-ui --example pages -- <folder>  # the settings pages, whole and in both languages; both sets are the pictures of the website (docs/site/guide, as WebP)
```

Tests must not disturb the user, neither with windows nor with an icon beside the clock or a shortcut taken from them: start stages with `--headless` and `Nudgeling.exe` with `--unattended` (no figure, no
message box, no icon), always with a port and data directory of their own. Look at pictures from the examples above instead of
showing something on the desktop.

**Before you build the program** (`package.ps1` or anything else that writes to `dist/Nudgeling`), check whether Nudgeling is running
from there (`Get-Process Nudgeling, nudgeling-stage`). If it is, you may end it **without asking**, and start `dist\Nudgeling\Nudgeling.exe`
again after the build, also if the build failed. If it was not running, do not start it. This is the user's standing permission; it
covers only Nudgeling itself, no other program.

**Keep `daemon/target` from growing unbounded.** Cargo never deletes stale build hashes or old incremental sessions on its own, and
Windows `.pdb` files add up quickly across many commits. Do not leave temporary logs or review folders in `daemon/target`, and run
`cargo clean` in `daemon/` regularly (for example whenever `daemon/target` grows past ~30 GB, or after a longer series of
`Cargo.toml`/`Cargo.lock` changes). If release/package caches should stay warm during active work, `cargo clean --profile dev` clears
the largest part without touching `release` or `package`.

Report honestly which of these you could not run.

## Rust conventions

* Edition 2024, MSRV 1.95, workspace lints in `daemon/Cargo.toml` (warnings are errors in the checks above; there is no CI).
* Errors: `thiserror` enums in library crates (`nudgeling-*` except the binary), `anyhow` only in
  application code (`app.rs`, `main.rs`, `ipc.rs` of the daemon, `app/` of the stage). Never `unwrap()`/`expect()`
  outside tests; `todo!()`/`unimplemented!()` are denied.
* Every public item has a doc comment; every `unsafe` block has a `// SAFETY:` comment
  explaining why the invariants hold. Keep `unsafe` inside `nudgeling-desktop` platform modules
  and `app/platform.rs` of the stage, and in the bridges of `nudgeling-mobile` (`android.rs`, `ios.rs`).
  `daemon/vendor/` is code of others, copied unchanged and with its own `unsafe`: do not edit it, see the `NUDGELING.md` beside it.
* Platform code lives in `#[cfg(...)]` modules (`windows/`, `linux/`, `macos/`), never as
  scattered `cfg` attributes inside shared logic.
* Async: `tokio`. Blocking work (SQLite, model loading, file IO) goes through
  `spawn_blocking`. `DesktopAdapter` calls must stay non-blocking (≤ 1 ms, no waiting on
  foreign message queues — e.g. `SWP_ASYNCWINDOWPOS`).
* Time-based animation logic must depend on elapsed time, not tick counts.
* Shared state: prefer message passing (`broadcast`/`mpsc`) over locks; short `std::sync::Mutex`
  sections are fine, never hold a lock across `.await`. Recover poisoned mutexes with
  `PoisonError::into_inner` where the data stays valid.
* Logging: `tracing` with structured fields (`tracing::info!(action_id, ?reason, "…")`);
  never log API keys, raw audio, images or full user transcripts at `info` level.
* The user's data: whatever lets the user delete something calls `Backups::forget`, or it lives on in the backups (an alarm only if it has
  words of the user). A new table with
  data that is only kept for a while is left out in `SqliteMemoryStore::back_up`.
* HTTP clients for servers on this machine get `no_proxy()`; those for others keep the proxy of the environment.
* Files of the user (figures, content folders, archives) may be broken: refuse them with an error, no index or range from them unchecked.
* Audio streams end when the device changes: open them through `keep_open` (`nudgeling-voice::audio`).
* Tests: unit tests next to the code, cross-crate/IPC tests in `crates/*/tests/`. New message
  variants need a golden test; new adapters need at least a no-panic test.
* Licences: `package.ps1` collects them and fails at one that is not on the list in
  `nudgeling-setup/examples/licences.rs`; extend it only for licences that allow MIT programs to use the part.
* Dependencies: add to `[workspace.dependencies]` first; prefer small, maintained crates;
  justify heavy ones (e.g. `reqwest`, `ort`) in the PR description.
* Naming: crates `nudgeling-*`; modules snake_case; protocol JSON is `snake_case`.

## Stage conventions

* Behaviour (`nudgeling-stage` outside of `app/`) knows neither window nor graphics card, so that tests can play it.
* It moves the figure through the `Rig` trait only. Everything about bones, clips and springs stays in
  `nudgeling-figure`, everything about the card in `nudgeling-render`, the menu in `nudgeling-stage-ui`.
* Units: metres in the figure and the world, physical desktop pixels in the behaviour, egui points only in the UI.
* No blocking calls in the drawing loop; figures are read on a thread.
* Unknown messages of the daemon are a warning, never a crash.

## Changelog

Every change a user can notice gets an entry in the same commit, in [CHANGELOG.md](CHANGELOG.md) **and** in
[docs/CHANGELOG.de.md](docs/CHANGELOG.de.md), both below `## [Unreleased]`. The about page of the menu shows these files and the texts of
releases will be made from them, so:

* one line per entry, however long, in plain words for users: no Markdown, no names of files or functions, a full stop at the end;
* below one of the headings `### Added`, `### Changed`, `### Removed`, `### Fixed`, `### Security`, the same in both files;
* refactoring, tests and documents get none.

A new version: `version` in `daemon/Cargo.toml`, and `## [Unreleased]` becomes `## [x.y.z] - YYYY-MM-DD` with a new empty `## [Unreleased]`
above it. Tests in `nudgeling-stage-ui/src/changes.rs` compare version, both files and their form. Do this only when the user asks for it.

The installer (`package.ps1 -Setup`) is only built for a release that goes to GitHub, never with an ordinary build. The release gets both files,
`Nudgeling-Setup.exe` and `Nudgeling-Setup.zip`; website and README link to the ZIP.

## Repository layout

```
ARCHITECTURE.md  ROADMAP.md  AGENTS.md  CLAUDE.md  README.md  CHANGELOG.md
daemon/                     Rust workspace
  crates/nudgeling-protocol/    wire contract (+ tests/golden.rs)
  crates/nudgeling-games/       rules of the board games
  crates/nudgeling-link/        the encrypted connection between the computer and the user's phone
  crates/nudgeling-desktop/     DesktopAdapter + platform backends, icon beside the clock, autostart
  crates/nudgeling-brain/       LLM routing, memory, mood, companion (needs, bond, words)
  crates/nudgeling-voice/       microphone, speaker, speech detection, lip-sync, beat
  crates/nudgeling-figure/      loads GLB/VRM, skeleton, clips, IK, springs, ragdoll, gestures
  crates/nudgeling-render/      draws figure and props (wgpu)
  crates/nudgeling-stage-ui/    menu, speech bubble, games (egui)
  crates/nudgeling-stage/       the stage: behaviour, connection, window (`app/`)
  crates/nudgeling-mobile/      the figure on a phone: the stage in a room, bridges to Kotlin and Swift (trial)
  crates/nudgeling-daemon/      binaries (`nudgeling` for users, `nudgeling-daemon`) + orchestration (+ tests/ipc_roundtrip.rs)
  crates/nudgeling-setup/       setup assistant and installer (+ tests/window.rs)
  crates/nudgeling-studio/      plays stories on a virtual screen, for the films (only for us, not in the program)
mobile/android/             the Android app around it (trial, mobile/README.md)
daemon/assets/              program icon and how it is made
package.ps1                 builds dist/Nudgeling, the program for users; with -Setup its installer too, as EXE and ZIP
package-linux.sh            the same for Linux, as an archive; files for it in packaging/linux/
test-package.ps1            checks it, invisibly
test-setup.ps1              checks the installer, invisibly
package-msix.ps1            builds the package for the Microsoft Store; manifest, texts and identity in packaging/windows/
test-msix.ps1               checks it, invisibly; `-Wack` (the certification kit) opens windows and is only for the user
editor/                     tool for character and values of the figures, and a look into the database (editor/LIESMICH.md); own workspace, not packaged
film/                       makes the films and shorts, their subtitles and the clips (film/README.md)
avatars/                    figures that are part of the program; own ones are not committed
docs/CHANGELOG.de.md        the changelog in German, for the about page
docs/FEATURES.md            what the program can do, with clips
docs/FIGURES.md             how to make a figure in Blender
docs/PACKS.md               how to make a content folder
docs/store/                 the submission to the Microsoft Store: texts of its page, answers, reasons, steps, risks
docs/privacy.html, docs/report.html  privacy policy and how to report an answer, also in docs/de/. The Store and the menu link to them:
                            when the program stores or sends something else, change them in the same commit
docs/images/                pictures of the README, made with the example `shots`; menu, settings and size-* come from `film/`
docs/videos/                the demo video and clips of the running program, made with `film/`
docs/index.html, docs/de/    the website (GitHub Pages from `docs/`) in English and German; change both. Its parts: docs/site/
```

## Commits

Conventional style (`feat(desktop): …`, `fix(stage): …`), one logical change per commit,
tests and docs updated in the same commit.
