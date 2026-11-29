# Nudgeling

A local, open-source 3D AI companion that lives on your desktop — it talks, remembers,
has moods, and can physically **push and pull your real windows** around.

* `daemon/` — Rust companion daemon (AI, memory, mood, OS window control, IPC server)
* `stage/` — Godot 4 transparent overlay (avatar rendering, animation, IK, click-through)

See [ARCHITECTURE.md](ARCHITECTURE.md), [ROADMAP.md](ROADMAP.md) and [AGENTS.md](AGENTS.md).

## Quick start (Windows)

```powershell
cd daemon
cargo test --workspace
cargo run -p nudgeling-daemon -- demo-push            # moves a daemon-owned test window
```

With the avatar:

```powershell
cargo run -p nudgeling-daemon -- demo-push --wait-stage 20
```

…then start the stage in a second terminal:

```powershell
godot --path stage
```

Interactive daemon (console commands: `help`, `windows`, `push right 400 <title>`, `expr happy`, `mood`):

```powershell
cargo run -p nudgeling-daemon
```

Right-click the avatar to open the chat input; `/push right 300 Editor` runs a console command.

## License

MIT OR Apache-2.0
