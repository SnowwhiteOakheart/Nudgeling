# Roadmap

Only what is still open. What is done stands in [CHANGELOG.md](CHANGELOG.md), how it works in
[ARCHITECTURE.md](ARCHITECTURE.md). As of 2 January 2027.

## Built, but not tried for real yet

All of this passes its tests, but only with played parts, made-up files or pictures. Somebody has to try it.

**The figure on the real desktop**
- dragged windows: whether it runs after them at the right moments, and how being squeezed, stumbling and landing on the next window feel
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

Ideas to deepen how the figure treats real windows and the taskbar as its world, building on `ActionRunner`, `Percher`, `drag.rs`, `Renderer::hide_behind`, UI Automation (`controls.rs`), and visits (`visit.rs`). Anything that moves real windows stays opt-in under `nudges_windows`, drift-checked, and refuses maximized, minimized, or elevated windows; anything that plays pranks stays opt-in under `mischief`. Reading taskbar elements via UI Automation is Windows-only and must degrade cleanly elsewhere via `DesktopError::Unsupported`.

*Taskbar as a live street* (`controls.rs`, `layout.rs`, `app/platform.rs`, `around.rs`)
- **Notification messenger**: inspect taskbar buttons through UI Automation (labels and state only, never window contents) for flashing apps or unread badges/labels, walk to that exact button rect, and tap or point at it to alert the user.
- **Taskbar landmarks**: walk to the real Windows clock for alarms and upcoming appointments (knocking to get attention), to the battery icon when `around.rs` notices low power, and beside the speaker icon while dancing to music. Fallback to the nearest monitor corner where UI Automation cannot find the icon or on non-Windows systems.
- **Sitting on the taskbar edge**: sit directly on `rcWork.bottom` with legs dangling in front of the taskbar instead of stopping above the floor line. Requires keeping the taskbar region clickable only on the figure's silhouette so taskbar clicks still pass through.
- **Auto-hide taskbar**: detect when `rcWork.bottom` shifts because an auto-hide taskbar slides up or down, and react by being lifted, stumbling slightly, or surfing along the moving edge.

*Tactile window physics and climbing* (`perch.rs`, `actions.rs`, `interpolator.rs`, `life/drag.rs`, `nudgeling-figure`)
- **Landing bounce (weight)**: landing or jumping onto a non-maximized title bar dips the real window 4 to 6 px downward for about 150 ms and springs it back smoothly. Opt-in via `nudges_windows`, drift-checked, skipped on maximized, minimized, or elevated windows, and throttled so rapid hops do not jitter the desktop.
- **Window catapult**: when the user yanks a perched window rapidly upward and stops, launch the figure briefly airborne by inertia before dropping it back onto the title bar (or catching another edge below if the window moved out from under it).
- **Cliffhanger ledge-grab**: when a perched window is jerked away fast, instead of always falling straight to the floor, sometimes catch the upper corner with both hands, dangle the legs and call out, then pull back up or let the user rescue it by dragging or clicking.
- **Climbing vertical edges and hanging underneath**: extend locomotion beyond top edges so the figure can climb up and down vertical monitor or window edges, and hang or shimmy along a window's lower edge or the upper edge of the monitor.
- **Window flick and domino**: a short running shove on a small window that lets it glide to a stop with friction inside safe monitor bounds; pushing one window into a neighbouring one transfers a brief, bounded impulse to the second window. Both stay behind `nudges_windows`, keep the drift check active, and leave maximized or elevated windows alone.
- **Hammock between two windows**: when two non-maximized windows sit at a suitable horizontal gap, hammer hooks into their opposing corners (reusing `AbseilKit` and Verlet rope mechanics) and sling a hammock between them to rest, read, or doze. Updates live while the user drags either window: pulling them apart stretches the hammock taut and bounces the figure upward; pushing them closer makes it sag deeply; closing a window drops the hammock safely.

*2.5D layering, hiding and ambient light* (`Renderer::hide_behind`, `hide_and_seek.rs`, `light.rs`)
- **2.5D Z-order sandwich and side peeking**: generalize `Renderer::hide_behind` from a single window's upper edge to a list of foreground occlusion rects so the figure can stand between window layers (in front of a back window, behind a front window), peek sideways around a window edge, or sit on a partially covered window and lean out past the edge.
- **Hide and seek behind real windows**: extend `hide_and_seek.rs` so the figure can hide behind open windows (not only outer monitor edges) and peek out from the top or side, keeping the same click-to-find flow and returning automatically if the window closes or moves.
- **Ambient window rim-light**: derive a subtle rim or fill tint for `light.rs` from the dominant colour of the window behind or beside the figure (going beyond the global `prefers_dark` flag), computed transiently from a tiny downsampled sample without storing or sending any pixels.

*Helpful and playful window tools* (`actions.rs`, `senses.rs`, `watching.rs`, `showing.rs`, `life/mischief.rs`, `shove.rs`, `icon_play.rs`)
- **Physical window butler (hand-crafted tiling)**: on voice or text request (for example "put these two side by side" or "tidy up"), walk to the target windows and physically push, pull, and resize them into a split-screen layout or neat stack via `ActionRunner` (`Push`, `Pull`, `Grow`, `Shrink`), respecting monitor bounds and refusing maximized/elevated windows.
- **Focus / Pomodoro bouncer** (opt-in, off by default): during a Pomodoro work phase, when a distracting window (matched purely locally via `senses.rs` title heuristics) comes to the front, brace against it to nudge it aside, playfully narrow it (`Squeeze`, with the usual crash-safe restore note in `narrowed.json`), or stand in front of it with crossed arms until the user dismisses it.
- **Window-pinned sticky notes**: attach a small virtual note (Pomodoro goal, project task, or a "continue here" marker) to a specific window's corner so it tracks the window position live and hides when the window is minimized, closed, or covered. Stored locally like tasks/notepad sheets, with no window content read.
- **Progress bar cheering**: when `watch_window` tracks a progress bar via `controls`, walk beside the actual control rect, cheer or mime pushing the bar forward, and celebrate when it reaches 100 %. Still only reports progress state, never field text.
- **Pointer tug-of-war and recycle bin gags**: extend `shove.rs` and `mischief.rs` (opt-in, Windows-only) so the figure can briefly tug the mouse pointer aside and immediately let go on resistance, movement, or button press; extend `icon_play.rs` with harmless recycle bin reactions (peeking into a non-empty bin, tossing a virtual crumpled paper prop into it, or setting a small find down beside it without touching real files).

*Two-figure window interactions with visitors* (`visit.rs`, `perch.rs`, `actions.rs`)
- **Window-to-window ball catch**: when a visitor is present, the host perches on one window and the visitor on another, tossing the ball across the open desktop between them using the daemon-driven shared ball flow (`friend_ball`).
- **Co-op heavy window push**: for a very large window, host and visitor brace side by side on the same edge and push it together in sync.

## Known limits

- Holding a key to talk does not work while a program with administrator rights is in front.
- The mouth moves by the vowels in the sound. Consonants such as m and p do not close it by themselves.
- The wheel around the figure does not close by a click elsewhere on Wayland.

## Ideas, not planned

- A way to donate, once more people know Nudgeling. Nothing in the program will depend on it.
- A separate edition for adults (18+) with other reactions, only with an age check and only for figures that are clearly
  adults. This edition stays suitable for young people.
