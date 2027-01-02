# Nudgeling — Architecture

A local 3D AI companion that lives on the desktop, talks in real time, sees on
demand, remembers, has moods — and can physically push and pull real OS windows.

> Status markers used below: ✅ implemented & tested · 🟡 interface/stub in place · ⏳ planned (see [ROADMAP.md](ROADMAP.md))

---

## 1. Process model

Two strictly separated processes, all of it Rust. **No Python, no game engine, no web view.** A third program only prepares
their files (`nudgeling-setup`, end of this section).

```
┌──────────────────────────── Rust companion daemon (daemon/) ───────────────────────────┐
│                                                                                         │
│  Voice (nudgeling-voice) ✅ Brain (nudgeling-brain)              Desktop (nudgeling-desktop)     │
│  mic → VAD → STT ──text──▶  LlmRouter ✅ ─ llama-server ✅   DesktopAdapter ✅          │
│  TTS ◀─sentences─────────   MemoryStore (SQLite) ✅          ├ Win32 ✅                 │
│   └─visemes─┐               MoodEngine ✅                     ├ Hyprland ✅ / KWin 🟡    │
│             │               Initiative engine ✅              ├ Fallback ✅              │
│  Vision ✅ (Linux 🟡)       Tool registry + policy ✅         ├ macOS 🟡                 │
│                                                              └ Tray (Windows) ✅        │
│             │                      │                                 ▲                  │
│             ▼                      ▼                                 │ 60 Hz moves      │
│        ┌──────────────── nudgeling-daemon (tokio) ───────────────────────┴─────────────┐   │
│        │ IpcServer ✅ ── StageHub (broadcast) ✅ ── ActionRunner ✅ ── Interpolator ✅ │   │
│        └──────────────────────────────┬────────────────────────────────────────────┘   │
└───────────────────────────────────────┼─────────────────────────────────────────────────┘
                                        │ WebSocket, JSON (loopback :47800)
┌───────────────────────────────────────┼──── nudgeling-stage (own process) ──────────────┐
│  ipc::Client ✅ → Stage (behaviour) ✅ → dyn Rig: nudgeling-figure ✅ (clips, IK, springs)  │
│                         │                        │ pose, props                           │
│   nudgeling-stage-ui ✅ (egui) ──▶ app/ ✅ (winit) ◀──── nudgeling-render ✅ (wgpu)       │
└─────────────────────────────────────────────────────────────────────────────────────────┘
```

| Concern | Daemon | Stage |
|---|---|---|
| AI (LLM, STT, TTS, VAD, vision) | ✔ | ✘ never |
| OS window enumeration / movement | ✔ (`DesktopAdapter`) | ✘ never |
| Memory, mood, initiative, tools | ✔ | ✘ |
| 3D rendering, animation, IK, blend shapes | ✘ | ✔ |
| Mouse cursor look-at, click hitbox | (cursor fallback via adapter) | ✔ |

Why two processes: crash isolation (a GPU/driver crash of the renderer never
loses conversation state), independent restarts, the stage can be replaced
without touching AI code, and the daemon can run headless.

For the user it is one program: `nudgeling` (`src/bin/nudgeling.rs`, no terminal) runs the daemon and starts the stage
as a child. "Beenden" in the menu (`quit_requested`) or closing the stage ends the daemon and with it the
model servers; if the stage cannot be kept running, the program says so and ends. `package.ps1` puts it into one folder:
`Nudgeling.exe`, `nudgeling-stage.exe`, `nudgeling-setup.exe` and `avatars/`, without `nudgeling-daemon.exe`, the console for developers.
It builds the stage with the feature `shipped`: that one ends at once unless `Nudgeling.exe` beside it started it (`starter.rs`),
which keeps people from starting the wrong program and is no protection against attacks. `StageCommand::find` looks for the stage beside the program or one
folder above it (examples and tests of a checkout). `package-linux.sh` packs the same programs, `avatars/`, licences,
a desktop entry and `add-to-menu.sh` (files in `packaging/linux/`) into a `tar.gz`. There is no AppImage: its program runs from a
mount that changes with every start, which the autostart entry cannot name.

**The Microsoft Store edition** is the same program in an MSIX package (`package-msix.ps1`, manifest in `packaging/windows/`, checked by
`test-msix.ps1`). It notices that at run time (`nudgeling_desktop::store_package`, only for a program inside the folder of the package): data goes into the
`LocalState` of the package, copies of the memory into `%USERPROFILE%\Nudgeling\backups`, because Windows deletes the first with the package; it starts with
the session through the startup task `NudgelingStartup`; it looks for no updates, and leaves out uncensored models and fan-made figures. The daemon tells
the stage with `NUDGELING_STORE_DATA`. What the Store wants and why: [docs/store/SUBMISSION.md](docs/store/SUBMISSION.md).

### Everyday running

* **Icon beside the clock** (`nudgeling-desktop::Tray`, menu in `tray.rs` of the daemon; Windows only, elsewhere the daemon goes
  on without): it belongs to the daemon, because it has to be there while there is no figure. A hidden window on a thread
  of its own gets clicks and passes them on as `TrayEvent`.
  It hears when the Explorer starts again and puts the icon back. `nudgeling-daemon` and `--unattended` have none;
  the console does the same with `hide`, `show`, `mute`, `backup`, `backups` and `restore`.
* **Keys of the user** (`shortcuts.rs`, settings `talk_key`, `layer_key` and `hide_key`; Windows only): `watch_keys` asks every 15 ms whether the chosen
  keys are down (`GetAsyncKeyState`), because `RegisterHotKey` tells neither letting go nor mouse buttons. All keys are only looked at
  while the user is choosing one, and which one it is never goes to the log. `Follower` ignores a key until it was up once,
  so choosing it does not use it. The keys that hide the figure or put it behind the windows are registered (`HotKey`) where that is possible,
  so they also work while a program with more rights is in front; `OneShot` falls back to watching. `Settings::assign_key` keeps a key
  from being for two things. The icon switches `hide_key` on and off (setting `shortcut`). `--unattended` watches none.
* **Behind the windows** (setting `is_behind`): the stage gives its window the lowest place and repeats that every 0.3 s, since a click
  raises it. Of two figures the one that spoke last lies in front (`Front::takes_front`), so that its bubble can be read. In front again while the menu or a question is open or the figure is carried (`Stage::is_behind`); `Life::wants_front` ends it for an alarm.
  It also is in front while it holds on to the edge of a window from behind (§4.3). There it goes where it can be seen (`life/sight.rs`): covered by a
  window for 3 s it walks to the nearest free floor of its monitor, then of another one it may walk to. Without any it looks over a window, and if that does not help either it
  stays. Strolls end on free floor, and by itself it neither sits nor lies down on a window there, since that would cover its legs.
* **Hidden** (`Life::hidden`, not stored): `look_after` ends the stage process and starts it when the figure is wanted again. Meanwhile the
  microphone is closed, no title or typing is noticed, no music listened to, and nothing starts by itself. Needs go on. An alarm,
  the pomodoro or news about the memory bring the figure back.
* **Holding back** (`discretion.rs`, `everyday.rs`): `Discretion` is the one place that says whether the figure may speak, begin something,
  tell private things, wander or change monitor; `Life`, `Reflexes`, the tools, the conversation and the program ask it.
  *In a meeting* (an appointment marked as one, or whose title says so) it is silent, listens only to its name, stays on its monitor and goes behind the
  windows; `behind_for_meeting` remembers that the meeting put it there, so only then it comes back. An alarm is a bubble without sound
  and is told once more afterwards (`Companion::withhold`). *With others watching* (`in_public`) memories, window titles, diary
  and appointments stay out of what it says, out of the context note and out of the tools, and the history of the talk is dropped at the start, together with
  the answer that is just being given.
  `still_in_public` also keeps it at its spot. *Stays on this monitor* (`stays_on_monitor`, `home`): strolls, windows, bed and hiding places are
  taken from that monitor only; carrying the figure sets a new one. Said by voice it only lasts until the program ends (`stays_for_now`, left out by `Settings::save`);
  the menu's switch is stored. Sent to another monitor (`Body::changes_screen`), it takes that one as its home; where no monitors
  touch side by side (`discretion::can_walk`) it floats there. Tray and menu show the first two and end them.
* **Mute** (not stored): the conversation goes on in the speech bubble. Moving the volume slider ends it.
* **Backups** (`backup.rs`, `<data>/backups`): one copy a day and on demand, written with `VACUUM INTO`, checked, and without
  `windows_used` and `talks`. Kept are the three newest and the newest of each of seven days. When the user has something forgotten, all copies
  are deleted at once and a new one is made ten seconds later. That goes for memories, appointments, tasks, sheets of the notepad, alarms
  with words of the user, the place of the weather and the character that is taken back; a timer without words does not cost the backups. To restore, a note (`put-back.txt`) is left and the program starts
  again: before the memory is opened, the present one is backed up and the wanted one takes its place. A memory that does
  not pass `quick_check` at the start is set aside as `memory-damaged-….sqlite3` and the newest sound copy is used.
  Nothing deletes that file, so it can still hold what is forgotten later. The port is bound first, so a second start never
  touches the memory of the first.
* **Crashes** (`crash.rs`, `<data>/logs/crash.log`): a panic hook writes thread, place and message; for a stage that ended with an
  error `look_after` adds the exit code and the last 8 KB of what it logged. At most 1 MB and one older file. Nothing is sent.
  A panic message can contain a bit of text, which the head of the file says.
* **Logging off, shutting down** (Windows): the window of the icon gets `WM_ENDSESSION` and holds it up to 4 s while the daemon ends as
  usual. A stage that Windows ended first (exit code `0x40010004`) is no crash either, the daemon then ends too.

A third program, `nudgeling-setup`, runs only before the first start and when the user opens it again. It writes what the
daemon reads (`voice.toml`, settings and figure in the memory, the key in the password store) and downloads models and
model servers; it never talks to daemon or stage and refuses to work while they run. `nudgeling` opens it when there is no
`voice.toml`. `Nudgeling-Setup.exe` is the same program with an archive of the package at its end (archive, its length,
a mark), written by `nudgeling-setup --pack`.

* **Downloads** (`catalog.rs`, `download.rs`): fixed versions with size and SHA-256, HTTPS only. A file is loaded as
  `.part`, continued with a range request and gets its name only when the checksum is right. Archives are unpacked beside
  their folder and renamed at the end. Models that `voice.toml` names already are used where they are.
* **What fits** (`Plan::recommended`): the measured graphics memory of each model plus 1.5 GB for everything else.
* **Vulkan**: the servers may take the slow card in the processor, so the assistant asks them how they count the cards and
  writes the number as `card`; the daemon passes it on as `GGML_VK_VISIBLE_DEVICES`.
* **Installation** (`install.rs`): per user, listed in `installed.txt`, also what one that was cancelled or failed had written;
  removing deletes only what is listed there. As a
  program cannot delete itself, a copy in the folder for temporary files does it.

---

## 2. Rust workspace (`daemon/`)

| Crate | Responsibility | Key items |
|---|---|---|
| `nudgeling-protocol` ✅ | Wire contract, geometry, codec | `DaemonToStage`, `StageToDaemon`, `WindowInteraction`, `codec::{Codec, JsonCodec}`, golden tests |
| `nudgeling-games` ✅ | Rules of the board and card games, how the figures play them, and what was special about a move | `Rules`, `moment`, `tictactoe::Board`, `four::Four`, `cards::shed`, `cards::blackjack` |
| `nudgeling-desktop` ✅ | OS window control | `DesktopAdapter`, `Win32Desktop`, `TestWindow`, `X11Desktop`, `HyprlandDesktop`, `KWinDesktop`, `FallbackDesktop`, `MacDesktop`, `MockDesktop`, `Tray`, `Autostart` |
| `nudgeling-brain` ✅ | Mind | `LlmProvider`, `LlmRouter`, `MemoryStore`, `SqliteMemoryStore`, `MoodEngine`, `DefaultMoodEngine` |
| `nudgeling-voice` ✅ | Sound and speech | `Speaker`, `MicCapture`, `Vad`, `SentenceChunker`, `BeatListener`, clients for voice and transcription servers; without its feature `computer` only `Playlist`, WAV, lip-sync and speech detection |
| `nudgeling-daemon` ✅ | Orchestration + CLI | `IpcServer`, `StageHub`, `ActionRunner`, `interpolator::run_push`, console, `run` / `list-windows` / `demo-push` |
| `nudgeling-figure` ✅ | The figure without a picture | `Model`, `load_file`, `Rig`, `Avatar`, `Motion`, `Ragdoll`, `Gesture` |
| `nudgeling-render` ✅ | Draws it | `Renderer`, `gpu::Gpu`, `offscreen` |
| `nudgeling-stage-ui` ✅ | Wheel with the text field, menu (album, lists, boards, settings), bubble, games | `Ui`, `UiInput`, `UiEvent` |
| `nudgeling-stage` ✅ | Behaviour, connection, window | `Stage`, `ipc::Client`, `app` |
| `nudgeling-link` (trial) | Encrypted connection between the daemon and the user's devices | `secure`, `discovery`, `PairingCode`, `ToHome`, `ToDevice`, `Client` |
| `nudgeling-mobile` (trial) | The figure on a phone, with a small life of its own; paired, the daemon thinks and speaks for it | `Room`, `life::Life`, `Sound`, `View`, bridges `android`, `ios` |
| `nudgeling-setup` ✅ | Setup assistant and installer | `catalog::Plan`, `job::Job`, `view::Assistant`, `install` |
| `nudgeling-studio` ✅ | Films on a virtual screen; not part of the program | `Story`, commands `props`, `lines`, `shoot`, `words` (see [film/README.md](film/README.md)) |

Dependency direction: `protocol ← games`, `protocol ← desktop`, `protocol ← brain`, `protocol ← voice`,
`{protocol, games} ← stage-ui`, `protocol ← link`,
`{protocol, games, desktop, brain, voice, link} ← daemon`, `{protocol, figure, render, stage-ui} ← stage`, `{protocol, brain, voice, link, figure, render, stage} ← mobile`,
`{desktop, brain, daemon, stage-ui} ← setup`, `{protocol, figure, render, stage-ui, stage, voice, daemon} ← studio`. Daemon and stage share only the protocol and the rules of the board games. `brain` and `desktop` never depend on each other.

---

## 3. IPC protocol

* Transport: WebSocket on `127.0.0.1:47800` (loopback only; bind to anything else is refused).
* Encoding: one JSON object per text frame, internally tagged: `{"type":"push_window", ...}`.
  The `Codec` trait isolates encoding (messages avoid `untagged`/`flatten` to stay format-agnostic).
  There is no MessagePack: reading JSON takes microseconds, at most 60 times a second.
* Handshake: daemon sends `hello`; stage must answer `hello` (with `protocol_version`,
  `process_id`, `overlay_rect`) within 5 s, otherwise the connection is closed. The handshake of the WebSocket has 5 s as well.
  Version mismatch → close on both sides.
* Versioning: `PROTOCOL_VERSION` (currently `3`). Golden tests in
  `nudgeling-protocol/tests/golden.rs` pin every variant's JSON shape.
* Coordinates: **physical desktop pixels** (virtual desktop space). Window rects are the
  *visible frame* (DWM extended frame bounds on Windows), i.e. where hands should touch.
* Both sides are per-monitor DPI aware, so their pixels are the same.
* Pushed windows may cross to a neighbouring monitor only if it shows their title bar at the
  same height (`horizontal_range` in `actions.rs`); otherwise they stay on their own.

### Messages

