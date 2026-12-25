# Roadmap

Each phase ends with a demo that a user can actually see. ✅ = done, 🟡 = built but not finished or not proven.
As of 25 December 2026.

## What is still open

The details are in the phases below.

**Built, but only tested with played parts. Somebody has to try it for real:**
- the figure on the real desktop: icons, peeking, visitors, noticing what the user does, dancing to real music
- the location service of Windows for the weather
- making room on the graphics card beside a real game
- the icon beside the clock, its shortcut, and sound after changing the headset
- a real webcam, a real microphone with the Silero detector, laptop speakers (echo)
- remote models with a real key, the embedding model, the download of the optional dances
- AMD and Intel graphics cards (Vulkan)
- Linux with a real window manager, Hyprland or Plasma; faces with ARKit's shapes

**Not built yet:**
- webcam on Linux, looking at windows on Wayland, an overlay layer for Wayland (`wlr-layer-shell`)
- a signed installer, packages for Linux, everything for macOS

## Phase 0 — Foundation ✅
- ✅ Rust workspace (`protocol`, `desktop`, `brain`, `daemon`), warning-free clippy, 55 tests
- ✅ Typed IPC protocol with golden JSON tests, loopback WebSocket server, Origin rejection
- ✅ `DesktopAdapter`: Win32 (DPI-aware, visible-frame correct, async moves), Hyprland,
  KWin/macOS stubs, crash-free fallback, mock
- ✅ 60 Hz time-based push interpolator with struggle easing and drift check
- ✅ Push/pull 4-phase handshake (`ActionRunner`), `demo-push` E2E against a real window
- ✅ SQLite memory (migrations, FTS5), mood state machine, LLM router + trait
- ✅ Godot stage (replaced since, see "The stage without an engine"): transparent overlay, IPC client, placeholder avatar, VRM adapter,
  IK modifier, push/pull rig, selective click-through
- **Demo:** `nudgeling-daemon demo-push --wait-stage 15` + stage → the placeholder avatar walks to the
  test window, docks, and the window moves at 60 Hz (handshake verified; visuals still to be reviewed on screen).
- Open checks: run the Linux tests on a real Linux box / live Hyprland.
- ✅ The macOS stub is built and tested on every system (it still does nothing).

## Phase 1 — Living avatar

The first four points were made with Godot; the same clips and rules now run in `nudgeling-figure`.
- ✅ Real VRM model via vendored godot-vrm (Seed-san, hinzka): expressions from VRM animations,
  composites for strain/focused, `tools/vrm_diagnose.gd`, frame capture for visual checks
- ✅ `.vrma` body motions retargeted onto any humanoid VRM (`VrmaClip`), idle/walk/talk with
  cross-fades, verified on Seed-san (VRM 1.0) and hinzka (VRM 0.x)
- ✅ Calmer idle: per-bone clip weights (`calm_roles`) keep legs/hips near standing and hands
  half open for idle/talk/float; strain keeps the full lunge
- ✅ Readable push: body turned ~30° towards the camera while docked (`PUSH_FACING`), spine lean
  up to 0.5 rad, faces the user again after release
- ✅ Natural gaze, blinking and breathing; 13 procedural gestures; idle life driven by needs
- ✅ Petting, poking, carrying with the mouse, falling and landing; speech bubble
- ✅ Idle posture per mood on top of the idle clip (`MoodPosture`: nodding off, hand on the hip,
  hands behind the back, crossed arms, sway and tempo)
- ✅ Checked on three VRoid models (posture, sitting, carrying, pushing); the lower foot stays on the ground and
  the walk clip plays at the speed the avatar moves (foot slide about a quarter of the way, was more than half)
- ✅ Can be lifted by hand, foot, head or body and dangles from there; optional ragdoll falls (`ragdoll on`)
- ✅ Sits on window title bars, rides along when they are moved (`demo-sit`)
- ✅ Walks around on windows, looks down from the corner and jumps, climbs down or abseils from a peg, as it feels
- ✅ Multi-monitor: the overlay follows the avatar, walking and pushing windows between them; it starts on the monitor
  without a fullscreen game (a real game is recognised; **the start itself not yet seen beside one**)
