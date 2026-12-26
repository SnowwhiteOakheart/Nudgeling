# Roadmap

Only what is still open. What is done stands in [CHANGELOG.md](CHANGELOG.md), how it works in
[ARCHITECTURE.md](ARCHITECTURE.md). As of 26 December 2026.

## Built, but not tried for real yet

All of this passes its tests, but only with played parts, made-up files or pictures. Somebody has to try it.

**The figure on the real desktop**
- playing with desktop icons, peeking over a window, looking in from a corner, the hand as mouse pointer
- visitors, private places, rock-paper-scissors with the figure, coin and dice
- the livelier idle life, what it notices of the user's work, its reactions to the weather
- the wings, the acrobatics (somersaults, handstands that last or fail, cartwheel, pirouette) and the moves of head, hips and shoulders
- touching nose, ears and so on; taking off the shoes and fetching them; being out of breath; eyes that follow the hand; loose sleeves; starting every game by voice, with and without a language model
- the greeting at the start with real weather and real memories, aloud and in the quiet hours
- the icon beside the clock with its shortcut
- the list of figures to download, clicked through in the menu

**Music, weather and games**
- dancing to the beat of real music; telling songs from videos with many real titles
- the location service of Windows for the weather
- the gamepad and the comments beside a real game
- making room on the graphics card beside a real game; starting on the monitor without one

**Sound, voice and camera**
- sound after the headset or microphone changes, and after choosing another device in the menu while it speaks
- a live microphone with the Silero detector; echo with laptop speakers
- being called by a name the user gave, and by names in Chinese, Japanese and Korean speech
- the voices of the ten languages, judged by people who speak them
- a real webcam: `cargo test -p nudgeling-desktop real_camera -- --ignored` takes one picture

**Models and downloads**
- remote models with a real key (OpenAI-compatible, Gemini, Anthropic)
- a real embedding model for recall by meaning (hit rate, 250 ms limit, `min_similarity`)
- the download of the optional dances, and a real update of llama.cpp or CrispASR

**Graphics cards and systems**
- AMD and Intel graphics cards (Vulkan); so far only NVIDIA
- Linux on a real computer: X11 and Wayland windows, Hyprland, Plasma with the KWin script

**Figures**
- faces with ARKit's shapes, and figures without VRM data
- figures with several outfits, changing colors, moving textures or texture changes from VRM 0.x

## Next: more life in a visit

Collected so that it is built in one go and tried once. Today a visit is three pairs of fixed lines out of six, a dance and a wave
(`visit.rs`), so it repeats itself quickly.

**Wanted**
- Dancing together: when music plays, one asks the other to dance, and both dance to the same beat
- Real talk: the visitor asks how the day was; the figure tells by itself what it did lately (from its diary and what it did that day)
- Games between the two: guess the number, rock-paper-scissors, with a winner who is happy and a loser who sulks a little

**More ideas**
- Many more pairs of lines, chosen by hour, weather and season, and none that was said on the last visits
- With a language model the two make up a short talk of their own; without one the fixed lines stay
- The visitor remembers: "Last time you lost at rock-paper-scissors", and friends grow closer with every visit
- Every figure visits in its own way: one is shy, one brags, one always wants to dance
- The user can join in: answer the visitor, judge a dance, or play against both
- Doing things together: tea for two, fishing side by side, playing ball with each other, a contest in handstands
- The visitor brings a small present, and gets one on the next visit
- Looking around: the figure shows the visitor its favorite spot, and they sit on a window together
- A proper goodbye that mentions what they did, and a page in the diary about it
- The visitor knocks first, and the user says yes or "not today"
- The two whisper and giggle when the pointer comes near
- Little pranks: the visitor hides, and the figure looks for it
- Visits on occasions, such as the user's birthday or New Year's Eve, with a party hat
- Once the visitor is gone, the figure talks about it later or misses it

Private stays private: the visitor never tells what the user talked about, and quiet hours and fullscreen apps still end a visit.

