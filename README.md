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

## Voice

The daemon runs llama.cpp (`llama-server`) and CrispASR (speech in and out) as local child
processes — no cloud, no Python. On first start it writes `%LOCALAPPDATA%\Nudgeling\voice.toml`;
fill in the model paths (LLM GGUF + optional `mmproj`, Qwen3-TTS model + tokenizer, whisper model).
If OtakuSoul is installed, the runtime paths are detected automatically.

Check the setup without a microphone (plays audio on your speakers):

```powershell
cargo run -p nudgeling-daemon -- voice-test --roundtrip --say "Hallo, wie geht es dir?"
```

In the interactive daemon, `say <text>` talks to the buddy; with `microphone = true` you can just
speak. Without a headset set `barge_in = false` so the buddy does not hear itself.

## Credits

* Stream decoding (`nudgeling-brain::sse`) is ported from [OtakuSoul](https://github.com/SnowwhiteOakheart/OtakuSoul)
  by the same author and relicensed under MIT for this project.
* godot-vrm and the MToon shader by V-Sekai (MIT), animations by Quaternius (CC0).

## License

[MIT](LICENSE)