- ✅ Overlay polish: no taskbar entry (Windows, done by the daemon), 30 fps while nothing happens
- ✅ IPC session token; cursor streaming from daemon for Wayland (not yet seen on a live compositor)
- **Demo:** VRM character idles, follows the cursor with its eyes after it was touched, reacts to clicks, pushes windows convincingly.

## Phase 2 — Voice loop
- ✅ Audio I/O (`cpal`), VAD with barge-in / half-duplex option
- ✅ llama-server + 2× CrispASR (Qwen3-TTS, whisper) as managed child processes, `voice.toml`
- ✅ OpenAI-compatible streaming provider, sentence chunker (eager first chunk), TTS queue,
  audio-envelope visemes sent on playback start, barge-in
- ✅ Persona prompt + mood hint (and TTS style) + memory recall in context
- ✅ `nudgeling-daemon voice-test` (roundtrip + scripted turns + latency); `say <text>` console
  command; stage chat text goes to the voice loop
- ✅ First audio after 0.4–0.7 s (11 turns on 2026-12-25, before 1.4–1.7 s, target < 1.2 s): the voice plays while the rest of the
  sentence is being made, and goes before the language model on the graphics card until it is ahead. The prompt is cached and
  read ahead during the pause, and the GPU is woken when the user starts to speak. Measured on one NVIDIA card without a game
