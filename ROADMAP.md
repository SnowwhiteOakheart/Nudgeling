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

## Next: living personality, expression and desktop presence

Highest priority for making the companion feel alive rather than looping scripted animations. Detailed German review notes and checklists live locally in `Brainstorming.md` (gitignored, not in the repository).

**Design rules (apply to everything in this section)**
- **Works without an LLM first; fully exposed to the LLM:** Every behaviour, trait evolution, sustained posture, vocalisation, playful prank, pose, and long-term thread must run autonomously without a language model. Whenever an LLM is active, pass the figure's current character traits, mood posture, active projects/habits, and recent reactions into its context, and expose all expressive and playful actions (postures, facial nuances, vocalisations, safe desktop pranks) as capabilities the LLM can intentionally trigger.
- **As few limits as possible, as many as necessary:** Playful desktop mischief is controlled by its own on/off switch in the menu, must remain harmless and reversible, and must never be destructive (the figure may launch apps when asked, but must never close apps or delete files).
- **Respectful by default:** Quiet hours, fullscreen apps, active meetings, and public/stream mode still suppress disruptive mischief and audible vocalisations.

**1. Organic character development (with real edges)**
- Every bundled figure starts with its own distinct baseline character traits (and custom VRM/GLB figures get a sensible baseline) and evolves individually based on how the user actually treats and interacts with that figure over time (e.g., cheeky/quick-witted, cocky/overconfident, proud, moody/snippy/stubborn, affectionate/clingy, shy/timid, plus evolving likes, dislikes, and habits).
- Figures are explicitly allowed to show real edges — briefly sulky, snippy, stubborn, cocky, or proud — rather than always being obedient and smiling.
- Menu shows a rough, human-readable overview of the figure's current traits (plain words, no manual sliders or direct editing — "no cheating"); the only user action is resetting a figure back to its original baseline traits.
- Visiting figures bring their own individually developed character traits into visits, creating genuine chemistry or friction between host and guest.

**2. Sustained expression, mood postures and fluid faces**
- Replace the "play gesture → snap back to neutral idle" pattern with sustained mood- and trait-coloured base postures (e.g., slightly turned shoulders, crossed arms, and side-glances while sulky/snippy; hands on hips and bouncy stride when overconfident; softer, calmer posture when affectionate or sleepy).
- Continuous, fluid facial transitions (including mid-sentence shifts while speaking rather than one static face per line: raised eyebrow in doubt, side-eye, slight smirk, narrowed eyes).
- Friction/pushback reactions shaped by mood and traits (e.g., when sulky, petting once makes the figure turn its head away stubbornly; only a second gentle attempt or a favourite snack makes it soften with a grin).
- All postures, facial nuances, and reactions are directly triggerable by the LLM as well as autonomous logic.

**3. Non-verbal voice reactions (vocalisations)**
- Short, spontaneous non-verbal vocalisations matched to the figure's voice and current mood/traits, independent of full TTS sentences: e.g., an annoyed "Hmpf!", a quiet giggle during a prank or while hiding, a startled "Whoa!" / "Hey!" when jostled or dropped, a yawn, an effortful sigh, a contented hum when petted.
- Tied to postures, tumbles, pranks, window shocks, and touches; obeys mute, quiet hours, meetings, public mode, and its own volume control; works without an LLM and can also be triggered by the LLM.

**4. Menu-free interaction and playful desktop mischief**
- *Direct mouse and window language (no menu needed):*
  - Shaking a window while the figure sits on it: clings to the title bar with a startled reaction, balances with waving arms, or treats it like a rollercoaster depending on traits and intensity; shaking too hard knocks it off, followed by a trait-dependent reaction (indignant scolding vs. flustered).
  - Beckoning and cursor play: clicking/tapping an empty spot or window edge draws the figure over curiously; waving the cursor quickly in front of it starts a spontaneous chase/dodge game or playful swipe.
  - Differentiated touches: shoulder tap (turns around quizzically), side poke (giggles or snaps back depending on mood/traits), slow head stroke (calms down) — each with distinct body, face, and vocal responses.
- *Playful desktop mischief (dedicated menu toggle, reversible and strictly non-destructive):*
  - Playfully nudging or pushing the mouse cursor away for a moment (e.g., shoving it off "its" window when cheeky or sulky).
  - Briefly stepping in front of the active window to get attention.
  - Harmlessly rearranging desktop icons as a prank (never deleting files or closing programs).
- *Feedback loop into character traits:* Observe the user's immediate response to a prank (scolding/pulling away vs. petting/playing along). A shy figure gets sheepish and may even put a moved icon back; a cheeky/cocky figure grins or crosses its arms defiantly — and the user's reaction gradually nudges the figure's traits.

**5. Relaxed lounging/watching poses and optical desktop presence**
- *Window-anchored lounging and watching poses:*
  - Sitting on the floor/taskbar with its back leaning against the side edge of a real window.
  - Standing casually leaned with shoulder/elbow against a window edge.
  - Lying on its stomach along a window's top bar, chin resting in its hands and feet kicking gently while watching the user work or browse.
- *Physical surprise when the window moves or closes:* If the user drags away, minimizes, or closes the window the figure is leaning against, it tips over / loses balance in surprise, scrambles back up, and reacts according to its character traits (e.g., complaining indignantly that it was leaning there vs. apologizing sheepishly for not paying attention).
- *Optical grounding and lighting:* Subtle soft contact shadows under feet, hands, or back on the floor and window edges so the figure looks physically seated in the desktop; gentle ambient light adaptation for evening/dark-mode desktops (softer/warmer illumination and a small warm reading lamp/lantern when reading in the dark).

**6. Long-term threads (ongoing life across days and weeks)**
- *Small multi-day goals and projects* matched to character traits (e.g., reading through a book over several days, practicing to hold a longer handstand, trying to catch a rare fish) with visible practice, mild frustration, and celebration when achieved.
- *Shared rhythm and reunions:* Learns rough usage patterns and notices unusual hours (e.g., late at night) or multi-day absences, reacting by trait (affectionate/worried vs. snippy/reproachful).
- *Small rivalries and persistent habits:* Remembers game losing streaks and asks for a rematch on a later day; reinforces personal likes and dislikes over time.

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
- Every figure visits with its own developed character traits (see above): one is shy, one brags, one always wants to dance, and their traits shape how the two interact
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
- Smooth hand-off when switching figures (the current one waves, the next one walks in) (figure-specific and evolving preferences are covered under "Next: living personality, expression and desktop presence" above)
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
