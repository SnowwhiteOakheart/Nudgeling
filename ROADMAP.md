# Roadmap

Only what is still open. What is done stands in [CHANGELOG.md](CHANGELOG.md), how it works in
[ARCHITECTURE.md](ARCHITECTURE.md). As of 2 January 2027.

## Built, but not tried for real yet

All of this passes its tests, but only with played parts, made-up files or pictures. Somebody has to try it.

**The figure on the real desktop**
- dragged windows: whether it runs after them at the right moments, and how being squeezed, stumbling and landing on the next window feel
- looking over windows, hiding behind them in hide and seek, and the ladder at high windows: whether places are found often enough
- behind the windows: whether it finds free places quickly enough without running to and fro
- windows side by side with real programs, above all those that do not get small; whether the way a window gives way under it is smooth
- a program that flashes in the taskbar: whether Windows tells of every one, whether the right button is found (tried with four programs), and
  whether the figure comes at good moments
- the ladder without flicker: the cause is gone in the tests, but only a real screen shows a single wrong frame
- a ball from window to window with a visitor: whether two fitting windows are found often enough, and how it looks when one is moved
- the way to the clock for alarms, being thrown into the air and hanging from the edge: whether that is fun or in the way
- behind the windows: how it feels to be shoved aside by a dragged window, up to the edge of the screen
- a menu that is moved, also over to another monitor with another scale
- a friend and the figure talking close together: whether the bubble that matters is always in front
- its body in a talk: gaze, listening, movements for words, and how walking starts and stops
- the character: whether its growth over weeks feels right
- playing cards alone with the figure and with a visitor: whether the pace, the remarks and the size of the panel are right, and
  whether both halves of the table fit together
- breaks together: whether the pace of the exercises suits, and whether it notices rightly that somebody joins in
- the end of the working day: whether what is said as an answer is understood as the plan
- finds: whether they come at good moments and not too often
- face to face: whether the small gestures come often enough, and whether the hand at the mouse pointer is nice or in the way
- tea, book, cards and mirror face to face: whether they come at good moments, and how a game of cards goes over from the sofa and back
- making faces, also those as in an anime: whether they come at the right moments and not too often, and how the sounds that go with them come out in each voice
- the diary as a book: leafing with a real mouse, and whether what it says about the pages is nice or too much
- the question of the day, anniversaries and the look back at a month in everyday use
- its own place: whether pieces come at a good pace, and whether they are in the way on a full desktop
- stories of visitors that go on: whether one chapter a visit is right
- content folders of other people, switched on and off in the menu
- goals over days, late nights, long absences and the wish for a rematch in everyday use

**Full access and files**
- the remarks about what you are doing: whether they come at good moments and are worth hearing
- PDF and office files dropped onto the figure, and asking about a real PDF; other real files are read correctly
- having dropped files read aloud; the words in a photo or a scan (a drawn picture with German text is read without a mistake)

**Without a language model**
- opening programs and pushing windows by fixed phrases, with real programs and windows
- whether "Do you mean …?" comes at the right moments, and how often a spoken sentence is taken for an errand by mistake
- showing a button and watching a progress bar in everyday programs (reading the labels is tried with the taskbar only), and whether
  the frame and the figure beside it look right
- understanding by meaning with a real embedding model: the limits in `gist.rs` are chosen, not measured

**Sound, voice and camera**
- the unfiltered microphone: whether the speech recognition really does better with it, and with which drivers it works
- being called by names in Chinese, Japanese and Korean speech
- the feeling of each sentence in face and voice, and whether the moments when it asks how something went are good ones
- the voices and the translated lines of the ten languages, judged by people who speak them

**Models and downloads**
- remote models with a real key (OpenAI-compatible, Gemini, Anthropic)
- a real update of llama.cpp or CrispASR

**Graphics cards and systems**
- Intel graphics cards (Vulkan); NVIDIA cards and the AMD graphics chip of a notebook processor (Radeon 860M) work
- a conversation of several turns on such a chip: in the only answer measured so far (0.11.0) the voice began after 11.5 s
- Linux on a real computer: X11 and Wayland windows, Hyprland, Plasma with the KWin script
- Linux: the webcam, the picture of the screen through the portal, and the packed archive
- a real crash while a window is narrowed, and a graphics card without room for the models

**Figures**
- faces with ARKit's shapes, and figures without VRM data
- figures with several outfits, changing colors, moving textures or texture changes from VRM 0.x

## Not built yet

