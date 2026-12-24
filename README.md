# Nudgeling

A local, open-source 3D AI companion that lives on your desktop — it talks, remembers,
has moods, and can physically **push and pull your real windows** around.

Everything is Rust, without a game engine, in two processes:

* the **daemon** (AI, memory, mood, OS window control, IPC server)
* the **stage**, a transparent overlay (figure, animation, IK, menu), drawn with [wgpu](https://wgpu.rs) and
  [egui](https://github.com/emilk/egui)

Figures are GLB files, for example from Blender: [docs/FIGURES.md](docs/FIGURES.md). VRM files work as well.

See [ARCHITECTURE.md](ARCHITECTURE.md), [ROADMAP.md](ROADMAP.md) and [AGENTS.md](AGENTS.md).

## The program (Windows)

```powershell
.\package.ps1     # needs cargo
```

builds `dist\Nudgeling`, a folder that runs without this repository. `Nudgeling.exe` starts figure and daemon together
without a terminal; right-click the figure and choose "Beenden" (twice) to end both and the model servers. Its log is
`%LOCALAPPDATA%\Nudgeling\logs\nudgeling.log`. Mira Falk, Jonas Berg and Thorin Eisenbart are packed as figures; your
own ones in the data directory are found as before.

It also builds `dist\Nudgeling-Setup.exe`, one file to give to others. It installs for the current user only (no
administrator needed) and then opens the setup assistant, which asks

* what it thinks with: Gemma 4 12B (two sizes), Qwen3.5 4B, a provider on the internet with your own key, or nothing.
  What suits the memory of the graphics card is recommended;
* large or small voice, or none, and whether it listens;
* figure, language and what it may do and notice.

Only after the summary, with sources, sizes and licences, does it download. Every file is checked against a fixed
checksum, and an interrupted download goes on where it stopped. Without an NVIDIA card (driver 580 or later) the models
run through Vulkan, which is little tested. "Nudgeling einrichten" in the start menu opens the assistant again, for
example for another model; the old `voice.toml` is kept beside the new one. Windows' list of programs removes Nudgeling;
memories, settings and figures stay, the models if you want.

`THIRD-PARTY.txt` in the folder holds the licences of all parts; it is collected anew each time.

The installer is not signed, so Windows warns about an unknown publisher.

## Quick start for development (Windows)

```powershell
cd daemon
cargo test --workspace
cargo run -p nudgeling-daemon -- demo-push            # moves a daemon-owned test window
```

With the avatar:

```powershell
cargo run -p nudgeling-daemon -- demo-push --wait-stage 20
cargo run -p nudgeling-daemon -- demo-sit                       # sits on a daemon-owned test window
cargo run -p nudgeling-daemon -- demo-sit --down rope           # and abseils from it (or jump, climb)
```

…then start the stage in a second terminal:

```powershell
cargo run --release -p nudgeling-stage
```

The avatar uses all monitors; add `-- --screen=0` to keep it on one.

Interactive daemon (console commands: `help`, `windows`, `push right 400 <title>`, `expr happy`, `mood`,
`bond`, `memories`, `forget 12`, `gesture wave`, `peek`, `icon`, `alarm 25 Tee`, `alarm daily 7:30`, `pomodoro start`):

```powershell
cargo build -p nudgeling-stage                                  # the daemon looks for it beside itself
cargo run -p nudgeling-daemon                                   # starts the stage too
cargo run -p nudgeling-daemon -- run --no-stage                 # without; start it yourself
```

A stage that crashes comes back; closing it ends the daemon as well.

Ask it to move: "Heb deinen rechten Arm", "Dreh dich im Kreis", "Spring auf das nächste Fenster" or "Come here". It
mostly does, but it has a will of its own; ask again and it gives in.

Right-click the avatar for the menu: type to it (`/push right 300 Editor` runs a console command), give it a snack,
play hide and seek or let it dance. "Einstellungen" has four pages (menu in German or English, see **System**):

* **Figur:** which one, the language it speaks and understands (German, English, French, Spanish, Italian, Portuguese,
  Russian, Chinese, Japanese, Korean), its size, ragdoll falls. Your own `.glb` and `.vrm` files go into the folder that "Eigene Figuren
  hinzufügen …" opens.
* **Verhalten:** nudging windows, quiet hours, what it remembers of your talks, to read and to delete, and whether it may
  store the titles of your windows and tell the language model (off until you agree).
* **Stimme:** volume, microphone, answering only to its name, interrupting it.
* **System:** the language of the menu and of the questions it asks (the figure has its own), the leaner renderer and
  the data directory.

The first page also has hide and seek and tic-tac-toe. By voice or text it plays rock-paper-scissors ("Schere, Stein, Papier, ich nehme Stein") and lets you guess its
number ("Denk dir eine Zahl aus"). It tosses a coin ("Kopf oder Zahl?") and rolls up to six dice ("Wirf zwei Würfel").

Wiggle the pointer over the avatar (or click its head) to pet it, drag it to carry it around. It
greets you, suggests breaks, rings your alarms and has a life of its own; pick its nature with
`run --temperament <curious|lazy|playful|cuddly|shy>`. For this it checks only *whether* there was
keyboard or mouse input, never what; everything stays in the local database.

## Voice

The daemon runs llama.cpp (`llama-server`) and CrispASR (speech in and out) as local child
processes — no cloud, no Python. The setup assistant above fills in everything:
`cargo run --release -p nudgeling-setup`. By hand: on first start the daemon writes `%LOCALAPPDATA%\Nudgeling\voice.toml`;
fill in the model paths (LLM GGUF + optional `mmproj`, Qwen3-TTS model + tokenizer, whisper model).
If OtakuSoul is installed, the runtime paths are detected automatically. With a Vulkan build, `card = 1` in `[llm]`,
`[tts]` and `[stt]` picks the graphics card (`llama-server --list-devices` counts them); without it the build decides.

None of this is required. Without a language model (`enabled = false` under `[llm]`, or nothing configured) the buddy still
lives, plays and obeys fixed phrases, typed or spoken: "Timer 10 Minuten", "Setz dich", "Lies ein Buch",
"Spiel Schere, Stein, Papier mit mir", "Wirf eine Münze". It also gets the gist of other wordings ("Ich bräuchte mal eine
kurze Pause"), in all its languages, asks a small question now and then and remembers your name, birthday and favourites
("Ich heiße Kim", "Was weißt du über mich?", "Vergiss alles über mich"). It keeps a list of tasks: "Setz Müll rausbringen auf die
Liste", "Der Müll ist erledigt". Without a voice it writes into its speech bubble.

With an `mmproj` the buddy can look at a window ("Was steht in dem Fenster?") and on Windows through the webcam ("Was
halte ich hier hoch?"). Each time it asks first, takes one picture and does not store it.

Without enough free VRAM a remote model can step in. This is off by default; if you turn it on, the conversation
and what the buddy remembers go to that provider (pictures never do):

```toml
[remote]
policy = "prefer_local"              # local_only (default), prefer_local, prefer_remote, fastest, cheapest
patience_secs = 15                   # a model that takes longer to begin is skipped
url = "https://api.openai.com/v1"    # any OpenAI-compatible API, with version
model = "<model name>"

[[remote.more]]                      # as many as you like
api = "anthropic"                    # openai (default), anthropic, gemini; the last two need no url
model = "claude-opus-5-6"
effort = "low"                       # how long it thinks; "none" for older models without this setting
price_in = 4.0                       # dollars per million tokens, only for "cheapest"
price_out = 20.0
```

The key goes into the system's password store (it asks for it without showing it), or into the environment
variable `NUDGELING_API_KEY`:

```powershell
cargo run -p nudgeling-daemon -- set-key                            # for the model under [remote]
```
```powershell
cargo run -p nudgeling-daemon -- set-key --host api.anthropic.com   # for one under [[remote.more]]
```

By default the buddy finds what it knows about you by words. With a small embedding model (any GGUF that
`llama-server --embedding` loads, e.g. Qwen3-Embedding-0.6B) it also finds what means the same; it runs on the
processor:

```toml
[embedding]
model = "C:/models/Qwen3-Embedding-0.6B-Q8_0.gguf"
min_similarity = 0.5                 # from which on a memory is related; depends on the model
```

Programs it may start for you go into `apps.toml` in the same folder (name, full path, fixed arguments).
It asks with a yes and a no button in the speech bubble every time; `audit` in the console lists what it did.

Check the setup without a microphone (plays audio on your speakers):

```powershell
cargo run -p nudgeling-daemon -- voice-test --roundtrip --say "Hallo, wie geht es dir?"  # --mute: no sound
```

In the interactive daemon, `say <text>` talks to the buddy; with `microphone = true` you can just
speak. Without a headset switch off "Unterbrechen erlauben" in the menu so the buddy does not hear itself.
With "Nur auf Namen hören" it only answers after it is called by its name, and for 30 seconds after it spoke
without it. The names are `wake_words = ["Mia", "Kiko"]` in `voice.toml` (any name works), otherwise the one of
the persona. `barge_in` and `wake_words` there only decide how these two switches start out: once you have changed a
setting in the menu, the menu counts.

### Plugins

A plugin gives the buddy one more thing it can do. It is a folder in `%LOCALAPPDATA%\Nudgeling\plugins` with a program
of any language and a `plugin.toml`:

```toml
title = "Wetter"                                             # shown to you
description = "Tells today's weather for a city."            # tells the model when to use it
program = "wetter.exe"                                       # in this folder or an absolute path; no scripts
# args = ["--short"]
# timeout_secs = 10

[parameters.city]
type = "string"                                              # string, number or boolean
description = "Name of the city"
# optional = true
```

It gets `{"city":"Köln"}` on its standard input and prints its answer as text. The buddy shows you what it is going to
send and asks every time. Still, only install plugins you trust: like any program they can do what you can do.

### Content folders

More to say, dances and things to wear can be added as plain files, without programming: [docs/PACKS.md](docs/PACKS.md).

## Credits

* The optional dances (menu, "Einstellungen" → "Figur" → "Mehr Tänze") are not part of this repository. Their motion data comes from the
  Carnegie Mellon University Graphics Lab motion capture database (mocap.cs.cmu.edu), created with funding from
  NSF EIA-0196217: free to use, the data itself must not be resold.
* The companion behaviour (`nudgeling-brain::companion`, gaze, touch, gestures and carrying in the
  stage) is ported from [OtakuSoul](https://github.com/SnowwhiteOakheart/OtakuSoul)'s desktop pet by the same
  author and relicensed under MIT for this project.
* Stream decoding (`nudgeling-brain::sse`) is ported from [OtakuSoul](https://github.com/SnowwhiteOakheart/OtakuSoul)
  by the same author and relicensed under MIT for this project.
* Silero VAD weights by the Silero Team (MIT, `daemon/crates/nudgeling-voice/assets`).
* Figures Mira Falk, Jonas Berg and Thorin Eisenbart by Snowwhite Oakheart, see [avatars/README.md](avatars/README.md).
* Animations by Quaternius (CC0). The toon shading follows the MToon specification of the VRM Consortium; earlier
  versions used godot-vrm and the MToon shader by V-Sekai (MIT).

## License

[MIT](LICENSE)