## Not built yet

**Platforms and packaging**
- Webcam on Linux, and looking at windows on Wayland (xdg-desktop-portal, `ashpd`)
- An overlay layer for Wayland (`wlr-layer-shell`); needs a wlroots or Plasma session
- A signed installer, against the warning of Windows
- Packages for Linux (AppImage, Flatpak)
- macOS: the adapter (CoreGraphics, Accessibility) is an empty stub; needs a Mac

**Desktop and physical life**
- Photo album: save offscreen snapshots of firsts (first handstand, first catch, first visit, first dance) alongside the text entries in the album
- Weather and season props: a small umbrella in the rain, a hand fan in the heat, a scarf or breath puffs in frost
- Keepsakes at the favourite spot: optional small items from fishing, visitor gifts and milestones (reading cushion, plant, cup)
- Window-to-window movement: jump or swing directly between nearby title bars instead of climbing down first
- Drag and drop onto the figure: drop `.vrm`/`.glb` files or content packs to load and try them directly (works without a language model), or drop images and text to comment on them or turn them into a note or task (with vision/LLM)
- Paper planes and little signs for reminders, alarms or thoughts instead of only speech bubbles
- Stay on the current monitor on command: tell her to remain on the screen she is on so she stops switching to other monitors
- 90° turns on command (left or right), in addition to the existing 180° and 360° turns

**Atmosphere, sound and expression**
- Subtle optional foley sounds (with their own volume): footsteps, hammering the abseil hook, turning pages, fishing splash, mini-laptop typing, teacup clink
- Small comic and emote effects above the head: sweat drops during handstands or pushing, music notes while dancing, hearts when petted, a question mark while thinking, steam when sulking
- Procedural blushing in the shader (or head-anchored marks) so all models can blush without a dedicated blendshape
- Phoneme-timed lip-sync instead of the vowel heuristic, plus a per-figure saved voice and speaking pace

**Daily life and focus**
- Recurring reminders and simple habits (e.g. every weekday, every two hours), with the figure modelling drink or stretch breaks
- Pomodoro focus rituals: set a goal at the start, a gentle check-in during the break, and celebrate checking off tasks
- Appointments and meetings in her own database: tell her when you have an appointment or meeting (with day and time) so she saves it, reminds you beforehand, and during a meeting stays silent, moves behind windows, and does not switch monitors
- Morning and evening rituals: an optional morning summary (weather, open tasks, follow-up to yesterday) and a short evening chat that feeds into the diary entry

**Games and personality**
- Charades / pantomime: the figure acts out gestures or activities for the user to guess (works without a language model)
- Rhythm mini-game built on the existing beat detection
- Laser pointer / firefly chase: the figure chases or pounces at a spot of light on the cursor
- Figure-specific and evolving preferences, plus a smooth hand-off when switching figures (the current one waves, the next one walks in)
- Friendships between figures: they remember who gets along and occasionally mention each other

**Comfort, streaming and polish**
- Quick radial menu (e.g. middle-click or hold) for common actions without opening the full menu
- Stream / presentation mode (e.g. from the tray) that suppresses private memories and window-title remarks and optionally pins a spot on screen
- In-menu figure and content-pack inspector showing detected garments, wings, expressions and missing bones (reusing the `inspect` logic)
- Resolve current limits: make `Ctrl+Alt+N` configurable, recover voice output if no audio device was present at startup, restore narrowed windows after a crash, and check free VRAM before starting models

## Known limits

- Ctrl+Alt+N cannot be changed, only switched off.
- Holding a key to talk does not work while a program with administrator rights is in front.
- Without any sound output at the start there is no voice until the next start.
- If the daemon crashes while a window is narrowed for the figure, the window stays narrow.
- Blushing: none of the 98 test models has a shape for it.

## Ideas, not planned

- A separate edition for adults (18+) with other reactions, only with an age check and only for figures that are clearly
  adults. This edition stays suitable for young people.
