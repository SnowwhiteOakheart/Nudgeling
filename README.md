![Nudgeling — Little company for your desktop. Nia nudges a window while Snowwhite sits on a title bar.](docs/images/desktop.png)

# Nudgeling — Little company for your desktop

**Somebody lives on your desktop now.** A 3D desktop companion for Windows with a will of its own: it sits on your windows, talks
with feeling and remembers your days together. **Free, open source and private on your PC.**

**🦀 Pure Rust. No web browser inside, no Electron, no Three.js, no game engine.**

The first time you open Nudgeling, **Snowwhite Oakheart** lands on your desktop. Leave her to herself
for a moment and watch her stretch her wings. Drop her onto a title bar and she’ll sit there, legs swinging.
Drag the window and she’ll ride along. Give her permission and she might even push it aside.

Nudgeling works offline, even **without a language model**. You can play games, set timers and get to
know each other without an account, a subscription or a model download.

[Website](https://snowwhiteoakheart.github.io/Nudgeling/) ([Deutsch](https://snowwhiteoakheart.github.io/Nudgeling/de/)) · [Download](#download-for-windows) · [First steps](#first-steps) · [Pure Rust](#pure-rust-no-browser-inside) · [Privacy](#privacy) · [User guide](docs/GUIDE.md) · [Changelog](CHANGELOG.md) · [Roadmap](ROADMAP.md)

## See it in action

**[Watch the eight-minute demo](docs/videos/nudgeling-demo.mp4)**, explained by Snowwhite herself, or [see everything it can do](docs/FEATURES.md).

| Pushes windows | Sits on them and rides along |
| --- | --- |
| ![Snowwhite pushes a window across the desktop.](docs/videos/push.webp) | ![A window is dragged while Snowwhite sits on it.](docs/videos/ride.webp) |
| **Abseils from the title bar** | **Peeks over the edge** |
| ![Snowwhite hammers in a hook and climbs down a rope.](docs/videos/rope.webp) | ![Snowwhite looks over the top edge of a window.](docs/videos/peek.webp) |
| **Chats with you** | **Plays with you** |
| ![A question typed into the chat, answered in a speech bubble.](docs/videos/chat.webp) | ![A round of rock, paper, scissors against Snowwhite.](docs/videos/rps.webp) |

<sub>Recorded in the running program. Waiting times are cut out, some actions were started by command and the chat uses a local language model.</sub>

**At a glance**

* **Lives on your windows:** sits, climbs, abseils, fishes from them, looks over their edge and, if you allow it, pushes them around
* **Keeps you company:** games, snacks, dances, visits from friends, moods, faces, a diary and a growing friendship
* **Talks:** by text or voice in ten languages, with a local language model if you like
* **Helps:** timers, reminders, pomodoro, to-do list, breaks together, recipes step by step, weather, starting programs, a notepad you both write on, files you drop onto it
* **Changes:** five figures included, more than 90 to load, your own VRM or GLB files, wardrobe and accessories
* **Respects you:** local by default, asks before it looks at anything, silent during quiet hours
* **Runs natively:** written in Rust from the renderer to the menu, straight on your graphics card

## Pure Rust, no browser inside

Many 3D companions are a web page in disguise: a browser engine that runs Three.js. Nudgeling is not. We write all of it in
**Rust**, as native programs that talk to Windows and to your graphics card directly. There is no web view, no JavaScript runtime
and no Node.js in it.

| Part | Often | Nudgeling |
| --- | --- | --- |
| Window on your desktop | Electron or a web view | A native transparent window ([winit](https://github.com/rust-windowing/winit)) |
| 3D | Three.js on WebGL, or a game engine | Our own renderer in Rust on [wgpu](https://wgpu.rs), with toon shading for VRM figures |
| Movement | An animation library | Our own Rust code for walking, reaching, swinging hair and clothes, and falling over |
| Menu and speech bubbles | HTML and CSS | [egui](https://github.com/emilk/egui), drawn in the same picture as the figure |
| Hearing that you speak | An ONNX runtime | A small neural network, computed in Rust |
| Moods, memories, games, setup | JavaScript or Python | Rust |

<sub>To be exact: the shaders are written in WGSL, the language of wgpu, and a few libraries we use contain C, such as the SQLite database. On Linux with KDE,
a few lines of script go to the window manager, which accepts nothing else. The optional local models run in programs of their own,
llama.cpp and CrispASR (C++), and Nudgeling works without them.</sub>

## Meet your companions

![Finn types on a tiny laptop, Nia drinks tea, Lyra reads and Leo waves. Snowwhite spreads her wings beside the chat menu.](docs/images/daily-life.png)

<sub>Figures and menu rendered by Nudgeling. The backgrounds and windows are illustrations.</sub>

**While you work**, Finn Flinkfuß can pull out his own tiny laptop and type along. Start a focus timer, keep
a to-do list or ask for a reminder. When you need a quiet stretch, press **Ctrl+Alt+N** to hide your companion
and close the microphone.

**When you take a break**, play four in a row or a round of cards, go fishing or invite a second companion over for a visit.
Your companion has moods and wishes of their own. As your friendship grows, you unlock accessories
and skills, and an album records firsts like the day you danced together.

**Make it personal.** Stay with Snowwhite, share a tea break with Nia Quill, settle in with Lyra Sternenhain
and a good book, or invite Leo Winter to keep you company. All five companions come with Nudgeling.
You can also load one of more than 90 others from the menu or bring your own [VRM or GLB figure](docs/FIGURES.md).
Every figure has a character of its own that grows with how you treat it. Tell your companion your name, birthday or favourite things
and ask later what they remember.

## Download for Windows

**[Download Nudgeling-Setup.zip](https://github.com/SnowwhiteOakheart/Nudgeling/releases/latest/download/Nudgeling-Setup.zip)** (about 80 MB), extract it and open `Nudgeling-Setup.exe`. It installs for your Windows
account without administrator rights. If your Windows lacks the
[Microsoft Visual C++ Redistributable](https://aka.ms/vs/17/release/vc_redist.x64.exe), which local speech and local models need,
the setup installs it and Windows asks for permission once. [All releases](https://github.com/SnowwhiteOakheart/Nudgeling/releases) · [Also on itch.io](https://snowwhite-oakheart.itch.io/nudgeling)

For a quick first visit, skip the optional models and use text chat. You can [reopen setup](docs/GUIDE.md#windows-setup)
later to add speech or a language model. The assistant shows download sizes, sources and licences before you decide.

<details>
<summary>Preview the companion and privacy settings in Windows setup</summary>

![The five portraits in Windows setup with Snowwhite selected and controls for desktop activity and window nudging.](docs/images/choose-companion.png)

</details>

> [!NOTE]
> The installer is unsigned, so Windows may show an unknown publisher warning. It comes as a ZIP file because browsers
> often block unsigned programs. The [EXE file](https://github.com/SnowwhiteOakheart/Nudgeling/releases/latest/download/Nudgeling-Setup.exe) alone is there as well. Local models use Vulkan
> on systems without a supported NVIDIA configuration (driver 580 or newer). Vulkan and Linux have had
> limited testing. macOS support is a placeholder. See the [roadmap](ROADMAP.md) for testing gaps.

### Build on Linux

Linux has had little testing. With the Rust toolchain (1.95 or newer), a C compiler and the ALSA headers, from the repository root:

```sh
./package-linux.sh        # dist/nudgeling-<version>-linux-<machine>.tar.gz
```

Unpack it anywhere and start `nudgeling` in it; `./add-to-menu.sh` puts it into your program menu (`--remove` takes it out).

### Build on Windows

From the repository root, run this in PowerShell with the Rust toolchain installed (Rust 1.95 or newer).

```powershell
.\package.ps1          # the program
.\package.ps1 -Setup   # the program and its installer
```

| To… | Open |
| --- | --- |
| Install for your Windows account without administrator rights | `dist\Nudgeling-Setup.exe` (with `-Setup`) |
| Run directly from the build folder | `dist\Nudgeling\Nudgeling.exe` |

## First steps

1. **Say hello.** Right-click your companion, type “Come here” below the wheel and press **Enter**. Use **Shift+Enter** for a new line.
2. **Find a perch.** Drag your companion by a hand or foot and let go just above a window. Click their head to pet them, or tickle their feet.
3. **Try a game.** Right-click your companion and pick **Play** in the wheel, or **Feed** to hand over a snack.
4. **Try a nudge.** Open **Settings → Behavior → Nudge windows** to let your companion occasionally
   move a window or peek out from behind it. This is off by default.

The menu is available in English, German and Chinese. Your companion understands everyday requests in English,
German, French, Spanish, Italian, Portuguese, Russian, Chinese, Japanese and Korean.

| Choose your setup | What you can do |
| --- | --- |
| **No models** | Type everyday requests, play games, manage tasks and get replies in a speech bubble. |
| **Local speech** | Speak into your microphone, hear replies and interrupt mid-sentence. Speech works independently of the language model. |
| **Local language model** | Have open-ended conversations. With a compatible vision model, ask about a window or show something to the webcam. |
| **Optional remote provider** | Use your own API key for conversations when you prefer to run the model elsewhere. |

[Voice and model configuration](docs/GUIDE.md#voice-and-mind) · [Controls and settings](docs/GUIDE.md#living-with-it) · [Troubleshooting](docs/GUIDE.md#if-something-goes-wrong)

## Privacy

Nudgeling has no account, no advertising and no server of its own.

**On your computer**

* **Conversations and memories** stay in a local database. You can review and delete them, including backed-up copies. Whole conversations are only kept if you choose for how many days, and never in a backup.
* **Screen, window and webcam snapshots** require permission each time. For the screen and windows you can give it for the whole
  session. Only if you switch on "Comment on the game" or full access does it take pictures by itself.
  Nudgeling takes one picture, processes it locally and discards it. Pictures never go to a remote model.
* **Files** are read only when you ask about them, after your permission, and only by the model on your computer. Nothing is changed,
  and keys and password stores stay closed.
* **Full access without asking** is off by default. It replaces these questions with a warning, lets your companion look at your screen by itself
  now and then, and is only possible while no remote model is set up.
* **Activity awareness** counts typing activity without identifying keys. You can switch off window title and song detection
  and separately decide whether titles may be stored. If you enable title history, Nudgeling keeps titles
  and durations for 30 days and can share them with your chosen language model, including a remote provider.
* **What windows show** (labels of buttons and texts, never what is typed into a field) is read only when you ask where something is or
  want to be told when something is finished. Nothing of it is stored or given to a language model.
* **App launches** are limited to your start menu and your own list, and happen only when you ask. Only install [plugins](docs/GUIDE.md#plugins)
  you trust. They run with your permissions.
* **Quiet hours and fullscreen apps** can silence your companion. If a game is using one monitor,
  Nudgeling can start on another.

**What goes to the internet, and when**

| What | When | Who gets what |
| --- | --- | --- |
| Remote language model | Off until you set one up with your own key | Your provider: conversations, remembered details and what you wrote about its personality, never pictures |
| Weather | Off until you name a town or let Windows find your location | Open-Meteo: the town's name once, then only coordinates rounded to about a kilometre. Your location is never stored. A remote model learns the town's name if it looks up the weather |
| Questions it cannot answer | When you ask one; you can switch it off | [Exa](https://exa.ai), or Wikipedia if Exa does not answer: the words to search for or your question as you asked it, not the conversation |
| Films and books | During a visit, for the two figures to talk about; the same switch | The same: titles to search for, nothing about you |
| Songs | Only when you ask about the one that is playing; you can switch it off | Wikipedia, MusicBrainz, and Exa if neither knows it: title and artist |
| New versions | Once a day for Nudgeling, once a week for llama.cpp and CrispASR; you can switch it off | GitHub: a request like that of any visitor. Loaded only if you agree |
| Light speech recognition | Only if you choose "Automatic" or "Light" under Settings → Voice, once per group of languages | Hugging Face: a request for the files, never what you say |
| More figures | Listed when you open their page, loaded after you agreed | GitHub: the same |

[Backups and recovery](docs/GUIDE.md#backups) · [Tray controls](docs/GUIDE.md#the-icon-beside-the-clock)

## For developers

Nudgeling is one Rust workspace with three programs. The **daemon** handles models, audio, memory and desktop interaction.
The **stage** renders the transparent overlay and holds the behaviour of the figure; if it crashes, the conversation is not lost.
The **setup assistant** prepares the files they use. No Node.js, no Python and no bundler are needed: Cargo builds everything.

```powershell
cd daemon
cargo test --workspace
```

| Crate | What it does |
| --- | --- |
| `nudgeling-daemon` | Conversation, everyday life, tools and the connection of all parts |
| `nudgeling-brain` | Language models, memory, mood and character |
| `nudgeling-voice` | Microphone, speakers and speech |
| `nudgeling-desktop` | Windows, icons, keys and monitors of the system |
| `nudgeling-stage` | Behaviour and movement of the figure on the desktop |
| `nudgeling-figure` | VRM and GLB files, skeleton, springs and gestures |
| `nudgeling-render` | The renderer |
| `nudgeling-stage-ui` | Wheel, menu and speech bubbles |
| `nudgeling-link`, `nudgeling-mobile` | The encrypted connection with a phone, and the figure there (trial, [mobile](mobile/README.md)) |
| `nudgeling-games`, `nudgeling-protocol`, `nudgeling-setup` | Rules of the board games, messages between the programs, installer |
| `nudgeling-studio` | Plays stories on a virtual screen, for [our films](film/README.md) |

[Architecture](ARCHITECTURE.md) · [Developer commands](docs/GUIDE.md#developer-commands) · [Contributing](CONTRIBUTING.md) · [Developer conventions](AGENTS.md) · [Security](SECURITY.md) · [Accessibility](ACCESSIBILITY.md) · [Content packs](docs/PACKS.md)

## Credits

* The data of eight dances (`daemon/crates/nudgeling-figure/assets/cmu-dances`) was obtained from mocap.cs.cmu.edu, the motion capture
  database of the Carnegie Mellon University Graphics Lab, created with funding from NSF EIA-0196217. BVH conversion by Bruce Hahne.
* The companion behaviour (`nudgeling-brain::companion`, the weather, gaze, touch, gestures and carrying in the
  stage) is ported from [OtakuSoul](https://github.com/SnowwhiteOakheart/OtakuSoul)'s desktop pet by the same
  author and relicensed under MIT for this project.
* Stream decoding (`nudgeling-brain::sse`) is ported from [OtakuSoul](https://github.com/SnowwhiteOakheart/OtakuSoul)
  by the same author and relicensed under MIT for this project.
* Silero VAD weights by the Silero Team (MIT, `daemon/crates/nudgeling-voice/assets`).
* All five [bundled figures](avatars/README.md) by Snowwhite Oakheart. The idle wing animation is a Rust port
  of the same author's [OtakuSoul wing motion](https://github.com/SnowwhiteOakheart/OtakuSoul/blob/main/src/components/avatar/wingIdle.ts).
* Weather data by [Open-Meteo.com](https://open-meteo.com/) (CC BY 4.0). Its free service is for non-commercial use.
* Animations by Quaternius (CC0), the look at the wrist by [Uvi](https://github.com/uviapp/uvi) (CC0). The toon shading follows the MToon specification of the VRM Consortium; earlier
  versions used godot-vrm and the MToon shader by V-Sekai (MIT).

## License

The code is licensed under [MIT](LICENSE). The [eight dances](daemon/crates/nudgeling-figure/assets/cmu-dances/LICENSE.txt) are not: they are
free for all uses, but the data itself must not be resold, not even converted. The five [bundled figures](avatars/README.md) are licensed under
[CC BY-NC-ND 4.0](https://creativecommons.org/licenses/by-nc-nd/4.0/) (non-commercial use and redistribution in forks
and self-built versions allowed with attribution, no modification). The packaged folder includes `THIRD-PARTY.txt`.