| Daemon → Stage | Purpose |
|---|---|
| `hello` | protocol/daemon version |
| `move_avatar` | walk/float/teleport to a screen point |
| `push_window` / `pull_window` | start a window interaction (rect, direction, distance, duration, effort) |
| `window_moved` | 60 Hz stream of the real window rect + progress + velocity |
| `release_window` | end of interaction (`completed` / `interrupted` / `failed`) |
| `sit_on_window` / `seat_moved` / `leave_seat` | sit down on a window's upper edge, follow it, get up; with `ladder` (the free corner `edge` and the window's `height`) it climbs up with a ladder (§4.1) |
| `lie_on_floor` | lie down at this spot of the floor; `pose`: `belly` (left out), `back`, `front`, `side`, `side_away`, `meditation` or `yoga` |
| `lean_on_window` | sit on the floor or stand against the side of a window; sent again when it pushes the figure along (§4.1) |
| `squeeze_between` / `squeeze_ends` | two windows close in on it, with the edges on its left and right; sent again whenever one moves (§4.1) |
| `shove_aside` | the `edge` of a dragged window pushes it `to` the left or right, until `squeeze_ends` (§4.1) |
| `explore_window` | get up on that window, look down from the corner `edge`, then `descent` (`jump`, `climb`, `rope`) or back to `seat` (§4.1) |
| `peek_over_window` | go behind that window and look over its upper edge at `spot`, until `leave_seat`; sent again when the window moves (§4.3) |
| `play_with_icon` | the picture of a desktop icon as a copy to play with, and where the recycle bin is (§4.4) |
| `ask_confirmation` / `close_confirmation` | question with a yes and a no button, with `offers_session` also "yes, for this session", with `from_corner` asked with a very large head from a corner until it is answered; answered by `confirmation_answered` |
| `cursor` | pointer position, only on Wayland, where the stage cannot see it |
| `click_switch_ready` | the daemon can let clicks pass through the stage's window (Windows, after every `hello`); from then on the stage sets no input region and sends `takes_clicks` |
| `stage_settings` | the user's switches (`ragdoll_falls`, `nudges_windows`, `follows_windows`, `shoved_in_front`, `lively`, `microphone`, `remembers_talks`, `lean_graphics`, `quiet_hours`, `volume` and `figure_size` in percent, `barge_in`, `needs_name`, `ui_language`, `figure_language`, `strict_needs`, `reads_titles`, `notices_typing`, `remembers_titles`, `remembers_songs`, `kept_talk_days` (0: none), `dances_along`, `watches_games`, `comments_games`, `full_access` (missing where a remote model could answer), `notices_computer`, `notices_flashing`, `has_visitors`, `mischief`, `comic_effects`, `keepsakes`, `finds`, `makes_room`, `looks_up`, `raw_microphone` (only where the system can do it), `figure_voice` (only where the speech server has voices to choose from), `looks_for_updates`, `starts_with_system` where that is possible, `accessory` with the `accessories` the bond brought, and `blossom` and `blossom_color` once the bond brought them), after connecting and on change |
| `set_mood` | label + energy/valence/playfulness |
| `set_posture` | how it holds itself from now on: sulky, confident, proud, tender or shy; after connecting and on change |
| `set_attention` | its part in a talk while it says nothing: `free`, `listens`, `pauses` (the user may go on) or `thinks` |
| `set_expression` | expression preset, weight, fade; `blush` lies over any other face and fades by itself |
| `look_at` | `cursor` (relaxed: mostly the user, the pointer only for about 4 s after it was on the figure) / `screen{point}` / `user` / `forward` |
| `bond` | name of the bond's level, days together and the way to the next level, for the menu; after connecting and on change |
| `avatar` | file name of the model the user chose, after connecting and after `avatar_chosen`; ignored if `--model` named one |
| `voice_status` | `off`, `loading`, `ready`, `failed` or `resting` (the models made room for a game), `can_listen` (there is speech recognition), `thinks` (a language model answers) and `problem` (`no_speakers`, `little_memory` or missing); after connecting and on change |
| `start_activity` / `stop_activity` | `read`, `tea` (during visits `at` is the shared tabletop centre in desktop pixels, each stage draws its half of the table, as either window may lie in front; the host pours for both), `fish`, `work` (types on a laptop), `watch` (popcorn, in turns with a gamepad, turned to the point `at`), `television` (on a sofa, `pastime/sofa.rs`; `show` holds the film, which the daemon picks so that the model knows it, and maybe the side of the set, else the stage takes the one with more room; during visits `at` is the foot of the sofa's middle, each stage draws the half of its own figure and the nearer one the set), `cards` (on the same sofa with a table, `pastime/cards.rs`; `at` as for the television) or `sleep`: the stage sits the figure down with its things (`pastime.rs`) or sends it to bed (`bedtime.rs`) until it is told to stop |
| `come_close` | it stands face to face with the user to talk, only head and chest in the picture, or goes back (`closeup.rs`); `avatar_state` says when it is there |
| `move_seat` | the user drags the sofa or tea table that both friends share: it goes `by` pixels to the right, in both stages at the same time |
| `land_catch` | while it fishes: this `catch` is at the hook; the stage winds it in (about six seconds) and shows it until the activity ends |
| `inner_life` | how full each need is in percent, how it feels and why, and what it wishes for, for the menu; after connecting and on change |
| `character` | sentences about what it is like, for the menu, whether it `has_changed` since it moved in, its six `traits` in percent and the `story` the user wrote; after connecting and on change |
| `clocks` | the alarms with their ids and how the pomodoro stands, for the menu; after connecting and on change |
| `everyday` | appointments, until when a meeting lasts, and the switches `morning_summary`, `evening_chat`, `stays_on_monitor`, `in_public`, `still_in_public`, `closes_at` (minute of the day at which the working day ends, 0 = never) and `drink_minutes`, `eyes_minutes`, `moves_minutes` (0 = no reminder), for the menu; after connecting and on change |
| `music` | the beat of the music that is playing (`period_ms`, `next_ms`), every 2 s; without `beat` it is over. The stage keeps the beat itself in between (`groove.rs`) |
| `take_food` | it takes the snack of `food_offered` and eats it |
| `wants_food` | it likes the snack of `food_held` or is hungry: it goes there and takes it out of the user's hand |
| `lower_leg` | puts the raised leg down; without it the figure falls over in the end |
| `play_ball` | it throws the ball; `skill` says how well it catches (`ball.rs`) |
| `fitness` | how well it does acrobatics by now (`skill`); after connecting and on change |
| `set_ride` | `clings`, `balances` or `enjoys`: how it takes it when its window is shaken |
| `set_light` | `evening` 0..1: how soft and warm the light around it is |
| `chase_pointer` | runs after the pointer for `seconds`; `swats`: shoves it away once it has it; `firefly`: after a light that the pointer leads around, which gets away twice |
| `play_rhythm` | the user clicks to the beat of `music` (`rhythm.rs`) |
| `start_game` | `hide_and_seek`, `tic_tac_toe` or `four_in_a_row`, as if chosen in the menu |
| `charades` / `charades_over` | the answers to choose from in a round of charades, those already wrong, round and score / take them away |
| `card_table` | what everybody sees of a game of cards: seats, turn, upper card, wish, stock and the `last` move, which the stage shows once for each `step`; the `hand` of the user only for the avatar's stage; without `table` the cards go away |
| `play_hands` / `hand_round` | rock, paper, scissors with the figure (`hands.rs`): both hands, words to count with, the score, and whether it was the last round |
| `toss_coin` / `roll_dice` | shows a throw the daemon has drawn (`throws.rs`) |
| `peek_from_corner` | it vanishes and looks in from a lower corner of its monitor, only the head and very large; it returns by itself (`corner.rs`) |
| `tasks` | the user's open tasks with their ids, for the menu; after connecting and on change |
| `notepad` | names of all sheets, the open one with its text and revision, the last edit of this stage in it, whether the figure `is_writing` and its last change `can_undo`; after connecting and on change |
| `show_notepad` | opens the page of the notepad |
| `drop_offered` / `drop_settled` | asks what to do with the dropped file `name`, whether the figure `can_look` at it and `can_read` it aloud / nothing is asked any more |
| `shortcuts` | names of the keys for `talk` and `layer`, which one the user is `choosing`, whether the last one `needs_modifier`, and whether the figure `is_behind` the windows; after connecting and on change, only where keys can be watched |
| `console_answer` | what a `console` command printed; the daemon hangs up afterwards |
| `weather_place` | the place of the weather or `is_located`, whether the system `can_locate`, and why a place was not taken (`not_found`, `unreachable`, `not_located`), for the menu; after connecting and as answer to the two below |
| `audio_devices` | the `outputs` and `inputs` that are there (id and name) and the ones the user chose (`output`, `input`; none: that of the system), for the menu; answers the two below |
| `album` | skills, what it fished and what it found (without a name: not yet), first times and its diary, for the menu; after connecting and on change |
| `memories` | the newest 50 memories with their ids, for the menu; answers `request_memories` and `forget_memory` |
| `talks` | the newest 100 conversations that were kept (`id`, `when`, `user`, `buddy`), for the menu; answers `request_talks` and `forget_talks` |
| `wardrobes` | per figure (file name) what the user changed about the clothes in its file; after connecting, before `avatar`. What there is to change, the stage finds in the file (`nudgeling-figure/src/wardrobe.rs`) |
| `shoe_places` | per figure where the shoes stand that it took off (desktop pixels); after connecting, before `wardrobes`, if there are any |
| `switch_garment` | the figure puts on or takes off one of its `garments`, because the user asked it to; the stage answers with `wardrobe_changed` |
| `figure_name` | the name the user gave the figure (`chosen`, nothing if none), for the menu |
| `request_portrait` | the stage is to draw the figure alone, whole and its face, without the desktop; answered with `portrait` once it stands calmly, or not at all |
| `take_photo` | the same for the album, small, with what it holds and after `after_ms`, in the middle of what it does; answered with `photo` if the figure can be seen in full within a few seconds |
| `keepsakes` | up to three things at its favourite place and where that is on the floor; on every change |
| `hold_close` | face to face it takes this into its hands (`tea`, `book`, `mirror`) or, without a `thing`, puts it away; the mirror goes by itself. Cards it holds while there is a `card_table`. Ignored at its usual place |
| `show_find` | it found this `find` (button, acorn, feather, pebble, marble, snail, clip, leaf, clover, coin, gem, star): the stage holds it out to the user on its open hand for seven seconds, also face to face; not while it plays |
| `things` | what content folders brought to wear (name, title, file, place) and which one is worn; the stage reads the GLB files itself |
| `packs` | the content folders with maker, license and how much is in them, which are on and which are broken; after connecting and on change |
| `stand_at_door` | only for a visitor: its closed door appears at the edge of the desktop; the next `move_avatar` opens it |
| `leave` | only for a visitor: goes out through its door, then its stage ends |
| `dances` | paths of the dances in content folders; the stage reads the `.vrma` files itself and picks one per dance, besides the eight the figure crate brings |
| `online_figures` | figures that can be loaded (id, title, megabytes, fan made or not), or `failed`; the menu marks those that are there already by their name |
| `play_gesture` | wave, stretch, cheer, flinch, sulk, nuzzle, yawn, rub_eyes, bow, heart, think, sigh, dance, rock, paper, scissors, raise_right_arm, raise_left_arm, raise_arms (its own right and left), point_left, point_right (of the screen), nod, shake_head, clap, shrug, crouch, jump, turn_around, push_away, fling_away, shiver, fan, shelter (hands over its head), raise_right_leg, raise_left_leg (raising a leg and arms one right after the other, or arms while it stands on one leg, the stage does both at once), push_ups, show_back (stays so for 30 s; again: turns back), face_user, turn_left, turn_right (of the screen; stays so until told otherwise), tilt_head_left, tilt_head_right, look_up, look_down, look_left, look_right (of the screen), circle_head, sway_hips, circle_hips, circle_shoulders, bend_sideways, touch_toes, wiggle_fingers, kick, pirouette, frontflip, backflip, handstand (stage chooses the view, how long it holds and whether it succeeds), handstand_front, handstand_side, cartwheel (there and back, towards the side with more room), touch_nose, finger_to_lips, touch_cheeks, touch_ears, cover_eyes, touch_head, touch_belly, touch_shoulders, touch_knees, touch_arm, touch_hands, touch_neck, touch_thighs, rub_bottom (the stage does it by itself after a fall on it), hands_on_hips, thumbs_up, victory, check_time, drink_water (raises a glass to the user and drinks with a straw), look_afar (a hand over its eyes, turned away from the screen), brush_hair (behind its ear), rest_chin (on its hand), knock_glass, breathe_glass (with a heart in the fog), stick_out_tongue, pull_eyelid, make_face, roll_eyes, facepalm, noble_laugh, poke_fingers |
| `greet_friend` | `hug`, `fist_bump`, `high_five` and the place where they touch; goes to both when a friend visits |
| `friend_board` | the board between two figures after every move, or `null`: goes to both stages, and the one whose figure moves draws it |
| `friend_ball` | a throw between two figures, or `null`: goes to both stages, each with its own role; the one of the host draws the ball |
| `show_bubble` | text + duration of a speech bubble |
| `show_sources` | what it searched the internet for, the pages found (title, address), why only the Wikipedia was asked (`problem`) and how long it stands below the bubble; 0: only in the panel; no queries: forget them |
| `search_access` | whether there is a key for the web search (never the key itself) and why the last search did not work |
| `show_note` | the same text on a `paper_plane` that unfolds into a letter, or on a `sign` on the floor; the time counts from when it can be read |
| `speak_viseme` / `stop_speaking` | lip-sync keyframes per sentence chunk, barge-in |
| `speech_beats` | small movements of hands and head (`stress`, `open`, `shrug`, `yes`, `no`, `me`, `you`, `ask`) for the words of one utterance |

| Stage → Daemon | Purpose |
|---|---|
| `hello` | stage version, pid (excluded from window lists), overlay rect, list of monitors (home first; keeps pushed windows reachable), `guest` for a visitor. Sent again when the monitors change |
| `window_contact_reached` | hands docked → daemon starts moving the window |
| `action_interrupted` | user clicked avatar / unreachable / animation failure / shutdown |
| `console` | in place of the first `hello`: the token of this run and a command of the developer console (`nudgeling-daemon send …`); answered with `console_answer` |
| `avatar_state` | anchor + screen bounds + busy + `in_menu` (only busy because the menu or the ring is open; what the user asks for there still works) + `close` (face to face with the user) + `at_ease` (there it does nothing but stand: no game, menu or gesture) + `seated_on` (≤10 Hz, on change) |
| `avatar_clicked` | button + position |
| `takes_clicks` | the pointer came to the avatar or its menu (`on`) or left them; on change and once a second |
| `seat_shaken` | `rocks`, `wild`, `thrown_off`: the user shakes the window it sits on |
| `support_lost` | the window it leaned, lay or sat on was taken away; `how`: `fell` (left out), `stumbled` or `seat` |
| `pointer_waved` | the pointer goes to and fro in front of its nose |
| `chase` | `caught` or `escaped`: how `chase_pointer` ended; `too_high`, while it goes on, after every try: it jumps for the firefly in vain, then rests |
| `rhythm` | `hits` of `beats`; `beats` = 0: there is no music |
| `dropped` | the `path` of a file or folder the user dropped onto the figure |
| `use_drop` | `how`: `look`, `read`, `note`, `task` or `nothing`, the answer to `drop_offered` |
| `edit_sheet` | the whole text of a sheet as the user typed it, the `revision` it is based on and a number for the `edit` |
| `open_sheet` / `drop_sheet` | puts a sheet on top, without `id` a new one / throws it away |
| `read_sheet` / `stop_reading` | reads a sheet or a marked `part` of it aloud / stops that; `notepad` says with `is_reading` that it does |
| `work_on_sheet` / `stop_sheet_work` / `undo_sheet_work` | a `wish` (`go_on`, `improve`, `shorten`, `tell` with words) for a sheet or a marked `part` of it / stops it / takes the figure's last change back |
| `avatar_touched` | `tap` / `stroke` / `caress` (slow, head only) / `pull` (held by a `hand` or `foot` for 0.6 s) on a `zone`: `head`, `nose`, `cheek`, `ear`, `neck`, `shoulder`, `arm`, `hand`, `side`, `belly`, `back`, `leg`, `knee`, `foot`, or `body` for anything else; a `stroke` also on `private`: hips, and the chest of a female figure (`Rig::private_zones`). `is_left`: on its own left side |
| `seat_dragged` | the user drags the figure sideways on a seat shared with a friend, `by` pixels to the right; the daemon answers both stages with `move_seat`. Alone the stage moves the furniture itself |
| `avatar_let_go` | where its seat was when the user let go of it; answered by `sit_on_window` if a window edge is below |
| `avatar_carried` | `picked_up` / `landed` + height of the fall |
| `hide_and_seek` | `counting`, `found`, `not_found`: the stage plays (`hide_and_seek.rs`), the daemon finds the words |
| `board_move` | somebody made a move on that board: who, and whether it was `plain`, `threatens`, `traps`, `blocks` or `overlooks` something |
| `board_game` | `user_won`, `avatar_won`, `draw`: a game of tic-tac-toe or four in a row beside the figure is over |
| `on_one_leg` | `stands`, `wobbles` (it asks whether it may put the leg down), `down`, `fell` |
| `on_handstand` | `up`, `failed`, `fell`, `down`, and for how many seconds it was up |
| `on_out_of_breath` | too much acrobatics: it rests its hands on its knees |
| `ball` | `caught`, `missed`, `over`: the user hit the ball back, or they stopped playing |
| `shown` | `coin`, `dice`, `hands`: the user can see now how it ended, so the figure may talk about it; `hands_over`: the game was closed |
| `add_task` / `finish_task` / `drop_task` | the user changes the list of tasks in the menu |
| `change_everyday` / `end_meeting` | switches of `everyday` changed in the menu, only the changed ones / the meeting is over earlier |
| `add_reminder` | a reminder at a time of day, once or on the days of a bit mask (bit 0 = Monday), or again and again after `every_minutes` |
| `add_appointment` / `cancel_appointment` | the user notes an appointment in the menu / deletes one |
| `start_pomodoro` | a pomodoro with a goal; without one it is `do_together` |
| `put_behind` / `hide_away` | from the ring around the figure ("Make room"): behind the user's windows or before them / put away, as with the keys |
| `choose_key` / `drop_key` / `keep_keys` | the next key pressed is for `what` (`talk`, `layer`) / no key for that / not choosing any more; answered with `shortcuts` |
| `foley` | what the figure just did makes a small sound: `step`, `hammer`, `page`, `splash`, `key`, `cup`, `cinema`, `sparkles`, `pen_line`, `pen_circle`, `disc_falls`, `disc_lands`, `card_shuffle`, `card_slide` or `knock`. Only the host reports these, with `foley` on. |
| `set_search_key` | the user's own key for the web search (empty: none); `Secret` does not show up in logs |
| `set_weather_place` / `locate_weather` | the user typed the town whose weather they want (empty: none) / wants that of wherever the computer is |
| `request_audio_devices` / `choose_audio_device` | the menu shows the devices / the user chose the one with that `id` for `what` (`output`, `input`), or none: that of the system |
| `avatar_chosen` | the user chose a model in the menu; the daemon remembers the file name |
| `wardrobe_changed` | the user took off or put on something of the figure's file: file name and all that differs from it |
| `shoes_placed` | the shoes the figure took off stand here now (it put them down, or the user moved them); without `at` it has them on again |
| `garments` | what the figure's file offers to put on or take off, what is on and what has to stay on; after connecting and on change. With what the bond and content folders brought it is the closet (`closet.rs`): the model reads it in the context of each turn and changes it with the tool `change_clothes`; plain requests ("Setz die Krone auf") work without the model |
| `figure_shown` | which file the figure is from, the name in it (`meta.name` of VRM 1.0, `meta.title` of VRM 0.x, for others the file name), a stamp that changes with the file and `height_cm`, how tall the figure is in it |
| `name_figure` | the user named the figure in the menu; empty: the name in its file counts again |
| `portrait` | the figure as PNG in Base64, answers `request_portrait` |
| `photo` / `remove_photo` | the PNG `take_photo` asked for / the user removes a picture from the album |
| `remove_diary_page` | the user removes a page of the diary |
| `reset_character` | the user takes the character of the figure back to its origin |
| `shape_character` | the user sets `traits` (percent) or writes a `story`: who the figure is; what is missing stays |
| `look_for_updates` | the user wants to know whether there are newer versions; answered in the bubble, nothing is loaded without a yes |
| `wear_thing` | the user chose one of `things`; choosing an accessory takes it off |
| `switch_pack` / `read_packs` | the user switches a content folder on or off / wants the folders read again (`packs.rs`, `Shelf`); lines, dances and things change at once, what is off is a fact in the memory |
| `request_online_figures` / `load_figure` | the user opened the page with more figures / wants one: the daemon fetches the list of `otakusoul-data`, asks with size, maker and licence, loads the file into `<data>/avatars` and answers with `avatar` (`more_figures.rs`). Only single `.vrm` files from below that address without an adult mark count, checked by size and SHA-256; redirects are not followed |
| `food_held` | the user has a snack of the menu in the hand (`treat.rs`); answered by `wants_food`, or by nothing |
| `food_offered` | the user brought it a snack (`apple`, `cake`, `onigiri`, `tea`); answered by `take_food`, or it says no because it is full. Without a daemon, or while it eats, the stage serves it at once |
| `avatar_fed` | snack from the menu (`apple`, `cake`, `onigiri`, `tea`), sent once it is eaten up |
| `confirmation_answered` | yes or no to `ask_confirmation`; `for_session`: until the program ends |
| `change_settings` | switches changed in the menu (`nudgeling-stage-ui`); only the changed ones, sliders once the user pauses, answered by `stage_settings` |
| `charades` | the user chose an answer, wants a hint or stops |
| `card_move` | the user plays a card, draws, passes, wants another game or leaves; `step` is that of the table they saw, an old one does not count |
| `do_together` | something from the menu: timer, cancel an alarm, pomodoro, rock-paper-scissors and the hand the user clicked, coin, dice, guess a number, charades, dance, playing ball, chasing a firefly, clicking to the beat, a pastime, inviting a friend |
| `request_memories` / `forget_memory` | the user opens the list of memories / deletes one of them |
| `request_talks` / `forget_talks` | the user opens the kept conversations / deletes the one with this `id`, or all without one |
| `quit_requested` | "Beenden" in the menu, once the user said yes to the figure's sad question (the stage asks it itself, with the figure's large head in a corner; without an answer in 20 s it stays): the daemon shuts down |
| `user_text` | chat input; `/…` runs console commands |

