# Nudgeling

**Someone lives on your desktop now.**

Nudgeling is a 3D companion that walks across your screens, sits down on your windows, talks with you and remembers what
you told it. And when it wants your attention, it can lean against a window and **really push it aside**.

![Nudgeling says hello, reads, works along on its laptop, sleeps in its own bed, and its menu](docs/images/nudgeling.png)

<sub>Every picture is drawn by the program itself. The figure shown is Mira Falk, one of three that come with it.</sub>

* **It touches your real desktop.** It pushes and pulls windows, climbs on them, dangles its legs from the title bar, rides
  along when you move them and abseils down when it has seen enough.
* **It talks, and it listens.** Speak freely and cut in whenever you like. It speaks ten languages.
* **It has a life of its own.** It reads, fishes, drinks tea, dances to your music, types along on a tiny laptop while you
  work, and goes to bed at night, pillow and all. Moods, small wishes and a will of its own included.
* **It becomes a friend.** It remembers your name, your birthday and your favourite things. Friendship grows with the days
  and unlocks things to wear, skills and an album of first times. It never fades unless you ask for strict needs.
* **It is useful, too.** Timers, alarms, pomodoro, a list of tasks, starting your programs, or a look at a window when you ask "What
  does it say there?"
* **It is yours.** Everything runs on your computer. No account, no subscription, no cloud unless you connect one yourself.

And it works **without any AI model**: it then lives, plays and understands many everyday sentences without a graphics card
full of language model.

## Your computer, your rules

| | |
|---|---|
| **Talks and memories** | stay in a database on your computer. Read them and delete them in the menu; what you delete leaves the backups as well |
| **Camera and windows** | it asks every time, takes one picture and does not keep it |
| **Keyboard** | it counts *that* you type, so as not to disturb you. Which keys is never even asked of the system |
| **Window titles** | are looked at to guess what you are doing, and stored only if you agree. Both have a switch |
| **Your files** | it has no tool that opens, changes or deletes them. It starts only programs that you put on a list |
| **Peace and quiet** | quiet hours, silence during fullscreen apps, and one key to hide it: Ctrl+Alt+N |

## Get it (Windows)

```powershell
.\package.ps1     # needs cargo
```

This builds two things:

* `dist\Nudgeling-Setup.exe`: one file to install it or to give to others. It needs no administrator.
* `dist\Nudgeling`: a folder that runs as it is. Start `Nudgeling.exe`.

The setup assistant asks

* what it thinks with: Gemma 4 12B (two sizes), Qwen3.5 4B, a provider on the internet with your own key, or nothing.
  What suits the memory of your graphics card is recommended;
* large or small voice, or none, and whether it listens;
* figure, language and what it may do and notice.

It downloads only after a summary with sources, sizes and licences. Every file is checked against a fixed checksum, and an
interrupted download goes on where it stopped. "Nudgeling einrichten" in the start menu opens the assistant again, for example for
another model; the old `voice.toml` is kept beside the new one. Windows' list of programs removes Nudgeling; memories, settings
and figures stay, the models if you want.

Good to know:

* The installer is not signed, so Windows warns about an unknown publisher.
* Without an NVIDIA card (driver 580 or later) the models run through Vulkan, which is little tested.
* Linux is prepared but hardly tried, macOS is only a placeholder. What else has not been tried for real is listed openly in
  the [roadmap](ROADMAP.md).
* `THIRD-PARTY.txt` in the folder holds the licences of all parts.

## Living with it

**Pet it** by wiggling the pointer over it or clicking its head. **Carry it** by dragging: it dangles from the hand or foot you
hold, and let go above a window it sits down there. **Right-click** it for the menu.

**Ask it to do things**: "Heb deinen rechten Arm", "Dreh dich im Kreis", "Spring auf das nächste Fenster" or "Come here". It
mostly does, but it has a will of its own; ask again and it gives in.

**Do things together**, on the pages "Zusammen" and "Album" of the menu or by voice:

* rock-paper-scissors, tic-tac-toe, four in a row, hide and seek, playing ball, guessing a number, coin and dice
* timer, pomodoro and a list of tasks ("Setz Müll rausbringen auf die Liste", "Der Müll ist erledigt")
* reading, tea, fishing, working along, dancing
* inviting a friend: a second figure drops in for a few minutes

"Einstellungen" has four pages:

* **Figur:** which one, the language it speaks and understands (German, English, French, Spanish, Italian, Portuguese,
  Russian, Chinese, Japanese, Korean), its character, its size, things to wear, more dances, ragdoll falls. Your own `.glb` and
  `.vrm` files go into the folder that "Eigene Figuren hinzufügen …" opens.