- ✅ Barge-in verified live with a headset
- ✅ whisper large-v3-turbo (all 4 hard test sentences correct, base got 2)
- ✅ Voice tool calls: move_window, list_windows, remember (memory written from conversation)
- ✅ Tool-turn latency 8–10 s → 2.2–3.4 s (static, KV-cacheable prompt prefix; timings logged)
- ✅ Prompt cache warmed at startup (first turn's first token 3.9 s → 0.9 s)
- ✅ Silero VAD (computed in Rust, no ONNX runtime, 0.1 ms per 32 ms of audio); transcription starts in the
  speaker's pause (260 ms) instead of after its end (700 ms). Not yet tried with a live microphone
- Check echo behaviour on laptop speakers
- **Demo:** talk to the buddy hands-free.

## Phase 3 — Tools & desktop actions
- ✅ Tool registry with JSON schemas, risk tiers, confirmation by speech bubble, audit log (`audit`)
- ✅ push/pull window (by name/focused), list windows, remember (Phase 2, `safe` tier)
- ✅ Alarms, pomodoro and body moves as tools (`safe` tier)
- ✅ Tools: launch allowlisted apps (`apps.toml`), forget
- ✅ X11/EWMH adapter (`x11rb`), tested on Xvfb with a window manager played by the test
- ✅ KWin script bridge (D-Bus via `zbus`), tested against a played KWin; **not yet run in a real Plasma session**
- **Demo:** "Schieb Firefox nach links und starte Spotify" works on Windows, Hyprland, KDE.

## Phase 4 — Perception
- ✅ Looking at a window on request (Windows, X11), after a click on "Ja"; no other tools in that turn. Checked with
  Qwen3-VL-30B on the test window: about 1.5 s per look. Without a firm rule in the prompt the model made the content up
- 🟡 One webcam picture on request after a click on "Ja" (Windows). **Not yet tried with a real camera**:
  `cargo test -p nudgeling-desktop real_camera -- --ignored` takes one. Without `nokhwa`, which brings C code along
- Webcam on Linux, windows on Wayland (xdg-desktop-portal / `ashpd`)
- ✅ Vision routing: only models that accept pictures get them, and the local one goes first (`LlmRouter`, `model_for`)
- **Demo:** hold a plant into the camera — "Das ist eine Monstera deliciosa …"

## Phase 5 — Personality & initiative
- ✅ Bond, presence (greetings, break hint), habits, needs, temperament (`companion`)
- ✅ Initiative engine with all gates (fullscreen, typing, quiet hours, rate limits); off by default, tested with
  mocks only
- ✅ Memory consolidation (episode → reflection summaries), can be switched off in the menu
- ✅ Recall by meaning as well as by words (`[embedding]` in `voice.toml`, optional second llama-server on the processor).
  Off without a model; tested with a played one, **not yet with a real one** (hit rate, 250 ms limit, `min_similarity`)
- ✅ Mood-driven behaviours (✅ boredom → pushes a window for attention, sleepy → yawns)
- ✅ Menu (right click): talking, snacks and games first, settings on four pages (figure, behaviour, voice, system) and the
  memories to look at and delete. Follows the scale of the monitor. Persisted by the daemon
- **Demo:** after 30 min of silence the bored buddy wanders over and nudges your editor (if allowed).

## Phase 6 — Remote providers & hardening
- ✅ OpenAI-compatible remote model as a fallback, off by default (key in the OS keyring, `set-key`); not yet tried
  with a real provider
- ✅ Native Gemini and Anthropic providers; routing by cost or measured latency, with a limit on the wait for the first
  word. Tested against servers in the test, **not yet with a real key**
- ✅ Crash recovery: the daemon starts the stage and brings it back after a crash
- ✅ Leaner stage as a switch in the menu ("Sparsame Grafik", console `lean on`): no multisampling, the processor's own graphics
- ~~MessagePack codec option~~ dropped: JSON costs the stage 2–5 µs per message
- ✅ One program on Windows: `package.ps1` builds a folder, `Nudgeling.exe` starts and ends everything
- ✅ Installer and setup assistant for Windows (`nudgeling-setup`): recommends and downloads models that fit the graphics
  card, sets up figure and settings, installs and removes the program. Vulkan **only tried on an NVIDIA card**, not on
  AMD or Intel
- ✅ Program icon, and the licences of all parts in `THIRD-PARTY.txt`, collected anew for each package
- Packaging: a certificate against the warning of Windows, Linux AppImage/Flatpak
- ✅ Demo video and clips of the running program ([docs/FEATURES.md](docs/FEATURES.md)): pushing windows, sitting on title bars, abseiling, peeking and everyday interactions
- **Demo:** seamless fallback to a remote model when the GPU is busy with a game.

## Phase 7 — Expansion
- ✅ Choosing the figure in the menu, own `.glb` and `.vrm` files
- ✅ More figures from `otakusoul-data` in the menu: list with search, size, maker and licence before loading, then she changes
  into it. The real list (96 figures) and a real figure were loaded by a test; **not yet clicked through on the real desktop**
- ✅ Third-party dance pack from OtakuSoul as an optional download (menu), never bundled: shows source, size and
  licence first and only starts after the user has agreed. Tested against a server in the test and with local copies of
  the files; **the real download has not been run yet**
- ✅ Languages: menu in German or English, the figure in ten languages of its own choice. Each voice was read back
  correctly by the speech recognition (one sentence per language); **not yet with a real speaker**, nor the figure's name
  in Chinese, Japanese and Korean speech
- ✅ Plugins: one more tool each, as a program of its own with a manifest; every call needs the user's yes
- 🟡 Realistic avatars: faces with ARKit's shapes show every expression and viseme. Tested with a played face,
  **not yet with a real model**; bodies need the humanoid bone names of VRM
- ✅ Clothes on request: it knows what it wears and changes it when told, by voice or in writing (`closet.rs`)
- ✅ Watches the user play: sits on another monitor with popcorn or a gamepad (`Life::watch_game`). Watching with
  popcorn was seen beside a real game. The gamepad and the comments on the game (if wanted) were only checked with pictures and
  the local model on a drawn game, **not yet beside a real one**
- ✅ Knows its name and its looks: the name from the VRM file or one the user gives it, and a portrait that the vision model
  describes (`identity.rs`). Tried with the local model and three bundled figures; being called by a new name
  **not yet with a real voice**
- ✅ Wardrobe: switch meshes, shapes and material variants that a GLB or VRM figure brings along from the menu, remembered per
  figure; clothes with nothing below them stay on. Checked with the bundled figures and made-up files, **not yet with a figure
  that has several outfits**
- macOS adapter (CoreGraphics + Accessibility; needs a Mac), wlr-layer-shell (needs a wlroots or Plasma
  session)
- ✅ More than one figure: visitors (phase 8)

## The stage without an engine
- ✅ Godot replaced by Rust: own loader, skeleton, IK, springs, ragdoll (`nudgeling-figure`), own renderer with wgpu, menu with
  egui. Checked with pictures without a window, a window beyond the edge of the desktop and the packaged program
- ✅ Figures as GLB from Blender (docs/FIGURES.md)
- ✅ What VRM files say about gaze, expressions and textures: ranges of the eyes, gaze by expression, expressions that
  change colors and textures or switch blinking and mouth off, moving and placed textures. Checked with made-up files and
  Seed-san (VRM 1.0); **no real figure with changing colors, moving textures or VRM 0.x texture changes was at hand**
- **Open:** a look at it on the real desktop, Linux (X11, Wayland) and macOS windows, real figures without VRM data

## Phase 8 — A playful companion
She should feel like a living being: a Sim, but with a language model of her own.
- ✅ Body on request: raises an arm, points, nods, claps, jumps, turns around, walks somewhere, jumps onto the next
  window. The model always gets the whole list of what the body can do (`body.rs`), clear requests in German and
  English work without it. She has a will of her own and sometimes says no, tired more often; asked again she does it
- ✅ Plays with desktop icons, console `icon`: fetches a copy of one, looks at it, says what she thinks of the program (always the
  same about the same one) and throws the copy towards the recycle bin or puts it back. Files, shortcuts and their places
  are never touched, only names, places and pictures are read. The real icon stays visible: hiding it would need
  interference with the Explorer. Windows only, **not yet watched on the real desktop**
- ✅ Makes a window narrower to have room for herself (at most a third, never below 480 px) and gives the size back after a
  minute or when the program ends. Never fullscreen games, maximized windows or windows of a fixed size; a window the user
  changed meanwhile stays as it is. If the daemon crashes in that minute, the window stays narrow. Windows only
- ✅ Hides behind a window and peeks over its edge ("Hey, ich bin auch noch da!"), console `peek`
- ✅ Vanishes now and then and looks in from a corner of the screen, only her head and very large; also on request
  ("Schau mal aus der Ecke") and with console `corner`. Asks there sadly before she quits. Checked on pictures,
  **not yet watched on the real desktop**
- ✅ A livelier idle life without the language model (switch "Lebhaft"): comes to where the user works, waves, jumps or claps,
  watches the window in use, glances at a new one. Keeps to quiet hours and fullscreen. Pushing, narrowing and peeking share the
  gates of phase 5. Tested with a desktop played by the tests, **not yet watched on the real one**
- ✅ A life without the language model: fixed phrases and a menu page "Zusammen" (timers, pomodoro, small games, pastimes),
  need bars with a feeling and its reason, a character to choose, small wishes, sleep in the quiet hours. Reads, drinks
  tea and fishes for minutes. Strict needs (starving, a fading bond) exist but are off until the user wants them
- ✅ Notices roughly what the user does by the window title, and *that* they type (key presses are counted, never which;
  Windows only). Both can be switched off. **Not yet watched on the real desktop**
- ✅ Remembers window titles for 30 days and tells the language model, only with the user's consent
- ✅ Goes to bed: fetches a bed from beyond the edge, hops in, pulls the blanket up, z Z z, and slowly fades
- ✅ More to say without a language model: 140 occasions in ten languages (five or six lines each in German and English, about three
  in the others) without repeating itself soon; understands free wording by examples; small talk with questions of its own
- ✅ With the user: dances to the beat of the music that is playing (Windows), types along on a small laptop, a list of tasks,
  notices battery and load, starts with Windows if the user wants it. The beat was only tried with sounds the tests made,
  **not yet with real music**
- ✅ Knows which song is playing, on a normal YouTube page as well (Windows and Linux): names it when it dances or remarks on it,
  and when asked "Welches Lied läuft gerade?". Reading was tried with a real browser, telling songs from videos only with
  made-up titles, **not yet with many real ones**
- ✅ Weather from Open-Meteo at a place the user types, or wherever Windows says the computer is; off until then. Answers with and
  without a language model, for now, today and tomorrow, and mentions rain, snow, storms, heat and frost once a day at most. Asked
  the real service with a town; the location only with a played one, **not yet with the real one**. Linux: typed places only
- ✅ Reacts to the weather with its body (shivers, fans itself, shelters from rain, cheers about snow, startled by storms).
  **Not yet watched on the real desktop**
- ✅ Reasons to come back: skills that grow with practice, a collection of what it fished, an album of first times,
  anniversaries, something to wear for every level of the friendship, playing ball (click the ball to hit it back), four in a row
- ✅ Evening diary: two or three sentences about the day, by the language model or without one, in the album
- ✅ More on request: raise a leg and lose the balance, push-ups, resize windows, start a program from the start menu, write a text into the clipboard, look at
  the whole screen (asks, once or for the session), look up the song that is playing (Wikipedia), search the web for what it does not know (Exa, then Wikipedia), nine voices to choose from.
  **Not yet watched on the real desktop**
- ✅ Content folders with lines, dances and things to wear that anybody can make (docs/PACKS.md)
- ✅ Rock, paper, scissors with the figure instead of the menu (large, both show their hands together, two wins end it),
  a coin it flicks, catches and lays on its hand, dice that roll above its head. **Not yet watched on the real desktop**
- ✅ Snowwhite uses her wings: beats them in the air, glides when dropped, folds them to sit, walk, sleep and hug. Checked on pictures,
  **not yet watched on the real desktop**
- ✅ Private places: stroked at the hips, or a female figure at the chest, it is embarrassed or annoyed, says no and pushes the
  pointer aside or flings it to the edge of the screen. Suitable for all ages. **Not yet watched on the real desktop**
- ✅ The mouse pointer is a gloved hand over the figure: it follows the curve of the head, moves its fingers while it strokes and
  closes to carry. Checked on pictures, **not yet watched on the real desktop**
- Idea, not planned yet: a separate edition for adults (18+) with other reactions, only with an age check and only for
  figures that are clearly adults. This edition stays suitable for young people
- ✅ Visitors: another figure drops in, says hello with a hug, a fist bump or a high five, chats, dances along and goes home (menu "Besuch einladen", or now and then with the
  switch "Bekommt Besuch", off at first). It has no mind of its own. **Not yet watched on the real desktop**
- **Demo:** "Heb deinen rechten Arm" and "Spring auf das nächste Fenster": she does it, or tells why not.

## Phase 9 — Made for every day
- ✅ Sound comes back by itself when the output or the microphone changes or is unplugged. What it was saying goes on; with no
  device for more than three seconds it passes unheard, so that nothing waits for it. If there is no output at all when the
  program starts, there is no voice until the next start. **Not yet tried with a real change**
- ✅ Icon beside the clock (Windows): hide and show, mute, microphone, back up and restore, logs, quit. Ctrl+Alt+N hides and shows
  from anywhere. **Not yet watched on the real desktop**; Windows 11 puts new icons behind the little arrow at first
- ✅ Room for games: always, or when graphics memory gets short beside one, the models leave the card and return afterwards. Measured with the real
  models, **not yet beside a real game**
- ✅ Hidden there is no figure, no open microphone and nothing unasked. An alarm brings it back
- ✅ The memory is backed up once a day and on demand, without window titles. What the user deletes disappears from the
  backups as well. A damaged memory is replaced by the newest sound backup at the start
- ✅ `crash.log`: panics of the program, and the last words of a figure that crashed. It stays on the computer
- ✅ Keys that work everywhere, to choose in the menu: hold one to talk, and one that puts the figure behind the windows or back.
  **Holding one to talk does not work while a program with administrator rights is in front**
- ✅ Looks for newer versions of llama.cpp and CrispASR once a week and asks before loading one; the old one returns if the new one
  does not answer. The lists were read from GitHub, **a real update has not been run yet**
- Open: Ctrl+Alt+N cannot be changed, only switched off
- **Demo:** pull the plug of the headset while she talks; hide her before a meeting and get her back with one key.

## Ported from OtakuSoul's desktop pet

| | What |
|---|---|
| Taken over | sitting on windows, climbing up to high ones, rock-paper-scissors, guess my number, hide and seek, tic-tac-toe, coin and dice, a blossom for the hair among friends (good friends choose its color), snacks, dance pack (optional download), being called by name, weather (words only, no umbrella in its hand), dangling from the grabbed limb, ragdoll, gaze, blinking, breathing, gestures, petting/poking, carrying and falling, bond, greetings, break hint, habits, needs and temperament, alarms/timers, pomodoro, speech bubble |
| Later | blush (none of the 98 test models has a shape for it); webcam/screen look belongs to Phase 4 (`confirm`) |
| Left out | webview/Tauri plumbing, Live2D and picture pets, guest pet, accessory hub downloads, Python tools: they do not fit the engine, the licence or the no-Python rule |