---

## 4. Killer feature: physical window push/pull

### Phase protocol

```
 Daemon (ActionRunner)                         Stage (interaction.rs)
 ─────────────────────                         ──────────────────────
 validate: caps, not maximized, clamp target
 push_window{rect,dir,dist,dur,effort} ──────▶ APPROACH: walk (floor) / float (window above floor)
                                                         to edge ± reach, facing the edge
                                               DOCK:     blend hand IK 0→1 onto edge (2 contact points)
            ◀────────────────── window_contact_reached
 interpolator 60 Hz:
   SetWindowPos(async) each tick
   window_moved{rect,progress,velocity} ─────▶ STRAIN:   body glued to edge (window = source of truth),
   drift check every 6 ticks                             lean ∝ effort·speed, `strain` expression
 release_window{outcome} ────────────────────▶ RELEASE:  IK 1→0, relax, `happy` on success → IDLE
            ◀────────── action_interrupted (any time; user click, unreachable, 8 s approach timeout)
```

* **Headless mode:** with no stage connected the daemon skips approach/dock (useful for tests and `demo-push`).
* **Timeouts:** contact 10 s (daemon), approach 8 s (stage). Both always end in `release_window`.
* **One action at a time** (`ActionError::Busy`).

### 60 Hz interpolator (`interpolator.rs`)

* Measured on Windows 11: 90–91 ticks per 1.5 s move (59.6–60.3 Hz).
* Position = pure function of **elapsed wall time** → Windows timer jitter (≈15.6 ms) or
  stalls never change total speed; `MissedTickBehavior::Skip` drops late ticks instead of bursting.
* Easing `Struggle{effort}`: `smoothstep(t − a·sin(2πkt)/(2πk))`, `a = 0.85·effort`, `k = 3` —
  three visible "shoves", provably monotonic (never moves backwards), exact endpoints.
  The stage derives the strain pose from the streamed `velocity_px_per_s`, so body
  effort is synchronous with the real window.
* **Drift check:** every 6 ticks the real position is read back; if it diverges beyond
  a speed-dependent tolerance (user grabbed the window, elevated window ignoring
  moves under UIPI) the push aborts with `WindowNotFollowing`.

### Win32 specifics (`nudgeling-desktop/src/windows`)

* Per-monitor DPI awareness v2 at startup → physical pixels, the same as in the stage.
* Visible frame via `DWMWA_EXTENDED_FRAME_BOUNDS`; moves compensate the invisible
  resize border (verified: frame x=249 vs outer x=240).
* `SetWindowPos(… SWP_ASYNCWINDOWPOS | SWP_NOACTIVATE | SWP_NOZORDER)` → a hung target
  window can never block the daemon; focus is never stolen.
* Filters: invisible, minimized, DWM-cloaked (other virtual desktops/UWP), tool windows,
  `WS_EX_NOACTIVATE`, shell classes (`Progman`, `WorkerW`, taskbar), excluded pids (the stage).
* Maximized/minimized windows are refused (`WindowStateRefused`), elevated windows yield
  `AccessDenied` or are caught by the drift check.
* **Side by side** (`arranging.rs`, tool `arrange_windows`, errand `Arrange`): only when asked. Two to four windows of one monitor share its work area
  (`DesktopAdapter::work_area`); each goes to the field that costs all of them the shortest way, as `InteractionKind::Place`, one after the other. A maximized one gets its normal size first.
  If the user steps in, the rest stays where it is.
* **Landing** (`ActionRunner::dips`, only with `nudges_windows`): a window on which the figure sits down goes 5 px down and back within 260 ms, at most every 20 s. Before each step
  it has to be where it was last put, and no button may be held; otherwise it is left alone.
* `TestWindow`: daemon-owned window with its own message loop, used by `demo-push` and tests
  so development never touches the user's windows.

### 4.1 Sitting on windows (`perch.rs`)

* Let go above a window by the user, it lands on the first free edge below (`Percher::catch`), also if
  its legs hang up to 90 px below it already; otherwise it falls to the floor.
* The daemon picks the seat: a free stretch of a window's upper edge with room for the body above and
  the legs below, not under other windows, away from the window buttons and preferably not on the
  active window, unless the user asks it to sit or climb somewhere: then the active one comes first (`active_first`). The window itself is never moved.
* The stage walks below it, jumps up (it catches the edge of a high window with its hands, hangs and pulls itself
  up) and names the window in `avatar_state.seated_on`. While the user
  moves the window the daemon streams `seat_moved` (up to 60 Hz).
* It gets up when its time is over or the window is closed, minimized, maximized, covered at the seat or
  pushed against the top. If the stage leaves by itself (picked up, pushing, walking), it just stops
  reporting `seated_on`.
* Instead of sitting all the time it walks around up there (`explore_window`): `Percher::explore`
  picks a corner with free air beside it and room to stand, `Needs::dares` decides by mood
  whether it stays (tired) or gets down (curious). Up to 420 px it jumps, or climbs now and then;
  higher up it climbs down the side of the window or, rarely and rather when it is playful, hammers
  in a peg and abseils. When its time is over it comes down this way too; it only hops if no
  corner is free. `seated_on` stays set until it is down, so the daemon keeps following the window.
  `LedgeTrip` is the timeline (pure), `Rope` the rope (Verlet), `AbseilKit` shows peg, hammer and
  rope. Meanwhile the stage window is as tall as the rope is long. Console `explore [down|jump|climb|rope]`,
  end-to-end `demo-sit --down <way>`.
* Idle life sits down to rest or look around; console `sit [title]` / `stand`, voice tool `sit`,
  end-to-end test `demo-sit` (`--dropped`: let go above it).
* **Hops**: sitting on a window, idle life sometimes looks for another free edge nearby (`find_hop`) and `Percher::hop` sends an
  ordinary `sit_on_window`; the stage then makes a higher arc.
* **Dropped files** (`drops.rs`): figures and content folders are copied, never over something that is there, and only the kinds
  of files that belong to them. For a text, a document (read by `files::document`) or a picture the figure asks what to do (`drop_offered`, forgotten after a minute): look at
  it, read it aloud (`aloud::pieces`, the first 20,000 characters), put it onto the notepad or make tasks of it. While its eyes are
  closed, Windows reads the words in a picture (`nudgeling_desktop::read_picture`, `Windows.Media.Ocr`; other systems: not supported).
  Reading aloud always takes that way. Lists are read without a model, everything else goes to the model on this
  machine in a request without tools; the answer reaches neither the conversation nor the diary. Nothing dropped is run, moved or changed.
* **Hand-off** (`relay.rs`): when the figure changes, the old one waves and fades, then the new one steps in and waves.
* **Lying and leaning** (`perch.rs` `How`): `sit_on_window` with `lies` puts it on its belly, which needs a longer edge.
  `Percher::lean` finds the nearest side of a window that is there at the height of its back or shoulder, with free floor
  beside it (`find_side`), and sends `lean_on_window`. A window that comes closer pushes it along; one that goes away more
  than 8 px, is minimized, maximized or closed sends `leave_seat` with `window_gone`, and `Controller::lose_support` lets it
  fall over as a ragdoll and answers `support_lost`. Standing it keeps its balance (`stumbles`, `stumble.rs`) unless the window
  goes faster than `Companion::steadiness`, which skill raises and tiredness lowers; the speed is measured over 48 ms. The poses are in `nudgeling-figure/src/lounge.rs`, the way there in
  the stage's `lean.rs`. Who starts a pastime sits up or gets up first. `lie_on_floor` puts it on the floor or taskbar, without a window: on its belly, flat on its back or belly, on its side (`repose.rs` of the figure;
  `hoop.rs` presses wide skirts against the body for that), or on a mat
  (`mat.rs`) to meditate or do yoga (`yoga.rs` of the figure: a list of poses, blended by time). Console
  `rest <belly|ground|floor|beside|flat|front|side|away|meditation|yoga>`.
* **Low windows:** down to 100 px above the lower screen edge it hops up. Where its legs would go through the floor it sits
  cross-legged, and lets them hang down as soon as the window is higher. Fishing needs 190 px.
* **Ladder** (`ledge/ladder.rs`, `controller/ladder.rs` of the stage): now and then, or when asked, it climbs onto a window
  that is at least 1.35 of its heights above the floor and has room beside a free corner (`find_ladder`). The higher the window, the steeper the ladder. Where there is no room to stand on the window
  it takes the left corner and sits down straight from the ladder, right beside it (`seat_by_ladder`, `LadderClimb::sit_over`). It pulls the ladder out
  and lets it tip against the corner. Asked to climb onto a window (`climb_onto_window`) it takes the ladder wherever it fits and jumps otherwise (`Percher::window_to_climb`);
  a seat it is sent to while it lands waits until it stands (`NextSeat`). The ladder is a falling rod that only the window holds: moved a little it leans over more,
  beyond 38° it slips, pushed past upright it tips over to the other side, and without the window it falls. At about 49° the
  figure lets go and goes on as a ragdoll with the speed it has there; the stage reports `support_lost`. Console `ladder`.
* **A seat that is gone**: if the window it sits or lies on is closed or minimized, `Percher::drops` looks for an edge below and sends
  `sit_on_window` right after `leave_seat`; the stage catches the fall there. Only a drop by the user's hand reports `landed`.
* **Walking** (`body/stride.rs`, `controller/locomotion.rs`): it picks up speed, brakes so that it stops exactly at its target, and brakes first before it
  goes the other way. The clip of the steps follows the present speed. Before a longer way it turns there for 0.25 s; `hurry_to` leaves that out.
* **Dragged windows** (`life/drag.rs`, setting `follows_windows`, only while it is lively): a press of the button on a window starts a
  look at the frame of that window until it is up again. Moved far enough, the figure may run after it (`Companion::follows_window`, at most
  every 5 minutes) and hops on when it rests. If the figure stands in the gap between that window and another one and the gap gets
  narrower than 62 % of its height, both edges go to the stage, whose `squeeze.rs` braces the hands and squashes the picture
  (`Rig::set_squash`). It ends with more room, with hardly any, after 20 s, or 6 s after the button is up.
  Behind the windows (`is_behind`), and in front of them with `shoved_in_front`, a dragged window also shoves it along (`Shove`, `shove_aside`; its feet go along, `Controller::step_along`) and presses it against the end of the desktop. Only without any room left
  it stays where it is, and the window covers it, or passes behind it, until it has left it once. Without
  `primary_button` (Linux) nothing of this happens. No title is read and nothing is kept.
* **Shadows and light**: `shadows.rs` puts soft ellipses (`PropShape::Soft`) just behind the figure where it touches
  something; `light.rs` turns `set_light` into the lights of the renderer and lights a lantern beside whoever reads in the
  dark. The daemon takes the hour and, on Windows, whether apps are set to dark (`DesktopAdapter::prefers_dark`).

### 4.2 Carrying and ragdoll (`nudgeling-figure::ragdoll`)

* On its own furniture (`Pastime::can_slide`, `Bedtime::can_slide`) dragging does not pick it up: `Touch` slides it sideways with the furniture,
  which stays on the monitors whose floor is at the same height (`Layout::slides_by`), and the activity goes on. Pulled up by more than a third
  of its height (`OFF_SEAT_SHARE`) it comes off and is carried, which ends the activity. Face to face half the height
  of its head is enough (`lifts_from_close`): it has its usual size again and hangs from where it was grabbed.

* With `ragdoll_falls` off (default) it dangles upright like a pendulum and lands on its feet; the
  following is with the switch on (menu or `ragdoll on`, stored in the memory database).
* Grabbing the avatar picks the nearest of hands, feet, head, shoulders, hip joints and collar; the rest of
  the body dangles from it. The body is a small Verlet simulation of 12 points (120 Hz, no physics engine).
* Let go it tumbles to the floor and then gets up.

### 4.3 Peeking and making room

* `Percher::peek` picks a free edge (`Lookout`) of a window that hides the figure: high enough to stand behind it, or down to the floor. It sends `peek_over_window`
  (again when the window moves). It peeks to get attention, when it is asked to, and now and then instead of sitting down. The stage (`controller/peek.rs`)
  walks around the window and goes behind it, jumps up or ducks, takes hold of the edge with one hand after the other, pulls itself up, looks over with its eyes only, and
  at last rests on its folded arms; only then it reports the window as its seat. The overlay stays in front of all
  windows: the renderer leaves out what the window covers (`Renderer::hide_behind`), and clicks there go to the window.
  Hide and seek uses the same way: while the stage counts, the daemon may send `peek_over_window` (`Life::hides_behind_window`); then it is behind that window at once, and only
  its hands and eyes come up (`hide_at`) until it is found. If the window goes, it is found too.
  Only fingers are seen before it: `Over` tells where the hands are and how far in front of the body the window stands, and a plane at that depth (`edge.wgsl`) covers the rest.
* `InteractionKind::Squeeze` looks like a push to the stage, but only the pushed edge gives way (`set_window_rect`).
  `ActionRunner` remembers the former size and gives it back, unless the user changed the window meanwhile.
* A squeezed window is noted in `<data>/narrowed.json` before it is touched and while it moves (`narrowed.rs`, own thread). After a crash the next
  start gives it its size back, but only if handle, process, start time of the process and program are the same, it is not maximized and its
  frame is exactly the noted one (in the middle of the push: only the pushed edge at most 24 px further in). Otherwise the note is dropped.
* `Corner` in the stage shows only the head, very large, in a lower corner. The figure is the same, drawn at a larger scale
  and tipped over, with its feet far below the screen; `Space::pin` keeps the window over the corner meanwhile. The daemon
  hears that it is busy at its old place. `Companion::take_idle` has the idea, at most every 40 minutes. A click or
  anything more important sends it back at once. "Beenden" uses the same corner, and there it waits for the answer.

### 4.4 Desktop icons

* `desktop_icons` and `icon_picture` ask the shell (`IFolderView2`, `IShellItemImageFactory`) for names, places and
  pictures. `Life::play_with_icon` picks one that no window covers and sends its picture
  (`play_with_icon`); `IconPlay` in the stage moves the copy, egui draws it. Names stay on the machine.
* `place_icons` gives icons another place (`SelectAndPositionItems`, position only), nothing else; refused where Windows arranges them
  itself. Only the prank uses it (`life/mischief.rs`): the way back is stored (fact `moved_icons`) before anything moves, and what
  really moved afterwards. They go back after 20 minutes, on request, when pranks are switched off, at the end and at the next start,
  except those the user moved since.
* `primary_button` and `hit_at` notice a short click on the free desktop or, with Ctrl held, the title bar of a window, its buttons left out (`Knock`), polled with the
  pointer. Without Ctrl people only move or enlarge the window, and the figure would sit in front of their work. Nothing is hooked, kept or logged but the kind of spot.

---

## 5. Stage (`nudgeling-stage` and the crates it uses)

* **Behaviour** (`Stage`): takes messages, pointer and time, moves the figure through the `Rig` trait and says where the
  window has to be. It knows neither window nor card, so tests and the example `shots` play whole scenes without them.
* **Program** (`app/`): `window.rs` runs winit's loop: connection → behaviour → window → UI → picture. It sleeps until the
  next frame (`Stage::frame_time`, longer when nothing happens). `headless.rs` does the same without a window.
* **Board games** (`stage/boards.rs`): the UI owns the rules, move timing and accessible buttons. Each frame the stage
  projects the same grid into world space for the easel or tabletop, steers the hands through the rig and draws the
  marker from the posed hand to the current stroke. Discs drop behind a perforated front plate.
* **Files:** GLB, also with the VRM 0.x or 1.0 extension. Plain files say who is who by bone names and custom properties
  (docs/FIGURES.md). Textures are halved down to 1024 px, points no triangle uses are dropped. A damaged file is refused, never a crash:
  `check_ranges` looks whether all data lies in the file, and `load_bytes` catches what the library panics at.
* **Order in the figure** (`Avatar`): clips with cross-fades → breathing, gestures, posture → IK (two bones per limb, look-at,
  spine lean) → passing over (`passing.rs`: if hands, feet or head would jump from one frame to the next, what is left of the
  old pose fades out) → constraints → springs (hair, clothes). Clips are VRM Animation files (`.vrma`), retargeted per bone with
  `tgtParentRest⁻¹ · (srcParentRest · q · srcRest⁻¹) · tgtRest`; the built-in ones are in the program itself.
* **Standing, walking, gestures** (`stance.rs`): over the idle clip the weight goes from one leg to the other every few seconds,
  with small steps when it turns. `goes_along` says what hips, knees and chest do during a gesture of the hands; the feet stay
  on the floor by IK. While it walks, `Ik::stride` (`ik.rs`) turns hips and shoulders against each other and loosens the arms.