* **Verhalten:** nudging windows (off at first), how lively it is, visitors, quiet hours, what it notices, and what it
  remembers, to read and to delete.
* **Stimme:** volume, microphone, answering only to its name, interrupting it.
* **System:** the language of the menu and of its questions (German or English), starting with Windows, the leaner renderer and the
  data folder.

### The icon beside the clock

A left click hides the figure or brings it back, just like **Ctrl+Alt+N** from anywhere. Hidden, it closes the microphone and starts
nothing by itself; an alarm brings it back. Windows 11 puts new icons behind the little arrow; drag it out to keep it in
sight. A right click opens a menu:

* **Stumm:** it only writes, until you switch it off again or move the volume
* **Mikrofon:** opens and closes it
* **Erinnerungen jetzt sichern** and **Sicherung zurückholen:** see below
* **Protokolle öffnen**, **Tastenkürzel** (switches Ctrl+Alt+N on and off) and **Beenden**

### Backups

The memory (talks, friendship, settings) is copied once a day into `%LOCALAPPDATA%\Nudgeling\backups`: the newest of each of the last
seven days and the three newest ones are kept. Before an old one is restored, the present state is backed up too, so you can go back.
Nudgeling starts again for it. If the memory is ever damaged, the newest sound backup is used by itself and it tells you so.

The copies are on the same disk. Against a broken one, copy the folder elsewhere now and then.

### If something goes wrong

The logs are in `%LOCALAPPDATA%\Nudgeling\logs`: `nudgeling.log` for the program, `stage.log` for the figure and `crash.log` after a
crash. Nothing is sent anywhere. `crash.log` can contain bits of text, so read it before you pass it on.

## Voice and mind

The program runs llama.cpp (`llama-server`) and CrispASR (speech in and out) as local child processes. The setup assistant fills in
everything. By hand: on first start the daemon writes `%LOCALAPPDATA%\Nudgeling\voice.toml`; fill in the model paths (LLM GGUF +
optional `mmproj`, Qwen3-TTS model + tokenizer, whisper model). If OtakuSoul is installed, the runtime paths are detected
automatically. With a Vulkan build, `card = 1` in `[llm]`, `[tts]` and `[stt]` picks the graphics card
(`llama-server --list-devices` counts them); without it the build decides.

If you plug in a headset or choose another output, the sound follows by itself.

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

With `microphone = true` you can just speak. Without a headset switch off "Unterbrechen erlauben" in the menu so the buddy does not hear itself.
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

## For developers

Everything is Rust, without a game engine, in two processes:

* the **daemon** (AI, memory, mood, OS window control, IPC server)
* the **stage**, a transparent overlay (figure, animation, IK, menu), drawn with [wgpu](https://wgpu.rs) and
  [egui](https://github.com/emilk/egui)

How it works: [ARCHITECTURE.md](ARCHITECTURE.md). What is planned: [ROADMAP.md](ROADMAP.md). Conventions: [AGENTS.md](AGENTS.md).
Figures from Blender: [docs/FIGURES.md](docs/FIGURES.md).

```powershell
cd daemon
cargo test --workspace
```

The daemon with its console starts the stage too; a stage that crashes comes back, closing it ends the daemon as well:

```powershell
cargo build -p nudgeling-stage                                  # the daemon looks for it beside itself
```
```powershell
cargo run -p nudgeling-daemon                                   # add `-- run --no-stage` to start the stage yourself
```

`help` in the console lists its commands, among them `windows`, `push right 400 <title>`, `mood`, `bond`, `memories`, `forget 12`,
`gesture wave`, `peek`, `icon`, `alarm 25 Tee`, `pomodoro start`, `hide`, `show`, `mute on`, `backup`, `backups` and
`restore <file>`. The same works in the text field of the menu with a slash: `/push right 300 Editor`. `say <text>` talks to it.
`run --temperament <curious|lazy|playful|cuddly|shy>` picks its character.

Demos that only move a window of their own:

```powershell
cargo run -p nudgeling-daemon -- demo-push                      # add --wait-stage 20 to see the figure push
```
```powershell
cargo run -p nudgeling-daemon -- demo-sit --down rope           # sits on it and abseils (or jump, climb)
```

For those start the stage in a second terminal; `-- --screen=0` keeps it on one monitor:

```powershell
cargo run --release -p nudgeling-stage
```

Check the voice without a microphone (plays audio on your speakers):

```powershell
cargo run -p nudgeling-daemon -- voice-test --roundtrip --say "Hallo, wie geht es dir?"  # --mute: no sound
```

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