**Platforms and packaging**
- An overlay layer for Wayland (`wlr-layer-shell`); needs a wlroots or Plasma session
- The Microsoft Store, as an MSIX package. It is free for individual developers, and the Store signs the package, so Windows does not
  warn. Nudgeling stays free and open source and gets no certificate of its own. Package, checks, texts and a guide are there
  (`package-msix.ps1`, `test-msix.ps1`, [docs/store/SUBMISSION.md](docs/store/SUBMISSION.md)). Still to do:
  - account, name and submission, which only the user can do
  - try the visible window, sound, microphone, webcam, location and the setup assistant inside the package
  - what the Store says to loading llama.cpp and CrispASR; if it refuses, their Vulkan editions go into the package
  - a native speaker for the Chinese page
- An AppImage or Flatpak for Linux; so far there is an archive
- macOS: the adapter (CoreGraphics, Accessibility) is an empty stub; needs a Mac

**A better web search**

The search itself is there (`web_search.rs`, switch "Look things up"), private words stay here (`search_words.rs`), it may search twice, and the
user sees the words and the pages and can open them. It says when the free searches are used up, and takes a key of the user's own. Gemma 4 12B
and Qwen3.5 4B search when they should and keep to what they found (`search_trial.rs`, 2027-01-02). The small one still likes to make things up
when it is asked nothing that can be looked up.

Why Exa: it answers a program without an account or a key. Google takes no new customers for its search interface, that of Bing was switched
off in 2025, and Brave wants an account with a credit card (as of January 2027). Reading the result pages of a search engine
without its interface breaks easily.

Ruled out for good: opening any address, filling in forms, signing in or loading files. A page could give orders to the model, and together
with full access it could carry private things outside.

**Lighter speech recognition on the processor (TinyASR)**