* **Faces** (`Faces`): all expressions add up per shape, color and texture place, after the file's rules about which one
  switches blinking, gaze or mouth off. The gaze comes from the IK of the same frame, as turned eye bones or as expressions.
  `Pose::materials` carries what faces and time (`Flows`, MToon's moving textures) change; the renderer uploads only the
  materials that differ from the last frame.
* **Wings** (`wings`, today only Snowwhite's `snowwhite::Costume`) play the clips `Wings_*` of the figure's own file: beating while it
  floats, jumps, is carried or works in the air (`Rig::set_airborne`), gliding while it falls, folded while it sits, lies, walks,
  climbs, pushes or hugs, and now and then while it just stands. Files without the clips keep the soft idle stroke.
* **Without a usable file** a simple figure built in code (`placeholder`) goes through the same clips.
* **On a phone** (`nudgeling-mobile`, app in `mobile/`): `Room` gives the stage one monitor without windows, wide enough for bed and
  sofa. The screen shows its middle, as finely as it can; for furniture (`Stage::scene`) the picture steps back, and `Stage::show_only`
  tells the stage what is in sight. The stage is built without its feature `window` (no winit); bubble, food and hearts are still drawn
  by `app::front`, not by the app. `backdrop` in `nudgeling-render` lays the
  picture on a background; for the Holo-Pod that is black, and the picture is turned over. Everything runs on one thread, which the
  app owns; the bridge passes no pointers to the room.
  A finger that taps touches, one that slides strokes, one that rests for 0.35 s takes hold.
* **Its small life on a phone** (`nudgeling-mobile::life`) does what `life.rs` and `pastimes.rs` of the daemon do, with the same `Companion`
  and `MoodEngine`, as far as that needs no windows, no language model and no voice. `nudgeling-brain` is used without its feature
  `models` (providers, memory database, tokio). `Companion::set_on_phone` swaps lines that speak of mouse, menu or windows
  (`lines/phone/`) and wishes it could not be granted there. The clock is handed in, so tests let a day pass in a moment. The app keeps
  the `CompanionState` as JSON; one that cannot be read is put aside, not overwritten. This is no second daemon: it
  neither thinks nor speaks by itself, see the next point.
* **Phone and computer** (`nudgeling-link`, `devices.rs` in the daemon, `home.rs` in `nudgeling-mobile`): there is one figure.
  * *Who leads:* while it is on the phone it counts as hidden on the computer, so nothing starts there by itself and the stage is off. The
    phone moves the body and counts needs and bond (`Companion::set_led_elsewhere`); the daemon answers, and passes on those messages for the
    stage that concern the body (`is_for_device`). An alarm rings where the figure is; without a connection it comes home for that.
  * *Moving:* `leave` sends the figure to its door, the stage answers `left`; back it starts with `--at-door` and comes in. The room on the
    phone uses the same door. If the phone is out of reach, the figure still comes with what was known last.
  * *Meeting again:* `Hello` and `Welcome` settle where it is (the later move counts) and join both bonds: what one side gained since the last
    time is added (`companion/travel.rs`). Needs and mood are those of the side that had the figure. Alarms, tasks, diary and memories
    never leave the computer.
  * *Voice* (`Output` in `audio.rs`, `sound.rs` on the phone): the computer makes it as always, with its emotions, and `Speaker::goes_to` sends
    it to the device with the figure instead of the loudspeakers. The phone keeps the same queue (`Playlist`), which the thread of its
    loudspeaker empties, and answers `Played` when a clip is really heard; only then come the lip-sync and what else waits for the start.
    A lost connection counts as the end of every clip, so no talk hangs. If the figure is on a phone that is out of reach, it is
    silent; answers of the last ten minutes can be read when the phone is back.
  * *Ears:* the microphone of the phone is open only while the user opened it, the app is in front and the figure is there; the daemon throws
    away any other sound. It goes through the same speech detection and recognition, needs no name, and may interrupt only
    if the phone cancels its own echo (`cancels_echo`); otherwise the figure does not listen while it speaks. Nothing is recorded.
  * *Its file* goes over in pieces with a checksum and can be continued. The phone keeps it as long as that figure lives on the computer.
  * Tried without a phone: `nudgeling-daemon run --headless --devices 127.0.0.1:47811` and the example `phone` of `nudgeling-mobile`,
    which can also ask a WAV file aloud and keeps what a loudspeaker would play.
* **Bridge to the app:** a handful of plain functions (JNI, C) that pass numbers, names of buttons and JSON (`Life::news`). A generator
  such as UniFFI would add a build step and a runtime for a dozen functions of which none passes an object.
* **Picture** (`nudgeling-render`): forward renderer, one shader for toon (MToon's parameters) and PBR surfaces, outlines as
  a second pass, 4x multisampling, one sample with "Sparsame Grafik". Skinning on the card, face shapes on the processor.
  The result has **premultiplied alpha** in a target without sRGB conversion; egui draws on top of it.
* **Transparency on Windows:** only DirectX 12 with a DirectComposition swap chain (`DxgiFromVisual`) offers premultiplied
  alpha; Vulkan does not. The window has no redirection bitmap, otherwise Windows shows black.
* **Overlay window:** just large enough for every pose, bubble and menu; it moves with the figure across all monitors
  (`--screen=N` keeps it on one). It starts on the primary monitor, or on another one if a fullscreen window covers that:
  for every start the daemon asks `fullscreen_windows` (also windows without the keyboard) and passes them as `--avoid`. It stays hidden until the first picture. Class `NudgelingStage`, by which the daemon
  knows it.
  A change of its size can show the old picture at the new place for one frame. So it only grows while it has to show more than the figure (`Follower::aim`), the ladder
  reserves its whole way in advance (`Space::needed_at`), and a new size is set right after the picture that belongs to it, just behind a composition of the desktop (`changes_size` in `app/window.rs`).
* **Clicks:** what the figure covers is its silhouette (`BodyShape`: convex pieces around every bone, drawn into a
  `ClickMask` of 8 px cells) and the open panels of the UI. The stage compares it with the pointer in every frame and
  switches `WS_EX_TRANSPARENT` on its window. The window has to be layered for clicks to reach other programs. The daemon
  can do the same (`set_overlay_takes_clicks`); both use the same bits.
* **Hand:** where the silhouette takes the pointer and nothing lies above it, `Caress` turns the pointer into a hand: its angle
  comes from the place on head or body, its fingers from the way it strokes. The UI paints it and hides the pointer of the system.
* **Place of menu and cards** (`panel_place.rs`): beside the figure until the user takes the panel at its head; then it stays there until it is closed, or the
  game ends. Face to face the window cannot grow, so it stays on that monitor. It always fits
  between the top of the monitor and the taskbar (`UiInput::screen`). The window of the stage grows for it (`Space::show_this_too`), and shows the whole
  monitor while it is held.
* **UI** (`nudgeling-stage-ui`): sized for a monitor at 100 % and scaled for the one the figure is on.
* **Ring** (`radial.rs` of the UI, `ring.rs` of the stage): a right or middle click opens it around the figure, with the text
  field (`talk.rs`) below; only its buttons and that panel take clicks. What needs more room opens a page of the menu, whose
  "back" leads to the ring again. The stage closes it after 8 s without the pointer, 45 s after something was typed, or for a click elsewhere, which it sees from the
  pointer and buttons of the system (not on Wayland). Behind the windows and hiding are `put_behind` and `hide_away`.
* **Height of the settings**: two thirds of the screen, 440 to 700 points (`settings_height`). From 600 points on, the side lists the groups of the open area, too (`Page::groups`).
* **Settings** (`menu/settings.rs`, `menu/side.rs`): six areas beside a column with the face of the figure (`Request::TakeFace`, drawn once when
  they open). Every setting asks `Search::wants` before it draws itself, so a search shows the settings themselves. A help text with a line
  break is short up to there and unfolds the rest; what the user agrees to (`ALWAYS_WHOLE`) is never shortened.
* **Wayland** lets no window choose its place, so there the overlay covers one monitor **minus 1 px in height** (avoids
  exclusive fullscreen, which would break transparency). Not tried yet, neither is X11.
* **Monitors:** `Layout` knows each monitor's rect and floor line (top of the taskbar).
  Monitors that touch side by side form a walkway; where their floors differ the avatar floats
  along a short ramp on the monitor with the deeper floor, never through the invisible corner.
  Stacked monitors are reached by floating, teleporting or being carried. The layout is checked
  every 2 s, so plugging or rearranging monitors needs no restart.
* **Screen ↔ world:** perspective camera on +Z looking at the plane `z = 0` of the figure, where a
  pixel always maps to the same world point. The camera follows the figure and its frustum is shifted the other way, so
  it is seen from the front everywhere instead of being distorted at the edges of a wide desktop.
* **Lost card** (driver update, unplugged): the stage opens the card anew, at most five times; then it ends and the daemon
  starts it again.

---

## 6. Brain

### LLM routing (`nudgeling-brain::llm`)

* `LlmProvider` (async-trait, object-safe) streams `LlmChunk`s (`text_delta`, `tool_call`, `done`).
* `LlmRouter` filters by requirements derived from the request (vision → image parts,
  tools → tool specs) and orders by `RoutingPolicy`: `local_only`, `prefer_local`, `prefer_remote`, `fastest`
  (smoothed time to the first piece of an answer; whoever was not asked slowly gets another chance) or `cheapest`
  (configured prices, the local model costs nothing). It waits for the first piece: a provider that is
  `Unavailable` (gone, 429, 5xx), breaks off before it said anything or takes longer than `patience_secs` makes way
  for the next one, and counts as slow for `fastest`. A refused request (wrong key, bad input) does not.
* ✅ `OpenAiCompatibleProvider` (`nudgeling-brain::openai`): streaming `/v1/chat/completions`
  via `reqwest`, images as data-URL parts, decoded by `sse::StreamDecoder` (ported from
  OtakuSoul's `otakusoul-stream`, relicensed to MIT by its author): UTF-8-safe line splitting,
  reasoning (`reasoning_content`, `<think>`) kept out of the spoken answer. An `error` in the middle of a stream ends the answer as failed.
  Remote models get no temperature and 4096 tokens on top of the answer's for reasoning, as below; the limit is called
  `max_completion_tokens` at OpenAI and Azure, whose reasoning models refuse `max_tokens`, and `max_tokens` everywhere else.
* **Proxies**: a proxy from the environment (`HTTPS_PROXY` …) is only for servers elsewhere. Requests to this machine (language model, embeddings,
  voice, transcription, health checks) never take it, or the conversation would leave the computer.
* 🟡 `AnthropicProvider` (Messages API) and `GeminiProvider` (`streamGenerateContent`), both over plain HTTP
  (Anthropic's Rust SDK is in beta and needs a newer Rust than our minimum) and only tested against servers in the
  test. No temperature (both
  refuse or ignore it by now); reasoning counts towards the token limit, hence 4096 tokens on top of the answer's.
  Reasoning blocks are not sent back; Gemini's `thoughtSignature` is, as `ToolCallRequest::signature`, because it
  refuses the tool result otherwise. Answers cut off at the limit run no tools. No redirects: the key would go along.
* 🟡 Remote models (`[remote]` and `[[remote.more]]` in `voice.toml`), `local_only` by default. Every further model
  has a key of its own by the name of its server, so no provider gets the key of another.
  `RoutedProvider` asks it if the local server does not start or answer. `https` only; the key comes from the
  system's password store (`set-key`, `api_key.rs`) or an environment variable, never from a config file, and is
  not logged. It gets the conversation, the recalled
  memories and tool results, but never a picture. The turn in which the buddy looks at a window is finished by
  the local model; only what it said about the window is part of the conversation afterwards.
  Reading ahead and warming the cache stay local. Tested against a server in the test only, not yet against
  a real provider.

### Without a language model ✅

Language model, voice and ears start on their own (`voice.rs`); each may be missing (`llm.enabled = false` in `voice.toml`,
nothing configured, or it failed). What the user says then goes to `Reflexes` (`reflexes.rs`): fixed phrases in German and
English for timers and alarms, pomodoro, time and date, movements and pastimes (`body.rs`), rock-paper-scissors, number
guessing, coin and dice, praise and scolding. Appointments and what repeats are read in the same two languages (`datebook.rs`); goals, "done",
staying on the monitor and the modes in all ten. Everything else gets a line that says what it understands.
More of it stands in modules of its own, all in German and English and only for sentences that begin the right way:
- `errands.rs`: opens programs, pushes and resizes windows, lists them, notes a line on the notepad, reads the top sheet aloud,
  remembers, finds and forgets what the user said, looks things up in Wikipedia (`song_info::Library`, only if looking up is allowed).
  It calls the same tools as a model does (`VoiceTools`), so the questions before a risky step and the private mode count here too.
  Names of programs and windows are also found by their sound (`apps.rs`, `sound`): spellings of the same sound become the same letters.
- `showing.rs`, `watching.rs`: see "Inside windows" below.
- `reckon.rs`: sums, percentages, units, days until a date and weekdays.
- `parlour.rs`: quiz, riddles and stories in which the user decides; the texts lie in `parlour/`.
- `cooking.rs`: goes through a recipe step by step (`Kitchen`), with timers as ordinary alarms; ten recipes lie in `cooking/`, the model hands over
  others with the tool `cook_along`. While they cook, the recipe and the step stand in the context note.
- One alarm can be cancelled by its time, its words or its place; if several fit, it asks which one.
- If a sentence is only near a known one (`hearing::near`), it asks "Do you mean …?" and takes "yes", "the second" or the words themselves.
- `gist.rs`: with an embedding model it also understands by meaning. All example phrases and some sentences about other things get their
  place once at the start; the nearest meaning counts only with a clear lead. What would do something is asked back first.
Without a model `companion/hearing.rs` helps out in all ten languages: it compares the sentence with about 60 meanings and their example
phrases (`hearing/*.txt`), by shared words and parts of words, rare ones counting more. No model, no graphics card. Below a clear
match it stays silent rather than guess. New phrases go into the text files. With a model the same reflexes act at once
and the model only finds the words; if it fails or stays silent, the fixed line answers. Without a voice the words stand in the bubble.

### Conversation pipeline ✅ (Windows, verified)

```
mic (cpal, 16 kHz) → Vad (Silero) → Recognizer: Whisper in CrispASR (/v1/audio/transcriptions) or TinyASR → hearing::accept (noise or user?)
   → Conversation::respond: system prompt = persona + mood hint + recalled memories, history (up to 24 turns)
   → llama-server stream → SentenceChunker (abbreviation-aware; first chunk may end at a comma)
   → speakable() (drops *actions*, emojis, markdown, a dash alone at either end) → CrispASR TTS (Qwen3-TTS, mood → style), in pieces of 0.64 s
     (a sentence that takes far longer than its letters can is cut off: the voice has lost the text, `tempo::longest`)
   → Speaker queue (cpal) ── on PlaybackEvent::Started(clip) ──▶ speak_viseme{frames} to the stage
barge-in: louder VAD threshold while speaking → TalkOver: lower the voice → words for more than about 2 s, or "stop", "wait", its name? → interrupt(): stop audio, stop_speaking,
   cancel stream; a noise or a few words → as loud as before, and `Asides` answers the words once it has finished
   (mere agreement such as "yes, right" only if it ends right then)
```

* **Another device** (`audio.rs`, `keep_open`): Windows ends a stream when its device goes or the user chooses another one.
  The thread that owns the stream then opens the new default device, trying once a second until there is one. Clips that wait are
  converted to its sample rate. After 3 s without any device they pass unheard at their normal speed, because the conversation
  waits for their end. Microphone and beat listener do the same. Tested without devices.
  Without any device at the start speakers and microphone begin all the same and look on. `DeviceChoice::is_there` tells whether
  there is one: until then the figure writes into its bubble, and `voice_status` says `failed` with the problem `no_speakers`.
* **Chosen devices** (`devices.rs`, `audio_devices.rs`): speakers and microphone can be chosen apart in the menu, because Windows often
  leaves the microphone as it was when the speakers change. While the chosen one is away that of the system stands in, and it is
  looked for every 3 s. The choice stands in the fact table (`audio_output`, `audio_input`).
* **Unfiltered microphone** (`RawMicrophone` in `nudgeling-desktop`, setting `raw_microphone`, off at first): cpal cannot ask WASAPI for the sound
  before the effects of the driver, so this stream is our own (`AUDCLNT_STREAMOPTIONS_RAW`). If the driver refuses, the usual one is opened.
* **Small sounds** (`nudgeling-voice/src/foley.rs`, `foley.rs` in daemon and stage; off at first, volume of their own): steps, hammer, pages, splash,
  keys, cup, TV intros, the pen of tic-tac-toe and the discs of four in a row are computed from noise and dying tones, each time a little different. The stage tells the moment (`foley`), a step when the other
  foot becomes the higher one. The daemon leaves it out in the quiet hours, while the figure is hidden, muted or talks, while the user holds the key to talk and
  in full screen (`may_sound`); pen and discs are also heard while it talks, since it comments on the moves. They have an output stream of their own, opened by the first sound and closed 20 s after the last, so queue, clip
  events and lip-sync of the voice know nothing of them. The speech detector does not take them for a voice (test), and the music sense ignores the level meanwhile.
  To listen: `cargo run -p nudgeling-voice --example foley -- <folder>` writes WAV files.
* **Pace** (`stretch.rs`): the speech server knows no pace for these voices, so WSOLA stretches its audio piece by piece at the same pitch, 75 to
  130 %. Lip-sync is made from the stretched audio.
* **A voice per figure** (`figure_voices.rs`, fact `figure_voices`): voice and pace in the settings are those of the figure on screen. With
  `figure_shown` they change to what was chosen for that file; a new figure takes over what is set.
* **Servers** (`servers.rs`): llama-server and two CrispASR instances (TTS, STT) start in
  parallel as child processes on loopback ports (`kill_on_drop`, logs in `<data>/logs/`), or an
  already running server is used when no executable is configured. The model is started without thinking
  (`LLAMA_ARG_REASONING=off`): with it Gemma 4 12B needed 3.8 instead of 0.8 s to the first sentence and 4 of 10 answers
  stayed empty; a server that already runs keeps its own setting. Gemma still wants to begin its thoughts when it may call tools and then
  often repeated only `<|channel>thought` up to the limit (21 s, then no answer), so `openai.rs` forbids that token right after a question. After the
  result of a tool it must stay allowed: without it the model says nothing. Measured on 2027-01-02 with `search_trial.rs` (32 questions, three
  times each): 16 of 96 wrong before, none or hardly any after, and the whole run took 92 instead of 322 s. They and a stage started with
  `--stage` end even when the daemon is killed (`child.rs`: job object on Windows, parent death signal on Linux). Config: `<data>/voice.toml`
  (template written on first start; llama.cpp/CrispASR paths auto-detected from an OtakuSoul
  install).
* **Too little graphics memory** (`card_room.rs`): before servers start, what their models need is compared with what is free on the card:
  the size of the files and a fixed amount per program for context and scratch space, as measured (at most 5 % off with the sets of the setup).
  If that does not fit, it waits up to 6 s (20 s after a game or an update), then voice and ears get their place first
  and the language model as many layers as are left room for (`-ngl`, number of layers from the head of the GGUF file); what does not
  fit at all runs on the processor (`--no-gpu`). The figure says so, and `voice_status` has the problem `little_memory`. If the system does not
  tell how full the card is, there is more than one real card or it has less than 3 GB, everything goes to the card as before.
  Tried on 2027-01-02 with a card of which another model held 12.7 of 24 GB: everything started, with 43 to 47 layers of the language model on it.
* **Two speech recognitions** (`recognizer.rs`, setting `ears`): Whisper in its server (`whisper`, the standard), TinyASR on the processor
  (`light`), or `auto`: TinyASR when `card_room.rs` finds no room for all models, when Whisper does not start and while a game has the card. Everybody
  who listens holds a clone of `Recognizer`, so a change counts at once (`VoiceStack::settle_ears`). While the models rest, only its name
  wakes the figure, as the user may be talking to others. TinyASR (`nudgeling_voice::light`, `daemon/vendor/tinyasr`: copied, as the released crate is
  under the GPL and the repository has 2 GB) knows one group of languages per pack; `ear_packs.rs` loads the one for the language of the
  figure, with a checksum, to `<data>/models/ears/`, only after the user chose `auto` or `light`. Without the pack Whisper listens. It gives no
  confidence, so the thresholds of `hearing` do not apply; its own speech detection drops noises. Measured on 2027-01-02 against Whisper
  large-v3-turbo: wrong words 8.4 instead of 6.5 % (German, FLEURS) and 8.2 instead of 4.8 % (English), German commands in loud noise 25.0
  instead of 29.1 %, names 10 instead of 12 of 18, noises that became words 0 instead of 13 of 14, 0.06 s per command, about 0.1 GB of memory.
* **Reading ahead** (`Conversation::prime`): the transcript made during the pause is already sent to the local
  model with one token to answer, so its prompt is in the cache when the turn starts. Compared within one run it
  saves the 0.3 s until the end of the utterance is certain; if the user pauses and goes on, nearly the whole
  prompt is read by then (first token after about 50 ms).
* **Rock-paper-scissors** (`rps.rs`) runs without the model, which made its hand up: the daemon hears the hand, draws
  its own, counts the rounds (two wins end the game) and adds the result to the user message. The stage plays it
  (`hands.rs`): three hands float in front of the figure to click, both count along and open their hands together.
* **Guess my number** (`guessing.rs`) works the same way: the daemon keeps the number, understands digits and German
  (and, unless the figure speaks German, English) number words, and the model only hears "higher", "lower" or "found". It learns the number when the game is over.
* **The glass** (`glass.rs` in figure and stage): the screen is a plane 0.2 body heights before the figure. `knock_glass` knocks at it,
  `breathe_glass` leaves fog on it, a mesh with an opacity for each corner, in which the finger clears a heart; the fog dries by itself.
  `Rig::set_glass` says where fingertip or palm touch it. Face to face a pointer that waits beside the face is met by the hand of that side,
  not again for half a minute; the daemon knows nothing of this.
* **Making faces** (`antics.rs` in figure and brain): seven gestures bring a face of their own (`faces.rs`), which takes the place of
  any other and gives way to a spoken sentence, not to a sound like "Bleh!". The tongue (`tongue.rs`) is a small mesh on the head
  bone, its place measured at the lower lip of each figure; a file with the shape `tongueOut` uses that. `Companion::antic` chooses by
  character: below a certain boldness it never does so by itself. Occasions are being poked, a won game, a refused wish and boredom.
* **Faces as in a manga** (`comic.rs` in `nudgeling-figure`): `sparkle`, `love`, `dizzy`, `pout`, `weep` and `gloom` are expressions of the
  protocol. Stars, hearts and spirals are small meshes on the bone of each eye, as large as its iris; tears and shadow are meshes with
  an opacity for each corner that lie on the front of the face, measured once with open and with shut eyes. A figure without a shape
  for puffed cheeks gets one on loading. Without the small signs (`comic_effects`) the stage shows the plain face instead.
* **Charades** (`charades.rs`, words in `charades/*.json`): the daemon acts with `play_gesture` and `start_activity`, offers
  four answers (`charades`) and hears guesses after the number game; a sentence that names no act only counts once nothing
  else wanted it. The stage shows the answers beside the figure. A clock in `Reflexes` shows a gesture again, gives up on a
  round and ends the game in a meeting or without a stage. What it says after a click or by itself is read aloud by
  `Life::reads_aloud`, not in the quiet hours; an answer to a sentence of the user is spoken by the conversation.
* **Cards** (`card_table.rs`, rules in `nudgeling-games/src/cards`): the daemon deals, knows all hands and plays for the figures; up to three
  sit at the table. Both stages get the same `card_table`, so they cannot disagree. The figure plays alone with the user as a
  pastime without an end (`Cards`, shared through `Games`); with a visitor `visit/stay/cards.rs` first asks the user, who joins by a click or
  by words (`Asked::ToCards` at the `Door`), and goes on without them if there is no answer. If the user falls silent in the middle, the figures finish on their own.
  Remarks on special moves (`friends/cards.rs` in the brain) roll by character; big ones may come from the language model with a feeling
  (`card_talk.rs`, one sentence within 3.5 s, else a fixed line). In Last Card everybody calls the name of the game with one card left.
  The cards are painted once, in `nudgeling-stage-ui/src/card_art.rs`: the panel (`cards.rs`) shows the painting, and `card_art::flat`
  cuts the same painting into triangles for the small cards on the table (`pastime/cards/look.rs` in the stage).
  How long shuffling, dealing, drawing and playing take is worked out by `CardTable` in the protocol (`deals_ms`, `settles_ms` …), so
  the daemon waits exactly until the stage and the panel have shown it; `pastime/cards/hands.rs` moves the hands along. A round ends when
  somebody has no cards left, and is only counted if nobody can go on any more.
  Another game replaces the one on the table (`Cards::wants`, `Table::changes_to`) without anybody getting up. `games::hear_at_cards`
  understands such wishes in the middle of a game. In the same way `Pastimes::begin` sends no `stop_activity` between two pastimes.
* **Knowing its games** (`games.rs`): the list for the prompt and for "What games do you know?", and which one the user
  names. All of them are abilities of the body, so the model starts them with `use_body` as well. `Games` is shared by `Body` and `Reflexes`.
* **Coin and dice** (`dice.rs`): drawn fairly by the daemon; the model gets the result and only says it. The stage
  (`throws.rs`) lets the figure flick the coin, catch it and lay it on the back of its hand, or rolls the dice above its head.
* **Not before it can be seen**: how a throw or round ended is only said once the stage reports `shown`
  (`Reflexes::until_shown`), at most 14 s later. For hands and coin the figure is over half as high as the screen
  meanwhile (`closeup.rs`); then it has its own size and place again.
* **Face to face** (`Move::Close`, `closeup.rs`): the figure counts as busy, so nothing begins by itself but a small gesture every
  25 to 70 s (`near.rs`, once the stage says `at_ease`; no knocking while the user types) and finds. Charades and exercises leave out what cannot be seen. `works_close` in the daemon and
  `Gesture::shows_close` in the protocol say what can be done there; everything else is answered with the offer to step back.
* **Being called by name** (`wake_word.rs`, switch `needs_name`, names from `wake_words` in `voice.toml` and those of the figure, see below, off by default): works on the transcript,
  allows one wrong letter in four from six letters on, and is not needed for 30 s after the buddy spoke. What was not meant for the buddy is
  neither logged nor read by the language model. The transcription server gets the names as a prompt: without it
  whisper never got "Nudgeling" right (0 of 4 synthesized sentences, then 4 of 4).
* **Name and looks** (`identity.rs`): it is called what the user named it, otherwise what `voice.toml` or its file says. The user
  gives a name in the menu or says it ("Ich nenne dich Lumi", tool `take_name`); it is kept per figure file. What it looks like
  the vision model tells it: the stage draws a portrait off screen, `eyes.rs` describes it, and the words go into the
  system prompt. They are kept per file, clothes and language, so a change of clothes costs one look and changing back none.
  `look_in_mirror` takes a new look for a question about itself. Without an `mmproj` it only knows its name and clothes.
* **Languages:** two settings. `ui_language` (German, English, Chinese) is for the menu (`text.rs` in `nudgeling-stage-ui`), the questions and the
  daemon's messages, so that the user understands what they agree to. `figure_language` (ten: those that both Qwen3-TTS
  and whisper know) is for everything the figure says and hears. Voice and transcription get it with every request, so
  a change needs no restart. Its fixed lines are in `companion/lines/<code>.json`, all with the same fields and
  placeholders (tested). Prompts exist in German and English; other languages use the English ones plus "Answer in …",
  which also stands in every context block: without it the model followed the user into German. Checked with
  Qwen3-VL-30B in one conversation going from German to English, French, Japanese and back. What the daemon
  recognizes itself (dance, dice, guess my number, "remember that") it understands in German and English only; in
  other languages the model decides.
  `UiLanguage` and `PromptLanguage` are types of their own, so a new language of the menu does not ask for new prompts.
  With Chinese menus YaHei comes before the Japanese font (`style::set_language`); otherwise a sentence would be drawn
  from two fonts. The setup starts in the language of Windows. The changelog has no Chinese version, so it shows the English one.
* **Waking the GPU:** it clocks down between turns, so the first sound of the user already sends the model a tiny
  request. After 6 s of silence the first token then came after 0.42–0.62 s instead of 0.97–1.29 s (few samples,
  typed text with a simulated 1.2 s of speech; not yet measured with a microphone).
* **Explicit requests to remember** get a short reminder to call `remember`: early in a conversation the model
  otherwise promised it without storing anything.
* **History** is cut in blocks (24 turns → 12), then read again while nobody talks. Cutting one turn at a time made
  the model read everything after the cut again, two seconds and more, in every turn of a longer conversation.
* **Noise or user** (`hearing`): Whisper finds words in every noise, and with the names in its prompt often just those. The filter uses
  how sure it is (`avg_logprob` of the clearest segment; `no_speech_prob` is always 0 in CrispASR 0.8.61). Measured on 2026-12-25 with
  made-up noises and synthetic speech: right words were above -0.75 even with noise as loud as the voice, inventions between -0.45 and
  -1.7. Below -0.8 nothing counts; thanks, "Amen", "Okay" or only the name need -0.4. Thanks in another language than the figure's
  never count. A hum that is surely an "Oh." still gets through. The log has the confidence and the length, never the words.
* **Key to talk** (`Listening::held`, `HeldTalk`): opens the device if need be, interrupts and collects everything, without the VAD, until
  0.25 s after the key is up. Less than 0.5 s is a slip. No name is needed; noises are still filtered.
* **Talked over** (`talk_over`): 0.1 s of something like a voice lowers hers to a fifth within 0.12 s. Then the running utterance is
  transcribed every 0.25 s; two looks in a row with words, or one after a pause, silence her once she was talked over for about 2 s.
  A command (`hearing::is_a_halt`: "Stopp!", "Kannst du bitte mal still sein?"; words such as "bitte" and "mal" do not count) does so at the first look, only
  the name needs two. Sounds such as "hm" or "oh" never do.
  Measured on 2026-12-25 with `voice-test --mute --talk-over` (a made-up microphone, 4 runs): 15 of 16 calls such as "Stopp!" silenced
  her after 0.65-0.82 s, 11 of 12 hums and grunts did not. What was said before she fell silent is no longer lost.
  Alone such calls are so short that Whisper guessed another language ("Stopp!" became "スト"). So for up to 2.5 s the ears are told the German
  commands (`hearing::calls`): on 2027-01-02, 8 calls in 4 voices, Whisper understood 25 instead of 16 of 32 and TinyASR 27 instead of 19, all four calls
  of `--talk-over` silenced her after 0.4-0.7 s (the long one after 1.7 s), and none of 240 noises became a command. English, French and Spanish
  have no such list: there Whisper made the last command of it out of hisses.
* **Speech in pieces** (`Conversation::voice_out`): Qwen3-TTS sends its audio while it makes it (`"stream": true`, raw PCM at 24 kHz;
  compared with the whole sentence the samples are the same but for 0.3 % noise). A clip in the `Speaker` may grow while it plays, its
  lip-sync follows in several `speak_viseme`. It begins once 0.3 s are there and they were made 1.5 times faster than they play;
  a slower card thus still gets whole sentences instead of holes in words. If a clip runs dry anyway, the log says for how long.
* **The voice goes first** (`servers::ModelProcess`): while the model wrote the rest of its reply, the first piece took 430–840 instead of
  130 ms. Until the voice is 1.2 s ahead, llama-server gets the lowest priority on the graphics card
  (`D3DKMTSetProcessSchedulingPriorityClass`, Windows only, only for a server of our own), afterwards the normal one. Permanently it
  would starve beside a game. A sentence nobody hears warms the voice up at the start.
* **A slow voice** (`tempo.rs`): every sentence measures how fast speech is made. Below 1.2 times real time (until it is 1.6 again) the
  context note asks for two short sentences, the voice lets a model on this machine finish writing first (2.5 s at most), and
  a clip also begins when the rest of the sentence, judged by its letters, will be made in time. A wish for a story or a thorough explanation
  (`asks_for_more`) gets a note that it may be long, on every computer.
* **Measured on 2026-12-25** (RTX 5090 Laptop, Gemma 4 12B Q4, no game, `voice-test --read-ahead`, 5 to 11 turns): first audio 1.54 s on
  average with whole sentences, 0.96–1.17 s in pieces, **0.53 s** with the voice first (0.44–0.68 s). The pause that tells the end of what
  the user says (0.7 s) comes before that.
* **Visemes** (`nudgeling-voice::visemes`): from the sound alone, one keyframe every 40 ms. The opening follows the
  loudness without hisses, the shape the vowel that is heard (`formants.rs`, after Uvi, MIT): at 8 kHz linear prediction of order 10
  over 30 ms finds the two lowest resonances, and the nearest of a, i, u, e and o wins. It needs no text, so it works in every language and
  for sounds without words; a visitor's raised voice is reckoned out. The figure crate lets the lips glide between shapes (35 ms).
* **VAD**: Silero (`silero.rs`: the 16 kHz network computed in plain Rust, weights embedded, 0.1 ms per 32 ms
  block) decides what is speech; an adaptive noise floor (300 ms calibration) adds the level check for barge-in.
  300 ms preroll, 700 ms hangover; after 260 ms of silence the transcription starts already and is used if the
  user stays silent. While the buddy speaks +8 dB (≈ 2.5× amplitude); `barge_in = false` = half duplex (mic
  muted while speaking + 400 ms) for setups where the microphone hears the speakers.
* **Measured** (RTX 5090 Laptop, Qwen3-VL-30B-A3B UD-Q4_K_XL with `--n-cpu-moe 18`, Qwen3-TTS
  1.7B, whisper base): servers ready in ~7.5 s; first token 0.5–0.6 s warm (1.8–2.1 s first turn);
  **first audio 1.3–2.0 s warm**, 3.3–4.9 s on the first turn; TTS 0.23–0.34× real time; TTS → STT
  roundtrip transcribes the test sentence exactly. VRAM: LLM + TTS + STT ≈ 17.7 GB with 6.4 GB
  free (with 8 CPU-MoE layers only 0.8 GB were left — too tight for the overlay).
* **Live check with a headset** (JBL Quantum 910): the user talked over a reply, barge-in stopped
  it within the 300 ms window, and both interjections ("Okay.", "Hallo.") were transcribed and
  answered. For laptop speakers with the built-in microphone (echo) `barge_in = false` is the fallback.
* **STT model**: whisper large-v3-turbo q5_0 (574 MB, SHA-256 checked). On four TTS-generated test
  sentences *base* garbled two ("Monsterer", "Einers du dich", "am Drichen März"); *turbo* got all
  four right at 280–360 ms per sentence once warm.
* **Tool calls** (`voice_tools.rs`, all `safe` tier): `move_window` (target `focused` or a title
  part, left/right, small/medium/large, push/pull → `ActionRunner` in the background, so the buddy
  talks while walking over), `arrange_windows`, `list_windows`, `show_control`, `watch_window`, `now_playing` (name of the song or video), `remember` (long-term memory), `set_alarm`, `list_alarms`,
  `cancel_alarm`, `add_appointment`, `list_appointments`, `cancel_appointment`, `pomodoro`, `cook_along`, `use_body`. llama-server streams
  OpenAI-style `delta.tool_calls`; `sse::StreamDecoder` assembles them, the conversation runs up to
  2 tool rounds per turn and speaks a short acknowledgement ("Okay, mach ich!") as soon as a call
  arrives. Tool calls and results stay in the history, trimmed by whole turns: with only the spoken
  replies in the history the model started *claiming* window moves without calling the tool.
  `voice-test --test-window` restricts the tools to a daemon-owned window (`RestrictedDesktop`).
  Verified: "schieb das Testfenster ein ordentliches Stück nach rechts" → +350 px, "ein kleines
  Stück nach links" → −150 px, "ich heiße Alex und liebe Monstera … merk dir das" → stored.
* **Body** (`body.rs`): `ABILITIES` is the one list of what the body can do on request (gestures,
  walking, jumping onto the nearest other window, getting down). The tool `use_body`, the paragraph
  about the body in the system prompt and the direct recognition of requests come from it, so the
  model always knows its body and does not promise anything else. Clear requests in German and English
  ("Heb deinen rechten Arm!") start at once without waiting for the model. It finds them in the
  history as a `use_body` call with its result: told in plain words instead, it copied the pattern
  and claimed later moves without calling the tool. Everything else goes through the tool. Before each move the buddy's own will has a
  say (`companion/will.rs`, no model involved): a small chance to refuse, larger when tired, grumpy or
  lazy by temperament. It then yawns, shrugs or shakes its head, and the model is told why. Asked again
  within three minutes it gives in. Alarms, windows and memory are not subject to it.
* **KV-cache-friendly prompt**: the system prompt is static (persona, name and looks, context and tool rules; read again right after one of them changes);
  mood hint and recalled memories go into a `[Kontext: …]` block at the start of each user
  message and are stored in the history exactly as sent, so every turn only appends to an
  unchanged prefix. llama-server timings are logged per request (`llm timings`: `cache_n`,
  `prompt_n`, speeds). Measured with a game holding the GPU at 48–64 %:

  | | dynamic system prompt | static prefix |
  |---|---|---|
  | tokens re-evaluated per turn | 700–900 (`cache_n` 115) | 58–127 (`cache_n` 870–1340) |
  | first audio, tool turn | 8.2–10.3 s | **2.2–3.4 s** |
  | first token, plain turn | 2.1 s | **0.8 s** |

  `Conversation::warm_up` evaluates the static prefix (system prompt + tool schemas, ~790 tokens,
  ~5 s under load) during startup with a 1-token request, before "voice loop ready": the first
  real turn then starts with `cache_n` ≈ 786 and its first token arrives after 0.92–0.95 s instead
  of 3.9 s. Identical tool calls within one round are deduplicated (the model occasionally emitted
  `move_window` twice — seen again in the warm-up test run). Time to first *audio* on the first
  sentence still varies with GPU contention (decode 9–40 tok/s while the game ran).

### Memory (`nudgeling-brain::memory`) ✅

* SQLite (bundled, WAL). Schema versioned with `PRAGMA user_version`; each migration in its
  own transaction; newer DB than binary → `SchemaTooNew` (no silent downgrade).
* Tables: `memories` (kind fact/preference/episode/reflection, importance, tags, access stats,
  `embedding BLOB`), `memories_fts` (FTS5, trigger-synced), `facts` (key/value: settings, companion state),
  `mood_log`, `sessions`, the audit log of the tools, `appointments` (written as a whole on every change; deleting one deletes the backups too), `windows_used` (window titles, only with consent, §9) and
  `talks` with `talks_fts` (whole conversations, only if the user wants them kept). `songs_heard` (songs per day, only with consent, §9) is left out of the backups like the titles.
* What is deleted or overwritten is wiped from the file as well (`secure_delete` of SQLite and of its search index), not only marked as free.
* Settings are read one by one if they cannot be read as a whole, so a value of another version costs only itself.
* Backups: §1, "Everyday running".
* Recall: FTS5 BM25 minus importance bonus; user text is tokenized and every term quoted,
  so query syntax injection is impossible.
* Recall by meaning (`association.rs`, `nudgeling-brain::embedding`), off unless `[embedding]` names a model: a
  second llama-server on the processor (`--device none`, port 47833) turns every memory into a unit vector in the
  background and the user's words before each turn. Compared with every memory (there are hundreds, not millions);
  both rankings are put together by reciprocal rank fusion. If the server takes longer than 250 ms or is gone,
  words alone decide. Another model drops the old vectors.

**Consolidation ✅ (`nudgeling-daemon::recollection`):** 3 min after the last turn a conversation of at
least three exchanges becomes one dated episode (one or two sentences by the same model; the answer
"NICHTS" stores nothing). Once more than 24 such episodes exist, the oldest 8 become one reflection and
are removed after it is stored. Only spoken words go in, never tool results. It gives way as soon as the
user talks again (what was not written down yet is kept for the next time), and the prompt cache is warmed afterwards. Switch: "Merkt sich, worüber ihr redet".
Checked with Qwen3-VL-30B: 1.7 s for four exchanges (`voice-test --diary`).

**Whole conversations ✅ (`nudgeling-daemon::talks`):** off at first (`kept_talk_days` = 0). Otherwise every exchange with the
language model is kept word for word for that many days (7, 30, 90 or 365 in the menu); of an answer that used something from outside only
that it did (`diary_line`). Older ones go at the start and every hour, with fewer days at once, and no backup has them. The model
looks them up with the tool `search_conversations` (words, a day or both; at most 6 hits or 12 of a day, the beginning of a word is enough), which it
has only while they are kept and not while others watch. A question about earlier (`looks_back`) gets a hint beside it, because Gemma 12B
often answered from the talk at hand when only the system prompt said so. The menu shows and deletes them; that also ends the running talk, which may have
quoted one.

### Mood (`nudgeling-brain::mood`) ✅

* Vector (energy 0..1, valence −1..1, playfulness 0..1), exponential relaxation to the
  personality baseline, stimuli (praise, scolding, ignored, effort, success, failure),
  random swings scaled by `volatility` (seeded xorshift → reproducible tests).
* Discrete `MoodLabel` = nearest prototype with **hysteresis** (no flicker).
* Outputs: `set_mood` to the stage (idle style + default expression), `prompt_hint()` for the
  system prompt, `initiative_drive()` for the initiative engine.

### Companion (`nudgeling-brain::companion`, run by `nudgeling-daemon::life`) ✅

Pure state (time and randomness are passed in), stored as JSON in the `facts` table
(`companion_state`). Works without a language model or voice.

* **One life per figure** (`lives.rs`): bond, days, needs, meals, wishes, rivalry and mood belong to the figure file. A newer version of a figure (the same
  telling name in the file, or `mia_2.vrm` next to `mia.vrm`, as `drops.rs` stores it) goes on with the life of the older one (`Companion::lives_as`). `moves_in`
  puts away what the last figure had and brings back the other's, or starts a new one. Alarms, tasks, profile, diary, album,
  catches and unlocked gifts are shared.
* **Alarms** count in seconds. The prompt lists what runs with the exact time left, so the model need not guess.

* **Bond**: +10 per day together, care (petting, talking, doing things) up to 60 points a day,
  six levels, never drops (but see strict needs). A day together starts at 4 a.m.
* **Presence**: from `DesktopAdapter::idle_time` (*that* there was input, never what). Greets on
  arrival (new day, days away, back after 20 min) and at every start, suggests a break after 90 min of work.
  Without idle detection only touching or talking counts as an arrival.
* **Greeting** (`hello.rs`, `Life::news_for_greeting`): first words for the hour, then the weather right now (only with a place, 6 s at most)
  or else the season, then something from yesterday or last week. With `remembers_talks` and a language model that is one sentence
  about the diary and the talks of those days (`recollection::picks_up`, 10 s at most), otherwise a fixed line about what they did. It is
  looked up in the background; a start shortly after the last one gets a few words only. In the quiet hours there is just the bubble.
  With `morning_summary` the first greeting of a day also tells appointments and open tasks (`News::day`), so nobody is greeted twice.
  Asked for it, `says_day_ahead` tells the same with the weather and today's alarms, and `says_day_back` how the day was: past
  appointments, tasks and pomodoros done, what they did, or its diary page once that is written. A model gets the line as a note.
* **Evening chat** (`routine.rs`, only with `evening_chat`): asks once in the evening how the day was; the answer is a fact for the diary page.
* **End of the working day** (`closing.rs`, only with `closes_at`, or when asked): goes through the open tasks and asks what comes first tomorrow. The
  answer (`Plan`, tied to the task if it is one) is told with the first greeting of a later day, unless the task is done by then, and stands in the
  context note that day. The evening chat waits 15 min after it.
* **Breaks** (`rests.rs` decides, `recess.rs` in the daemon guides): one beat for the drink, the rest of the eyes, the exercises and the
  suggestion of a break. Each counts its minutes at the computer; 5 min without input start eyes and exercises over, 20 min the drink.
  There are 10 min between two, and what would be due within those comes along; exercises rest the eyes as well. Passed over twice in a
  row, eyes or exercises come half as often until the user joins in, which only the time without input tells. While a break goes on the
  tick does nothing else; it ends with “stop”, a meeting, or if the user works on. Its other wishes keep 3 min away.
  The figure has a glass itself (`drink_water`, `meal::glass`).
* **Habits**: usual arrival time, favourite spot on the floor, favourite thing to do.
* **Needs**: rest, curiosity, closeness, play, food grow over time and pick what it does by itself
  (gesture, stroll or pastime), paced by `initiative_drive`. Its temperament (see Character)
  shifts them. They also pull at the mood, and a need only shrinks if
  the action really happened. The menu shows them with a feeling and its reason, and says under the pointer what helps.
  It names a strong need itself and what the user can do about it (`take_need`, at most every 40 minutes, the same one every
  3 hours), answers “What do you need?”, and the language model gets all levels (`Needs::prompt_note`) and what eases them
  (`needs::guide`; what stands there must really ease the need). Full, it may turn food down (`Companion::offered`).
* **Character** (`character.rs`, lines in `lines/character/`): six traits (cheeky, cocky, proud, moody, affectionate, shy) per figure file.
  Each has an origin, made for the bundled figures and drawn from a checksum of the file name for all others, and a stored shift.
  What the user does (`Lesson`) moves them a little, at most 0.04 a day and 0.6 in all; foods and pastimes grow on it too. The temperament
  (pace of the needs) is that of the origin until a trait takes over; `--temperament` and the choice of older versions are the start of
  the first figure. The traits pick lines (`Moment`), how stubborn it is, how a visitor behaves (`manner_of`) and how two figures get
  along (`Chemistry`), and stand in the context of the model. The menu gets sentences and levels (`character`).
  With `shape_character` the user sets a trait, which takes the place of the origin and goes on growing from there, or writes up to 1,500
  letters about who it is; these stand in the system prompt after the persona (`story_prompt`), where they cost nothing from turn to turn.
  `reset_character` takes both back.
* **Pulled by the hand** (`controller/pull.rs` in the stage, `pulled.rs` in the figure crate): dragging a hand or foot of a figure that stands moves
  only that. The upper body leans after an arm and the free arm goes out; with a foot up the hips go over the other leg and the knee comes
  up, whatever the figure wears. Sitting on the edge of a window it
  keeps its hips there and swings the shin (`swing_foot`, after the costume has closed the legs), unless it sits cross-legged. What comes
  towards the viewer moves along the line to their eye (`to_eye`), so it stays under the pointer. Pulled aside beyond its reach it walks along (`step_along`), pulled up or tugged hard it is carried as usual.
* **Bearing** (`grudge.rs`, `set_posture`): sulky, confident, proud, tender or shy, out of its mood and traits, a grudge or on request
  (`act_…` of `use_body`, ten minutes). The figure crate poses it (`mood.rs`), the stage adds gaze, pace and the face that stays below all
  others. A grudge ends with the second petting, a favourite snack, an apology or by itself after 3 to 12 minutes.
* **Play of features** (`nuances.rs`): punctuation of each sentence moves brows, eyes and mouth while it is said; without words something
  crosses its face now and then (stage). `doubt`, `smirk` and `squint` come from shapes of that name, ARKit, VRoid or a mixture.
* **A feeling for every sentence** (`feeling.rs`): the model starts each sentence with a tag such as `[happy]`, one of 13. `Parts` takes the tags out
  of the stream, also when one comes in pieces, so the bubble, the reply and the diary never show them; only the history for the model keeps them. The feeling
  sets the style of the voice and the face of that sentence. Without a tag the mood decides as before.
* **Movements for words** (`beats.rs`): from the words of a clip and its length come `speech_beats` (a stress, a shrug, a nod, pointing at itself or at the
  user), at most one in 1.1 s; the livelier the feeling, the more. Word lists for all ten languages.
* **Attention in a talk** (`Conversation::attend`, `Ears` in `voice.rs`): `set_attention` tells the stage when the user begins to speak, pauses, and when the model
  thinks. A newer wish is not ended by an older one. After two utterances that were not meant for it, it no longer looks up at voices.
* **Body in a talk** (stage): `set_attention` and `speech_beats` end in `controller/talk.rs`. `body/attention.rs` decides where the eyes go, when it nods, leans in
  or looks away to think; every state expires by itself. `body/beats.rs` plays the small movements by the clock of the lip-sync of their utterance. Both only
  fill a `Talk`, which `nudgeling-figure/src/talking.rs` lays over whatever clip plays; arms go along only while nothing else needs them.
* **Gaze** (`body/saccade.rs`): the eyes jump, the head follows, small ways are for the eyes alone. `look` in `ik.rs` gives the eyes what the head has not turned
  yet, within the ranges of the file, so they stay on the target.
* **Sounds without words** (`noises.rs`; own switch and volume): nine short clips (huff, giggle, whoa …) from the speech server, made in the
  background per voice and language, trimmed, equally loud and kept in memory. Reactions, gestures, refusals and `use_body` trigger them. They
  play through the speaker of the conversation (lip-sync, echo and mute included) but do not count as talking, so a line may follow at once.
  Silent in quiet hours, in full screen, in a meeting, when muted, hidden or watched by others.
* **Playing without a menu** (`play.rs`, `life/mischief.rs`): `set_ride` tells the stage how it takes a shaken seat (`ride.rs`: clings,
  balances, enjoys, falls off), `seat_shaken` comes back.
  A window that stops at once on its way up throws it off its seat (`Toss`), onto which it falls back. In 40 % of these falls it misses it (`slip.rs`), if it can hang
  there without touching the floor: `Perch::Slip`, `Hang` and `PullUp`, while it swings out like a pendulum. For the daemon it stays `seated_on` that window. A waved pointer (`pointer_waved`) starts `chase_pointer` (`chase.rs`).
* **Pranks** (setting `mischief`, off at first): pointer, front, icons; at least 14 minutes apart, never in quiet hours, full screen, a
  meeting or before others. What the user does within 90 s is the answer (`answers_prank`) and shapes its traits; a shy figure tidies up.
* **Threads over days** (`threads.rs`): each figure may have one goal (`Goals` in its `Nature`: book, handstand, fish; the traits weigh
  the choice), at most two turns a day and five to eight good ones until it is reached, then two days without. `practises` uses a free
  moment for it, `worked_on` takes real handstands, reading and fishing. `Habits::hours` counts on which days the user was there in which
  hour, so `take_late` speaks up once a night only if that is unusual (silent in quiet hours). `Rivalry` counts lost games in a row; from
  three on it wants a rematch on a later day. All of it stands in the context of the model; without the words of a language it stays silent.
* **Pastimes** (`pastimes.rs`): reads, drinks tea, watches television, fishes from the edge of a window, for minutes. One table says which need each one
  is for, how long it takes and what it says. Tea, television and cards need the floor: it leaves
  its window for them. Anything else it is asked for ends them.
* **Sleep**: dozes in the quiet hours, after 20 min alone, or sent to bed; touching or talking wakes it, alarms too.
  The stage plays it (`bedtime.rs`): walks off the nearer edge, comes back in pajamas pushing a bed with a teddy bear into the
  lower corner there, walks around it, sits down, swings its legs in and pulls the blanket up, z Z z. Getting up is the same way back; then a cloud hides how it changes. Below the blanket the figure is not drawn, so clothes cannot stick out. After 20 s the picture fades within a minute to a tenth; the pointer on the bed brings it back.
* **Wishes**: one small thing at a time (a snack, a dance, a talk ...). Granted it is happy and the bond grows, otherwise
  the wish fades within an hour, without consequences.
* **Strict needs**: hunger can become starving, neglect shows in its words and the bond fades. **Off by default**, and only
  the user can switch them on.
* **What the user does** (`senses.rs`): the title of the window in use tells roughly what it is (code, video, game, writing ...),
  for a remark at most every 45 min. Private browser windows and password managers are ignored.
  Only if the user agrees (`remembers_titles`, §9) titles and times are stored and part of the context note. A long stretch of typing earns a
  remark too, and it does not start anything by itself while the user types.
* **Words** (`speaker.rs`, `lines/*.json`): it remembers the last 400 lines (as checksums) and says what it has not said, or not
  said for longest. Three in ten friendly lines get a short word first that fits mood, character or friendship.
* **Diary** (`journal.rs`, `recollection::page`): everything that has a first time is counted per day. From 20:30 on, or an hour before the
  quiet hours, a day with at least two different things becomes a page: the language model writes it from these facts and from what the
  day's conversations were about (only with `remembers_talks`), without one fixed sentences do. A day that ended before is caught up on.
  60 pages stay in the companion's state; the stage gets them with `album` and removes one with `remove_diary_page`.
* **Thoughts** (`diary.rs`, `calendar.rs`): every 18 to 40 minutes a thought about the hour, weekday or season, an open task, or
  something the user told it; holidays, birthdays and round days together once each.
* **The user** (`profile.rs`): name, birthday (day and month, never the year) and a few favourites, told in passing or answered to
  one question a day (each at most twice). On this computer only; to read and delete in the menu with the other memories.
* **Open topics** (`open_topics.rs`, `recollection::find_open_topics`): after a talk, also a short one (only with `remembers_talks`), the model names at most
  two things the user has ahead of them, one line `day | topic | question` each; an answer of any other form stores nothing. From 17:00 on that day, or within
  five days after it, the figure asks once, at most one thing a day, in the greeting or in a calm moment, and not if the user told about it already. Shared by
  all figures, 12 at most, in the context of the model unless others watch; to read and delete in the menu with the other memories.
* **Tasks** (`tasks.rs`): "Setz Milch auf die Liste", "Milch ist erledigt", "Was steht auf der Liste?", or the page "Aufgaben".
* **Notepad** (`notepad.rs`, page in `menu/notepad.rs`): up to 40 sheets of 20,000 characters, kept as one fact in the memory database, so
  they are in the backups; throwing one away calls `Backups::forget`. The daemon has the text. The user's typing arrives after short pauses with
  the revision it began with, and `merge.rs` puts it together with what is there now, line by line: both parts stay, in the same line the
  user's wording wins. The stage takes over the result once it has nothing unsent and moves the cursor along. `writer.rs` asks the model on this machine
  only, without tools; its first line says whether it appends, replaces or just answers, and an answer that was cut off is refused.
  Taking back is a merge as well, so what the user wrote since then stays. Reading aloud (`aloud.rs`, button or tool `read_notepad`) needs no
  model: the text is cut into sentences without list and heading signs and goes straight to the voice, never into the conversation.
* **Files** (`files.rs`, tool `read_file`): a name is searched in the user's folders level by level (4 s, 80,000 entries at most), or a whole
  path is taken. Texts, PDF (`lopdf`), Word, OpenDocument and PowerPoint files, pictures, and the names in a folder; 16,000 characters at most.
  Only read, never written, and only for the model on this machine, in a request without tools. Keys, password stores, cookies and network paths are refused.
* **Over the shoulder** (`look_over_shoulder` in `life.rs`): with full access it takes a picture of the window in use or of the whole screen
  every 8 to 16 minutes while the user is busy but not typing, and says one sentence (`View::Work`). Not in meetings, quiet hours, fullscreen or
  while others watch; by itself it leaves out private browser windows and password managers.
* **Practice** (`progress.rs`): fishing, dancing, reading, games, climbing and ball get better in six levels; every fishing trip
  brings something for the collection; first times go into an album with their day. The page "Album" shows all of it.
  Every level of the bond brings something to wear (`accessory.rs` in `nudgeling-figure`, measured on the head of each figure).
* **Hands full face to face** (`pastime/close.rs` in the stage, `Pastimes::is_close` in the daemon): tea, reading and cards run as the same
  pastimes as elsewhere, but without a seat (`hold_close` instead of `start_activity`). Everything is lifted until it is right below the chin.
  On its way to the user it takes a game of cards along, and back at its place it sits down on the sofa with it again. New clothes make it take
  a mirror; for 45 s after its question the next words are taken as the opinion (`outfit.rs`).
* **Diary as a book** (`companion/book.rs`, `menu/book.rs`): the pages with pictures of the same days, leafed through on the screen. A page that stays
  open gets a remark, not every one.
* **Every day** (`companion/daily.rs`): once a day a question, whose answer goes into the diary, or an early find; anniversaries and the look back
  at a month as well. Days without the user are never mentioned.
* **Own place** (`companion/nook.rs`, `menu/nook.rs`, `furniture.rs` in the stage): finds count towards nine pieces, one a day at most, and stay. The
  user puts pieces into five spots and says where the place is.
* **Photos** (`photos.rs` in daemon and stage, `app/photo.rs`): a first time one can see (`First::photo_after_ms`) becomes a picture in the album.
  The stage draws the figure and what it holds a second time, 360×480 before a plain wall, so nothing of the desktop can be on it; a thread
  fetches it from the card and packs it. The daemon keeps it as `<data>/photos/<first>.png`, some 20 to 60 KB. These files are never part of the
  backups, so removing one in the album needs no `Backups::forget`, and a picture whose first time an older backup does not know is not shown.
  The menu gets the path and loads the file in a thread of its own.
* **Keepsakes** (`keepsakes.rs` in brain and stage): cushion, plant, cup and shell come with skills and first times, the lantern only as a
  gift (`Companion::give_keepsake`, gifts come first). At most three stand around `habits.favorite_spot()`, behind the figure and only while it is
  there, as they are drawn in its window. They are never clickable and go whenever it needs the space (bed, corner, games, crossing).
* **Finds** (`finds.rs` in brain and stage): `user_active` adds up how long the user is active, never what they do. After 40 to 80 min of that it
  finds one of twelve things (`Find::ALL`, the last four are precious: one in ten), at most five a day, rather one it does not have yet. Only while it
  has nothing else to do and no reminder was just given. A pause neither adds nor takes away anything.
* **Working together**: it gets its laptop for the work phase of the pomodoro, when asked, and after the user typed for four
  minutes (only the count of key presses decides); it puts it away in the break or when the typing stops.
* **Music** (`around.rs`, `nudgeling-voice::beat`, Windows only): the meter of the sound output says *that* something is playing.
  After 3 s it opens the output for listening, looks for a beat in the loudness (100 values a second, the last 8 s, nothing is
  stored or passed on) and dances once it was steady for 6 s. Speech has none, so it closes again. After 6 s of silence it closes
  too, because an open stream keeps the computer awake.
  The steps are in `nudgeling-figure/src/dancing.rs`: twelve moves of eight beats, each a function of the beat that gives hips,
  chest, head, feet and hands; two of them blend within a beat, and the feet step over instead of sliding. `groove.rs` only tells
  the figure the beat; music above 156 beats a minute is danced at half its speed. The gesture `dance` uses the same moves with a
  beat of its own, or a `.vrma` file: eight dances of people are built in (`assets/cmu-dances`, terms beside them), content folders bring more. Such a file is worked over while it is read (`clip/footwork.rs`): soles level, the lower
  foot on the ground, standing feet held in place, the way through the room cut down, the end blended into the beginning.
* **Inside windows** (`DesktopAdapter::controls`, Windows only through UI Automation): labels, kinds and places of everything visible in a
  window, never the contents of fields. One request with everything cached, 2.5 s for each answer of the program, 6 s altogether; browsers begin to tell only
  when somebody asks, so a window with few controls is asked twice. Two tools use it, only on request and only with the switch for window titles:
  `show_control` finds the best name (`showing.rs`), draws a frame (`show_frame`, a window of its own that clicks go through) and sends the
  figure beside it; `watch_window` looks every 5 s until a progress bar is over (meanwhile the figure stands beside it and cheers at every quarter, `Supporter`), or words appear or are gone (`watching.rs`; twice the same before it
  counts, minimized windows are waited for, at most three and six hours). The end comes as a reminder, so it reaches the user in a
  meeting or while the figure is hidden, too. The model only hears whether something was found, never what a window says: a web page
  could otherwise give it orders.
* **Songs** (`songs.rs`, `DesktopAdapter::now_playing`): the system knows what the media keys act on, also for a page in a browser
  (Windows: media controls, Linux: MPRIS over D-Bus). A page like YouTube shows films and songs alike and browsers do not tell
  which, so `is_song` decides: a music player, an album, a channel "… - Topic" or "…VEVO", or words like "Official Video" and
  "Lyrics" in the title make a song. A steady beat does as well, unless the title says trailer, podcast or the like. Then
  the video page counts as music and the remark or the dance names the song. It is asked only while such a window is in use,
  when a dance begins or when the user asks ("Welches Lied läuft gerade?", tool `now_playing`), and waited for at most 1 s.
  The switch for window titles covers it; what private windows play is left out.
  With a consent of its own (`remembers_songs`, off at first) `Plays` counts a song once it played for 45 s, a break of less than ten
  minutes being no new time; the system does not tell when a player repeats one, so that counts once. `songs::remark`: three times in a day
  is often, six times on three days may be the favourite, and it asks. At most one such remark an hour, only while the song plays, each
  seldom for the same song. The model hears of it, so the user can answer, and gets the five songs played most.
* **Weather** (`weather.rs`): Open-Meteo, for a town the user typed or for the location Windows tells (`location.rs` in
  `nudgeling-desktop`). Kept for half an hour. Asked for when the user wants to know, and once a day before 6 p.m. by itself while the user
  is there, for a remark if the day brings rain, snow, a thunderstorm, 30 °C or no degree above zero. `Day::stirs` is the one place that says
  how it takes such a day: hands over its head, cheering, startled, fanning itself or shivering. It shows that with the remark, with an
  answer about today, and about every 45 min by day while it has its hands free, from what it knows already (nothing is asked for that).
* **The clock of the taskbar** (`DesktopAdapter::taskbar_clock`, Windows only; it reads frames of windows, nothing else): with an alarm, an appointment or a low battery the figure goes there and points at it,
  if it has time and may walk around (`Life::goes_to_clock`). Not behind the windows.
* **Programs that flash in the taskbar** (`flashing.rs`, switch `notices_flashing`, off at first, Windows only): the shell tells a hidden window which window flashes (`HSHELL_FLASH`, `windows/flashing.rs`).
  If the user does not look at it within 8 seconds, the figure goes to its button, points at it and knocks; at most every 3 minutes, and for the same window again only after a look at it or half an hour.
  UI Automation tells where the button is (`windows/taskbar.rs`): by the id of the program, its file or its title, which are compared and forgotten. Neither log nor language model hears of it.
* **The computer** (`around.rs`): battery low, plugged in or full, and a processor that is busy for 3 min, each seldom.
* **Visitors** (`visit.rs`): a second stage process with `--guest` shows another of the figures. Its connection has a
  `StageHub` of its own, so messages never get mixed up. Its size makes up for
  half of the difference between the heights in their files (`beside_host`), also when the user changes the size meanwhile. It waits behind a door at the right edge (`stand_at_door`, `doorway.rs`, `door.rs` in the stage), opens it, walks in and they wave; if both
  stand on the same floor it comes as close as their size asks for, and they hug, bump fists or do a high five. Meanwhile the
  figure starts nothing by itself. A visit takes a few minutes; on a right-click, in the quiet hours or for a fullscreen app it
  is over at once. `Identity::visit_note` tells the language model who is there and what they said last, and for three hours who
  was. On invitation, or every few hours if the user wants it (off at first, because a second figure costs memory on the
  graphics card), sooner on the user's birthday, at Christmas, Halloween and New Year. The bell rings first
  (`visit/door.rs`), then the figure hears it; uninvited, `Companion::at_door` decides by character and mood: mostly a
  `Confirmer` asks the user next, sometimes the figure walks to the door and opens, or keeps it shut (the user can still say “come in”).
  Nobody is told who it is before the door opens. Here words count as well as a click, spoken or typed
  (`Reflexes::play_or_move`, `friends/door.rs` in the brain): a visitor let in by mistake does no harm. While it waits, no name is needed. Without an answer nobody comes, after a no nobody does for the rest of the day.
* **The visitor's voice** (`GuestVoice` in `conversation.rs`, `FigureVoices::of_guest`): the one the user chose for that figure, unless the
  host has the same; then another one. If nobody chose, none that slips into Chinese (`is_clear`). Its clips move the lips on the visitor's stage. It looks at the host (`LookTarget::Friend`), not at the pointer.
* **What friends do** (`visit/stay.rs`, rules of the games in `visit/games.rs`): they talk, then do three to five things that fit the
  visitor's `Manner`, in an order of their own each time, and talk between most of them: dance (the `music` messages for the figure are passed on with the time of the next beat), guess a number,
  rock-paper-scissors, handstands, tea, a film on one sofa (`Shared::Sofa`: both stages get the same place and `Show`, the talks are about that film or anything else), fishing or sitting on one window (`Percher::sit_beside`; for the ball often on two windows, `Percher::sit_across`, where every throw starts from where they sit by then; the visitor has a `Percher` of
  its own), hide and seek, and in `visit/stay/pair.rs` board games, ball, push-ups, tricks, charades and, if the user allows them,
  a prank (`Life::prank` with all its rules; only the host touches anything of the user's). For board and ball the daemon decides every
  move and throw and sends it to both stages, so they cannot disagree; a guard puts the things away however the visit ends.
  If the user talks to the figure, the friend waits. `companion/friends.rs` in the brain knows each
  friend by its figure file (visits, closeness, last game, present, films and stories they had) and which lines were said lately; it is part of the
  companion's state. Tearing out a diary page also deletes what they did on that day. The words are in `lines/visits/*.json`.
  Each friend also has three stories that go on (`next_chapter`): one chapter a visit from the second visit on, twelve in all, each story
  ending with a precious find for the figure. A chapter only counts once both have said their line.
* **What a visitor hears** is only about the figure: `may_tell` in `friends.rs` decides for each kind of event, and diary pages are not
  used, as the user's talks are in there. The same sentences are all of its life that `visit/small_talk.rs` gives to a language model, which may
  write a talk of a few lines about that day, a film, a book, the film they are watching, a story made up by turns or a crazy question; if it is slow, fails or
  writes anything else, they say fixed lines. For films and books `Search::look_up` is asked first if the user allows looking things
  up: with fixed words only (`Subject::question`), and what comes back is quoted text for a model without tools.
* **Remarks on a game** (`friends/board.rs`): the rules tell what was special about a move (`nudgeling_games::moment`). In a game with
  the user `comments_on_move` rolls by character (cheeky and cocky more, shy less), at most every 7 s and never over other words.
* **Content folders** (`packs.rs`, docs/PACKS.md): lines join the built-in ones before the first is said, dances and things go to
  the stage as paths. Only data, nothing is run; sizes are limited and what does not fit is left out.
* **Looking into files** (`inspect.rs` in `nudgeling-figure`, `inspecting.rs` in the stage): the menu's page and the
  `inspect` example read figures and content folders with the same code, in the stage always on a thread of its own.
* **Acrobatics** (`moves.rs` in `nudgeling-figure`): the whole body turns over around its middle (`Tumble`), hands and feet are
  held where they touch the floor. Hair and loose sleeves feel that. Other clothing springs use an upright frame with a
  bounded push (`Whirl` in `springs.rs`). During a tumble, linked skirt folds instead bend around
  the hips towards world gravity (`springs/skirt.rs`) before the springs resolve collisions.
  The stage draws how long each handstand lasts and whether it fails (`Fate` in `controller/gesture.rs`) and tells the daemon.
  Every attempt is practice (`Skill::Acrobatics`), and `fitness` brings the result back to the stage: longer, safer, less tiring.
* **Out of breath** (`breathing.rs`): every gesture has its `workout`. Spent, the figure breathes fast, deeply and through the mouth;
  far gone it stops to rest its hands on its knees (`CatchBreath`, only started by the stage) and has a worse balance.
* **Remarks**: while it stands on its hands and after landing it says something
  (`Stunt` in `life.rs`), unless somebody talks. The anchor stays, so two cartwheels lead there and back.
* **Hands that find their place** (`touch.rs`, `ik.rs` in `nudgeling-figure`): nose, ears, crown and so on are measured on the
  surface of each figure at rest and follow its bones, so a fingertip ends on the skin. They are measured again for
  each outfit, so that no hand floats where a skirt was. After a fall on its bottom (`is_sore` in `controller/carry.rs`) it rubs it. In a handstand the hips move so that the palms reach the floor.
* **Loose sleeves** (`sleeves.rs`): most files fix wide sleeves to the forearm. On loading they get a ring of eight spring chains;
  tight sleeves and those with bones of their own stay as they are. **Shoes** are found by their surfaces (`wardrobe.rs`); barefoot the figure stands lower.
  Taken off, they stand on the floor (`nudgeling-stage/src/shoes.rs`): the user can move them with the mouse, and the garment `shoes:out`,
  which the stage adds while they are off, hides them.
* **Looks** (`KHR_materials_variants`) can have clothes, shoes and a body of their own: a surface whose material is never drawn (`MASK`, alpha 0) is not
  there in that look. The figure changes its look behind the little cloud of the morning (`bedtime::puff`).
* **Pajamas** (`pajamas.rs`): sewn on loading from cuts through the body, as more primitives of the model that no look shows. They need materials
  called "...skin" and "...cloth"; without them the figure sleeps in its clothes. While they are on, only the skin beside them is drawn.
* **Shoes on the floor** (`shoes.rs` in `nudgeling-stage`): the renderer draws their part of the model a second time as it lies in the file
  (`Left` in `rig.rs`). They keep their place on the desktop, the window grows in steps to show them, and the figure walks there to put them on.
* **Signs above the head** (`emotes.rs` decides when, `effects.rs` in `nudgeling-stage-ui` draws): hearts, notes, sweat, steam, a question mark,
  a vein and lines of gloom (only while it shows anger or sadness in full) and a large drop (embarrassed),
  a bubble at the nose (asleep in bed), a light bulb (it has found an answer), an exclamation mark (a fright). Few at a time, painted by egui without any area for the mouse, no frame is asked for while there is none. Switch `comic_effects`.
* **Blushing** (`blush.rs` in `nudgeling-figure`): the blendshape if the file has one, otherwise two soft marks the shader puts on the skin.
  Their place is measured on the face of each figure at rest (`Cheeks`) and goes with the head bone; only the material of the face takes them.
* **Things for the weather** (`weather_props.rs`): umbrella, hand fan, scarf and breath belong to the gestures `Shelter`, `Fan` and `Shiver`.
* **Notes** (`notes.rs` in daemon and `nudgeling-stage-ui`): every third short text goes by paper plane or sign instead of the bubble if it is not
  spoken: reminders, alarms and remarks, never a question or an answer.
* **Watching its hands**: `Gesture::watches_hand` says when its eyes follow a hand of its own, `blinks_at` when it blinks.
* **Body parts**: `Rig::places` (`parts.rs` in `nudgeling-figure`) gives every part as a line with a radius, from the bones as they are posed
  right now, so it holds while sitting, lying and close up. `Touch` takes the part nearest to the viewer under the pointer, else the nearest
  beside it (hair, sleeves, a skirt); private places come first. The answers are in `companion/parts.rs`, on top of the usual patience:
  tickling feet, legs and sides counts as poking, anything else stroked as care. The model hears for three minutes where it was touched.
* **Touch**: petting on and on makes it melt; repeated poking annoys it, then it sulks. Stroked in a private place it is
  embarrassed and says no, sometimes with a gentle push at the pointer; then (in a bad mood at once) it says "hands off" and
  flings the pointer away, then it sulks. That never counts as care, brings no hearts and is not told to the language model.
  For both the stage moves the real pointer (`shove.rs`), the only thing outside its window it touches: about a third of the
  figure's height aside, or to the left or right edge of the same screen. Only if the pointer is on the figure when the hand
  gets there, and it lets go as soon as a button is down. Wayland does not allow it, there only the hand moves.
* **Alarms and pomodoro**: calendar-day based (safe across clock changes); an alarm nobody could
  notice (no stage, no voice, shutdown) rings again later and says when it was meant for.
  `recurrence.rs` says when one comes back: on days of the week, or every 15 minutes to 24 hours, then silent in the quiet hours. For drinking
  and stretching the figure joins in (`Habit`). A pomodoro may have a goal, which it asks about in the break.
* **Appointments** (`appointments.rs`): day, time, length, title; a reminder ten minutes before. Local time, so a clock change moves none.
* Fixed lines go through `Conversation::say`, which never cuts into a turn, and are shown as a
  bubble. The model sees the state only in the per-turn `[Kontext: …]` block (KV cache). What the figure is
  doing stands there too (`doing.rs`): pastime, film, catch, how it sits, what it was just asked for, and for half an hour what it did before.

Greetings, hints, wishes and idle actions pause for fullscreen apps, conversations, running actions, in the quiet hours (except the
silent greeting) and when the user is away. Alarms at a time and the pomodoro always ring, in a meeting without a sound.

### Initiative engine ✅

Bored, the buddy may push a window 60 px to get attention (`initiative.rs`, `Life::nudge_a_window`).
**Off by default** (menu "Fenster anstupsen", console `nudges on`). It acts only if *all* gates are open; `nudges` without
an argument names the first closed one:

* allowed by the user; not in the quiet hours (22:00-08:00, `quiet <from> <to>`); no fullscreen app
  (an unknown state counts as one); not talking, moving or sitting;
* hands off keyboard and mouse for 8 s, but input within the last 5 min. Backends without
  `idle_time` (Wayland) therefore never act;
* no touch or conversation for 15 min; at least 25 min since the last time and at most 2 per hour;
* `initiative_drive` of at least 0.45.

Never the window in use, a maximized or tiny one, or one hidden behind another. `nudge [push|squeeze|peek]` does it at once,
whatever the gates say (for debugging; not in the menu).

---

## 7. Resource budget (target: 24 GB VRAM, 96 GB DDR5)

| Component | VRAM | RAM | Notes |
|---|---|---|---|
| Stage | 0.2 GB for the graphics driver, 0.3 GB with a figure | not measured | idle ~2 % of one processor core (Intel graphics) |
| LLM, e.g. 24–32B dense Q4_K_M | 15–19 GB | — | or MoE (e.g. 30B-A3B) with experts offloaded via `--n-cpu-moe` |
| Vision projector (`--mmproj`) | 0.6–1.2 GB | — | only loaded with vision-capable models |
| KV cache 16k ctx (q8_0) | 1–2 GB | — | `--cache-type-k/v q8_0`, flash attention |
| STT whisper large-v3-turbo (q5) | 0.6–1.0 GB | — | or CPU (≈ real-time ×5 on modern CPUs) |
| STT TinyASR (instead, setting `ears`) | 0 | ~0.1 GB | on the processor, 4 threads at most |
| TTS Qwen3-TTS 0.6B or 1.7B (CrispASR) | see `catalog.rs` of the setup | — | on the graphics card |
| Embedding model (optional) | 0 | size of the model | a second llama-server on the processor |
| VAD Silero | ~0 | 1.2 MB | CPU, plain Rust |
| Headroom (compositor, browser, games) | ≥ 1.5 GB | — | daemon checks free VRAM before model load ⏳ |
| **Sum** | **≈ 20–23 GB** | **< 4 GB** (+ offloaded MoE experts up to ~70 GB) | |

**Watches games** (`Life::watch_game`, setting `watches_games`, on at first): while a game (see below) fills a monitor, the figure sits
on another one with popcorn, in turns with a gamepad, and looks over. If it stands on the monitor with the game, it walks
over once; with a single monitor it leaves the game alone. It stops when the game ends, is minimized or the quiet hours begin.
With `comments_games` (off at first, as it takes pictures without a question) it says a sentence about the game after 90 s and then every 4 to 8 min: a
picture of the game's window goes to the vision model on this machine (`View::Game`, no tools) and is dropped; neither diary nor conversation hear
of the words. It says nothing if the card is short of memory (same limits as below) or does not tell, if the picture is black, or if there is only a menu.

**Room for games** (`playtime.rs`, setting `makes_room`: `always`, `auto` or `never`): a window in front that has a monitor to itself for 5 s and is no
browser, player or slide show counts as a game, until its window is gone (10 s), smaller (2 min) or minimized for 30 min. With `always` the models
then make room; with `auto` (at first) only when twice in a row less than 10 % of the card or 1.5 GB is free, and until the game ends. The
reading counts all programs (Windows performance counters, `amdgpu` on Linux); a card that does not tell counts as full.
`VoiceStack::make_room` lets the turn end and stops the servers it started on the card; the embedding model runs on the processor and
stays. `Conversation` lives on with its history (`Rest`): fixed lines without a voice, or the remote model if the user allowed one.
Afterwards `come_back` starts the servers on the same ports, four times at most. If a game runs already when the daemon starts, the
models wait for its end, with `auto` only if they would not fit beside it (size of their files plus a quarter). Hiding the figure frees only the stage's share.

---

## 8. Platforms

### Windows ✅
Full support: enumeration, moves, fullscreen detection, cursor, icon beside the clock, shortcut, test window.

### Linux / Wayland
Wayland forbids clients from inspecting or moving other clients' windows and from
global positioning/stacking. Strategy:

| Compositor | Window control | Status |
|---|---|---|
| Hyprland | `$XDG_RUNTIME_DIR/hypr/<sig>/.socket.sock`: `j/clients`, `j/activewindow`, `j/cursorpos`, `dispatch movewindowpixel exact` (floating windows only; tiled → `WindowStateRefused`) | 🟡 implemented; its unit tests pass on Linux, it has not run against a live Hyprland |
| KDE Plasma | KWin script loaded via D-Bus, exposing a bridge object (`zbus`) | 🟡 implemented; adapter tested against a KWin played by the test, script logic against mocks, **never run in a real Plasma session**. Coordinates assume that XWayland programs scale themselves (Plasma 6 default) |
| GNOME / others | no API → `FallbackDesktop` (pantomime: avatar acts, window does not move) | ✅ |
| X11 sessions | EWMH via `x11rb` | 🟡 tested on Xvfb with a window manager played by the test, not yet with a real one |

Detection (`linux::SessionEnv`) uses `HYPRLAND_INSTANCE_SIGNATURE`, `XDG_CURRENT_DESKTOP`,
`XDG_SESSION_TYPE`. **Every adapter is crash-free**: missing access → `Unsupported` +
empty `Capabilities`, and the daemon degrades instead of failing.

Overlay on Wayland: xdg-shell has no always-on-top, no absolute positioning, and global
cursor position is only known while hovering the surface. Fallbacks, in order:
1. Run the stage via XWayland (without `WAYLAND_DISPLAY`): always-on-top, positioning and input
   shapes should work, not tried yet; the daemon streams the cursor from the compositor IPC (`cursor`, 15 Hz while it moves).
2. Later: a `wlr-layer-shell` overlay layer (Hyprland, KWin, Sway) ⏳.
3. If passthrough is unsupported: shrink the overlay window to the avatar bounds and move it.

### macOS 🟡
Stub adapter (`Unsupported`); planned: CoreGraphics window list + Accessibility API moves
(requires user permission).

---

## 9. Security model

Principle: **the LLM never gets ambient authority.** Everything it can do goes through
typed tools with a policy check; anything seen via camera/screen/web is untrusted input.

1. **IPC hardening** ✅: loopback-only bind; WebSocket handshakes carrying an `Origin`
   header are rejected (blocks browser pages / DNS rebinding); strict hello + version check;
   malformed messages are dropped individually. Every run draws a random token into
   `<data dir>/session-<port>.token` (readable by the user only) that the stage must present.
   **The user's devices** have a door of their own (TCP and UDP 47801, `nudgeling-link`), open only while a pairing runs or a device is
   paired, and only for addresses of the network at home. Everything is encrypted with the Noise protocol (`snow`). A new device needs the
   code that the computer shows (12 characters, five minutes, five attempts, one device); it is mixed into the handshake, so neither side
   gets anywhere without it. Afterwards both know each other by their keys (`devices.json`, on the phone in the private folder of the app).
   Calls for the computer on the network name neither the user nor the computer.
   Sound of a microphone is only taken from the device that has the figure, while its user has it open.
   Devices can talk to the figure, bring it over and fetch the file of the current figure, nothing else: `/` commands are for the stage only,
   and questions for consent are only asked at the computer.
2. **Tool registry** ✅ (`tools.rs`): the conversation only knows `ToolRegistry`; every tool declares a JSON
   schema and a risk tier, unknown names are refused:
   * `safe` — run directly (expressions, gestures, look-at, reading the window list, memory recall,
     the user's alarms and appointments, which only make the buddy say something (private while others watch), the weather: no arguments, fixed addresses, and the
     answer is put together from checked numbers and own words, `launch_app`, see 3, and `copy_text`, which puts a text
     into the clipboard and never reads it, `take_name`, and `look_in_mirror`, whose picture shows the figure and nothing
     of the desktop, and `work_on_notepad` (private), which only starts the writing: the text on the notepad never enters the
     conversation, so nothing in it can call a tool, and `read_notepad`, the same for reading aloud).
   * `confirm` — the user has to press "Ja" in the speech bubble (`confirm.rs`; `forget`, every plugin,
     `look_at_window`, `look_through_camera`, `read_file`; planned: move a window the user didn't name, write a long-term memory
     about a third person).
     A spoken or typed "yes" does not count (misheard speech, the buddy hearing itself). No answer within
     30 s, no stage, or talking over it means no. The question is built from checked data, not from the
     model's words; the buttons ignore clicks in the first 0.7 s.
   * ✅ **Full access** (`Settings::looks_freely`, off by default, second click to switch on): the three tools that only look (`Tool::looks`)
     run without a question, logged as `full_access`. Counts only while no remote model is set up (`VoiceConfig::thinks_only_here`) and
     nobody else watches. It switches on reading and keeping titles, typing and songs; each can be switched off alone (`Settings::spared`), and
     the choice made before counts again after it. Whatever changes, deletes or starts something still asks, and everything seen still counts as from outside.
   * `forbidden` — never exposed (shell, changing files, reading keys and password stores, closing/killing windows,
     keyboard/mouse injection, network requests to arbitrary URLs).
   * ✅ Plugins (`plugins.rs`): `<data dir>/plugins/<name>/plugin.toml` declares one tool and names its program. Arguments
     go as JSON to its standard input, never to a command line; 4000 bytes of its output go to the model. The question
     shows every value (one line, 200 letters at most), there is no way to skip it, not even for the plugin. The answer
     counts as written by others, as with a window: no other tool in that turn, the local model finishes it, and neither
     audit log nor diary keep it. A plugin is a program with the user's rights, not a sandbox.
3. **App launch** ✅ (`apps.rs`): entries from `<data dir>/apps.toml` (`name → absolute path + fixed args`) and, on
   Windows, programs in the start menu (`shell:AppsFolder`, started as if clicked). The model says a name, the lists decide
   what it means. It starts without a question, because the user has just asked for it, at most four times a minute, and never after
   a result from outside in the same turn. No documents, web pages, scripts or uninstallers, no
   command line, nothing of the model in an argument.
4. **Window interaction limits** ✅/⏳: moves only (no close/resize/input), never maximized
   windows, clamped to the screen with ≥ 120 px visible ✅, one at a time ✅, abort when the
   user grabs the window ✅; never elevated windows ✅ (UIPI/drift); the model gets at most six moves a minute ✅.
5. **Prompt-injection containment** ✅: a picture goes to the model in a request of its own without
   tools; only the answer comes back. After such a result (`Tool::outside`) every further tool call of
   the turn is refused, and later turns only see that it looked and what it said about it. The diary (`recollection.rs`) gets neither.
6. **Autostart** ✅: an entry of the current user (`HKCU\…\Run`, on Linux `~/.config/autostart`), only by the switch in the
   menu, only for the usual data directory; uninstalling removes it.
7. **Privacy** 🟡: `look_at_window` ✅ (`eyes.rs`) takes one picture of one window or of the monitor with the pointer (Windows, `BitBlt`) after a click on "Ja",
   or without one after "Ja, für diese Sitzung" (`Lasting`, in memory only, never for the webcam),
   or by itself of the game the user plays if `comments_games` is on, or of their work with full access;
   says so in a bubble (not for games), keeps it in memory only and drops it; offered only if the model has an
   `mmproj` and the backend can capture (Windows via `PrintWindow`, X11 via `GetImage`). On Wayland (`linux/portal.rs`)
   only the screen: `capture_screen` asks the `Screenshot` portal with `interactive`, so the desktop shows its own window,
   and the file it hands over is read and removed (`capabilities().capture_screen`; whatever the model names as target, the
   question then is about the screen). 🟡 tested against a portal played by the test, **never with a real one**. X11 has no
   picture of the whole screen yet.
   Webcam 🟡 (`look_through_camera`, Windows `MediaCapture`, Linux V4L2 through `linuxvideo`, MJPEG or YUYV): offered only if there is a camera; each look needs a "Ja",
   opens the device for one picture (about a second, bubble "Kamera ist an") without the microphone and closes it.
   Tested with a played camera and made-up frames, **on Linux not yet with a real one**. `RoutingPolicy::LocalOnly` can be forced for
   vision requests so images never leave the machine; memories are inspectable/deletable, and what is deleted goes from the backups too.
   The figure's portrait (`look_in_mirror`) contains nothing of the user's and needs no question; it too only goes to the local model.
   The words about its looks stand in the system prompt and so reach a remote model if the user set one up.
   Weather (`weather.rs`): **off until the user names a place** or lets the system find it. A typed name goes to Open-Meteo once,
   afterwards only coordinates rounded to about a kilometre do. A town is stored, a location never is; neither is logged. If an
   online model is configured and asks for the weather, it learns the name of the town. Deleting the place deletes the backups too.
   Songs (`song_info.rs`, tool `song_info`): only when the user asks about the song that is playing, title and artist go to the
   Wikipedia in the language of the figure, then in English, and at the same time to MusicBrainz (`song_facts.rs`: year, album, genre; one
   question per second, often busy, so it asks again for six seconds at most). If neither knows the song itself, the web search is asked.
   No lyrics: LRCLIB does not say under which terms its texts may be used. A switch (`looks_up`) takes the tool away.
   Other questions (`web_search.rs`, tool `web_search`, same switch): the model gives a few words, which go to the public MCP server of Exa
   (limited without a key), or to the Wikipedia if that fails. Used-up searches come as an ordinary answer with `ai.exa/rateLimited`, a wrong key or one
   without credit as an error with 401 or 402; then it asks once more without the key. The figure says it once a day, the bubble and the settings show it
   every time. The user's key (`api_key.rs`) is in the password store of the system and goes only to Exa. Mail addresses and long numbers are refused, words are never logged. Titles and
   passages come back as text from outside: only one more search may follow in that turn, no other tool, and no page is ever opened,
   no form filled in, nobody signed in.
   Small models often only say that they search (Qwen3.5 4B: 38 of 96 answers wrong). So `needs_looking_up` adds a hint to questions, and if the
   model then only announces a search, the daemon searches with the question of the user, whose words may go out. If the user asks for a
   search or about the song that is playing, nothing is said before it was looked up: that would be made up. Afterwards 2 of 96 wrong, Gemma stays at 0.
   Questions with "I" or "my" are left to the model, so nothing personal goes out by itself. `tool_choice: required` did not help: it goes on talking.
   The user sees the words and up to four pages (`show_sources`), sent once the last sentence is done; nothing of it is stored. Addresses come from
   outside: `WebPage::host` lets only http(s) with the name of a website through (no files, programs, numbers, ports, names at home or "user@"), in
   the daemon, on arrival in the stage and again at the click. The site stands before the title, which can claim anything. Only a click opens it.
   The program checks the words, not the model (`search_words.rs`): what stands in window titles, memories, names of appointments, results of
   tools or answers about a window or file goes out only if the user said it in their last four messages, or agreed with a short "yes" to what
   the figure proposed. Names of songs may go out. After a look at a window, a file or a picture there is no search in that turn. It compares
   words: what a model spells letter by letter or translates, it does not recognize.
   Updates (`updates.rs`, `download.rs`, `unpack.rs`): once a week GitHub is asked for the latest stable release of llama.cpp and CrispASR
   (switch `looks_for_updates`, message `look_for_updates`). Only programs in `runtimes` count, only the kind for the same graphics card, and
   only files with a SHA-256 from the repository itself. After a yes they are unpacked beside the old ones, `VoiceStack::change_programs`
   tries them out and goes back if they do not work, then `voice.toml` changes. The old folder goes with the next start.
   Nudgeling itself (`updates/itself.rs`, same switch): once a day the latest release is compared with the own version. If it is newer the figure
   asks from a corner of the screen, every day until it is installed; nothing is loaded without a yes. The installer needs a SHA-256 and
   an address in the own repository. The program then ends (`Ending::Update`) and starts it with `--update`: it waits until the files are
   free, moves the old ones aside, installs, puts the old ones back if that fails, and starts Nudgeling again, which tells how it went.
   What went wrong stands in `logs/update.log`. A copy that was not installed, and Linux, only offer to open the page of the release.
   Typing (`windows/key_presses.rs`): raw input wakes the daemon and it **only counts**; which key it was is never fetched from
   the system, so there is nothing that could be stored. Windows only, a switch in the menu. Window titles used for remarks,
   and names of songs, are by themselves neither stored nor logged nor given to a model, and there is a switch as well. Only if the user talks about
   the music the model may ask for the name of what plays (`now_playing`), as it may for the titles of the windows. A second switch, **off by default**, is the
   user's consent to more: title, program and time per day go to SQLite for 30 days (`windows_used`) and the longest used ones into
   the context of every turn, also to an online provider if one is configured. They are cut to one line of 120 characters without
   brackets and quotes and marked as data. Withdrawing the consent deletes all of them and the running talk. The same goes for the songs (`remembers_songs`, `songs_heard`): name and number of
   times per day, 30 days, the five most played in the context. Of other keys only Ctrl is looked at, in the moment of a click (`control_key`).
8. **Audit log** ✅: every tool invocation (args, tier, decision, result) in SQLite, console `audit`; the last
   5000. Of memories and window titles it only notes that the tool ran, so forgetting really forgets.
9. **Initiative gates**: see §6 — fullscreen protection, typing protection, quiet hours.

---

## 10. Data flows (examples)

**"Schieb das Fenster nach rechts!"** — STT text → LLM emits `move_window{target:"focused", direction:"right"}` →
policy (`safe` for the focused window the user referred to) → `ActionRunner.execute` → phase protocol above →
`TaskSucceeded` + `PhysicalEffort` stimuli → mood update → short spoken reaction.

**"Was ist das für eine Pflanze?"** — intent requires vision → `confirm` (camera) → single webcam frame →
`LlmRouter` picks a vision-capable provider (local `--mmproj` preferred) → answer streamed to TTS →
optional memory `preference: user owns a Monstera`.
