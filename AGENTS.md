# AGENTS.md — binding conventions for all contributors and AI agents

This file is canonical. `CLAUDE.md` only points here. Read [ARCHITECTURE.md](ARCHITECTURE.md)
before changing anything structural.

## Golden rules

1. **Process boundary is sacred.** AI, audio, vision, memory, tools and OS window control live
   in `daemon/` (Rust). `stage/` (Godot) only renders, animates and reports input. Never add
   OS window manipulation or model inference to GDScript, never add rendering to Rust.
2. **No Python.** Not in the runtime, not in build steps, not in tooling scripts.
3. **The protocol is a contract.** Any change to `nudgeling-protocol` message shapes requires:
   updated golden tests (`tests/golden.rs`), a matching change in `stage/scripts/` in the same
   change set, and a `PROTOCOL_VERSION` bump if it is not purely additive.
4. **Never crash on missing platform support.** Return `DesktopError::Unsupported` and expose
   it via `Capabilities`; the daemon must degrade gracefully.
5. **Never touch the user's windows in tests or demos.** Use `MockDesktop` or the
   daemon-owned `TestWindow`.
6. **Security tiers apply to every new tool** (see ARCHITECTURE.md §9). New capabilities that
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

Stage (Godot 4.8 stable):

```powershell
godot --headless --path stage --import
godot --headless --path stage --script res://tools/behaviour_test.gd
godot --headless --path stage --check-only --script res://scripts/<file>.gd
# Pictures of every page of the menu, drawn outside the screen:
godot --path stage --position -9000,-9000 --resolution 64x64 --script res://tools/menu_shots.gd -- --out=C:/some/folder
# Pictures of gestures, off screen as well; options in the head of the file
godot --path stage --position -9000,-9000 --resolution 64x64 --fixed-fps 60 --script res://tools/gesture_shots.gd -- --out=C:/some/folder
```

The packaged program (after `package.ps1`), without anything on the desktop:

```powershell
.\test-package.ps1        # start, second start, "Beenden"; own port and data directory
```

Tests must not disturb the user: start stages with `--headless` and `Nudgeling.exe` with `--unattended` (no figure, no
message box), always with a port and data directory of their own. Captures need a visible figure: say so before.

Report honestly which of these you could not run.

## Rust conventions

* Edition 2024, MSRV 1.89, workspace lints in `daemon/Cargo.toml` (warnings are errors in CI).
* Errors: `thiserror` enums in library crates (`nudgeling-*` except the binary), `anyhow` only in
  `nudgeling-daemon` application code (`app.rs`, `main.rs`, `ipc.rs`). Never `unwrap()`/`expect()`
  outside tests; `todo!()`/`unimplemented!()` are denied.
* Every public item has a doc comment; every `unsafe` block has a `// SAFETY:` comment
  explaining why the invariants hold. Keep `unsafe` inside `nudgeling-desktop` platform modules.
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
* Tests: unit tests next to the code, cross-crate/IPC tests in `crates/*/tests/`. New message
  variants need a golden test; new adapters need at least a no-panic test.
* Dependencies: add to `[workspace.dependencies]` first; prefer small, maintained crates;
  justify heavy ones (e.g. `reqwest`, `ort`) in the PR description.
* Naming: crates `nudgeling-*`; modules snake_case; protocol JSON is `snake_case`.

## GDScript conventions (Godot 4.8+)

* Static typing everywhere: typed vars, params, returns, loop variables
  (`for x: int in ...`), typed arrays. Project warnings for untyped code are enabled.
* One `class_name` per reusable script; scene-root scripts may stay anonymous.
* Tabs for indentation, `snake_case` functions/vars, `PascalCase` classes, `UPPER_CASE`
  consts, private members prefixed with `_`.
* Order inside a script: `class_name`/`extends`, doc comment (`##`), signals, enums,
  consts, `@export`s, public vars, private vars, `@onready`, lifecycle callbacks, public
  methods, private methods.
* Avatar-specific code only in `AvatarRig` subclasses (`scripts/avatar/`). Controllers talk
  to the `AvatarRig` interface only.
* IPC: all outgoing integer fields must be `int(...)` (Godot JSON parses numbers as float).
  Dispatch on the `type` string in `main_stage.gd`; unknown types → `push_warning`, never crash.
* No blocking calls in `_process`; heavy work in threads or the daemon.
* Keep `.tscn` files minimal and hand-editable; build procedural content in code.

## Repository layout

```
ARCHITECTURE.md  ROADMAP.md  AGENTS.md  CLAUDE.md  README.md
daemon/                     Rust workspace
  crates/nudgeling-protocol/    wire contract (+ tests/golden.rs)
  crates/nudgeling-desktop/     DesktopAdapter + platform backends
  crates/nudgeling-brain/       LLM routing, memory, mood
  crates/nudgeling-daemon/      binaries (`nudgeling` for users, `nudgeling-daemon`) + orchestration (+ tests/ipc_roundtrip.rs)
package.ps1                 builds dist/Nudgeling, the program for users
test-package.ps1            checks it, invisibly
stage/                      Godot 4 project
  scenes/MainStage.tscn
  scripts/                  ipc_client, avatar_controller, window_interaction_rig, click_through, …
  scripts/ui/               menu, speech bubble, their look (`UiStyle`)
  scripts/avatar/           AvatarRig + implementations, IK modifier
  avatars/                  user-supplied models (not committed)
```

## Commits

Conventional style (`feat(desktop): …`, `fix(stage): …`), one logical change per commit,
tests and docs updated in the same commit.