[TinyASR](https://github.com/dkaraush/tinyasr) is pure Rust without dependencies and reads speech on the processor. Tested on 2027-01-02
(revision `82df8aa`, Apache-2.0, Core Ultra 9 290HX Plus with 4 threads, RTX 5090 Laptop) against the present Whisper large-v3-turbo.
The result: worth it **as an option**, and as the better choice where Whisper finds no room on the graphics card. Whisper stays the standard.

| | Whisper | TinyASR |
|---|---|---|
| Wrong words, real speakers, German (FLEURS, 55 recordings) | 6.5 % | 8.4 % |
| Wrong words, real speakers, English (55 recordings) | 4.8 % | 8.2 % |
| Wrong words, 28 German commands and sentences (Qwen3-TTS), clean | 8.8 % | 11.5 % |
| The same, noise 10 dB below the voice / as loud as it | 12.2 % / 29.1 % | 11.5 % / 25.0 % |
| Names found, 6 sentences in 3 levels of noise | 12 of 18 | 10 of 18 |
| Made-up noises that became words (7 noises, 2 languages, before `hearing.rs`) | 13 of 14 | 0 of 14 |
| One command, median | 0.08 s on the card, 7.8 s without it | 0.06 s (one thread: 0.08 s) |
| Memory | 1.2 GB on the card, 0.6 GB beside it | about 0.1 GB, nothing on the card |

Names of programs inside German ("Öffne mal Visual Studio Code") came out as well as with Whisper. It builds for Windows (MSVC) and passes `cargo check` for Linux.

- **Where to use it**: when `card_room.rs` would take Whisper off the card, while gaming (`make_room()`), and as a choice in the settings.
- **What it needs**: recognition behind a trait instead of `SttClient` alone; the packs in `nudgeling-setup` and on a change of language
  (`fr-de`, `en-es-it-pt`, `en-ru-uk`, `zh`, `ja`, `ko`, 30–37 MB each, and 2 MB for the VAD); a pinned revision and `licences.rs`.
- **Mind**: it gives no confidence, so the thresholds of `hearing.rs` do not apply, its own VAD has to do that work. Another language than
  the chosen one often becomes nonsense, where Whisper copes. Very short words in loud noise ("Ja.", "Komm her.") are lost. Its live mode
  reads the open sentence again and again and took about 15 to 30 % of the length of the recording; whole utterances are enough for us.
- **Not tested yet**: a real microphone, children, dialects, other voices in the room, calls while the figure speaks (`talk_over_test`),
  slow processors without AVX2, the other languages.

**The figure on other devices: phone and Holo-Pod**

Both show the figure away from the desktop, while the daemon with language model, voice and memory stays on the computer. So they share
one core and one connection. There is one figure: it leaves one device through its door and arrives on the next. What a device can do is
told by abilities (shows the figure, plays sound, hears, sees, controls, has light), not by its kind. That way the phone can be the
remote control while the figure is in the pod, which has neither touch nor menu.

- *Phone* (Android and iOS): the core stays Rust, the surface is native (Kotlin with Jetpack Compose, Swift with SwiftUI), with a narrow
  bridge between them. Without the computer it has a small life of its own: the figure, caring for it and fixed lines.
- *Holo-Pod* ([docs/diy-pod](docs/diy-pod/README.md)): the stage for Linux on a Raspberry Pi 5, full screen, upright, mirrored, on black.

1. Feasibility, built ([mobile/README.md](mobile/README.md)): Snowwhite in an Android app, can be lifted and dropped, plays gestures; view
   on black that can be turned over, for the optical test of the pod before anything is bought. In the emulator of a Pixel 7 (1080 x 2400)
   it keeps 60 pictures per second, with about 3 ms of processor work each and 180 MB of memory; that computer is far faster than a phone.
   The library for iOS and the stage for the Pi compile. Still to do:
   - frame rate, memory and heat on a real Android phone, and the optical test with a clear sheet
   - iOS: link and run it, which needs a Mac; Pi: link the stage and measure it on the device
2. Core, built: the stage without its desktop window in a room of fixed size, whose picture steps back for bed and sofa; touch made for a
   finger; and the small life without a daemon: needs, mood, bond, sleep, pastimes and fixed lines, by the rules of the desktop, kept
   on the phone. In the Android app it is fed, petted, carried, sent to bed and danced with. Tried in the emulator only. Still to do:
   - a real phone, as in step 1, and TalkBack; iOS has the functions for Swift, but no app yet
3. Connection, built: the phone is paired with a code (icon beside the clock → Phone), encrypted, at home only, on a door of its own with
   fewer rights than the stage. The figure walks through its door from one device to the other, its file goes along, bond and needs are
   one, and it can be written to from the phone wherever it is. Without the computer it still comes over, and both sides are brought
   together later. Tried with a second program on the same computer and in the emulator. Still to do:
   - a real phone in a real Wi-Fi, above all finding the computer without an address, and the question of the Windows firewall
   - content folders, clothes from them and photos do not go along yet
   - before the next release of the desktop program: hide the menu entry, or announce it together with the app (changelog, privacy page)
4. Voice, built: the computer makes it with its emotions, the device plays it and reports the start for the lip-sync; the microphone of the
   phone is opened with a button, and the figure can be interrupted if the phone cancels its own echo. Tried with the real models: a
   question asked aloud by a second program, and the app in the emulator, without its sound. Still to do:
   - a real phone: how the voice sounds and whether the lips fit, the microphone, the echo, Bluetooth headphones
   - the pod needs echo cancellation of its own, or listens only while the figure is silent (that works already)
5. The clients: Android app; pod with its light ring following the mood, protection against burn-in, wings that fit the narrow picture,
   and the camera only on request; then the iOS app, which needs a Mac.
6. Stores: test versions, privacy, age rating, submission. Apple wants an app that works without another one (4.2.3), Android 17 a
   permission for the local network.

Open for the pod: frame rate and memory on the Pi, and how dark hair and clothes look, since black is invisible in the reflection.
Not planned at first: use away from home and push messages, which need a server or a VPN; a language model on phone or pod.

**More interaction with windows and the taskbar**

Built from this list on 2 January 2027: looking over and hiding behind windows, windows side by side on request, a window that gives way
when the figure lands on it, being thrown into the air by it, catching its edge, the way to the clock, cheering on a progress bar,
pointing at a program that flashes in the taskbar, and a ball from window to window with a visitor.

Worth building, roughly in this order. Whatever moves real windows stays behind `nudges_windows` or a request, and pranks behind `mischief`.
- *Hammock between two windows* with the ropes and hooks it has for climbing down. Nice to look at, but it needs a pose of its own, and two windows
  with the right gap are rare.
- *Notes pinned to a window* that go along with it and hide with it.
- *Between the windows*: in front of one and behind another, and looking around the side. The renderer knows only one window that covers it so far.
- *Climbing up the side* of a window or the screen, and hanging from a lower edge. Needs new movements that look right with every figure.
- *Sitting on the taskbar* with its legs before it, and riding along when a taskbar that hides itself comes up.
- *The recycle bin*: looking in, or throwing a ball of paper at it.

Weighed and left out:
- Flicking windows so that they slide and bump into each other: it disturbs the order of the user's work and helps nobody.
- Pushing away windows that distract during a pomodoro: it can only guess from titles, and a wrong guess takes away the window somebody works in.
- Light in the colors of the window behind it: that needs pictures of the screen all the time, for an effect one hardly sees.
- Pulling at the mouse pointer: the pranks have something like it already.
- Pushing a large window together with a visitor: seldom seen, and much to keep in step.

## Known limits

- Holding a key to talk does not work while a program with administrator rights is in front.
- The mouth moves by the vowels in the sound. Consonants such as m and p do not close it by themselves.
- The wheel around the figure does not close by a click elsewhere on Wayland.

## Ideas, not planned

- A way to donate, once more people know Nudgeling. Nothing in the program will depend on it.
- A separate edition for adults (18+) with other reactions, only with an age check and only for figures that are clearly
  adults. This edition stays suitable for young people.
