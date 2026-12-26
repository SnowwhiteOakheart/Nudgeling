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

- the character: whether its growth over weeks feels right, its postures and the play of its face while it talks
- its sounds without words and the quiet sounds of what it does, judged by ear
- shaking a window it sits on, knocking, waving the pointer, telling touches apart, and pranks with real desktop icons (they snap to a grid)
- leaning on real windows, lying on them and falling over when they go away; shadows and evening light on real desktops
- goals over days, late nights, long absences and the wish for a rematch in everyday use
- the ring on the middle mouse button: keyboard focus after the click, clicks beside it, the middle button also as a shortcut
- charades: whether its acts can be guessed, and guessing by voice
- visits: distances and overlap of the two, their pace, knocking, the switch to the front when they meet, and sitting side by side
- paper planes and little signs, the props for the weather, the keepsakes, and whether taking a photo makes it stutter

**Music, weather and games**
- dancing to the beat of real music; telling songs from videos with many real titles
- the location service of Windows for the weather
- the gamepad and the comments beside a real game
- making room on the graphics card beside a real game; starting on the monitor without one

**Sound, voice and camera**
- sound after the headset or microphone changes, and after choosing another device in the menu while it speaks
- a live microphone with the Silero detector; echo with laptop speakers
- being called by a name the user gave, and by names in Chinese, Japanese and Korean speech
- the voices and the translated lines of the ten languages, judged by people who speak them
- a real webcam: `cargo test -p nudgeling-desktop real_camera -- --ignored` takes one picture

**Models and downloads**
- remote models with a real key (OpenAI-compatible, Gemini, Anthropic)
- a real embedding model for recall by meaning (hit rate, 250 ms limit, `min_similarity`)
- the download of the optional dances, and a real update of llama.cpp or CrispASR

**Graphics cards and systems**
- AMD and Intel graphics cards (Vulkan); so far only NVIDIA
- Linux on a real computer: X11 and Wayland windows, Hyprland, Plasma with the KWin script
- Linux: the webcam, the picture of the screen through the portal, and the packed archive
- a real crash while a window is narrowed, and a graphics card without room for the models

**Figures**
- faces with ARKit's shapes, and figures without VRM data
- figures with several outfits, changing colors, moving textures or texture changes from VRM 0.x

## Not built yet

**Platforms and packaging**
- An overlay layer for Wayland (`wlr-layer-shell`); needs a wlroots or Plasma session
- A signed installer, against the warning of Windows
- An AppImage or Flatpak for Linux; so far there is an archive
- macOS: the adapter (CoreGraphics, Accessibility) is an empty stub; needs a Mac

**Desktop and physical life**
- Window-to-window movement: jump or swing directly between nearby title bars instead of climbing down first
- Drag and drop onto the figure: drop `.vrm`/`.glb` files or content packs to load and try them directly (works without a language model), or drop images and text to comment on them or turn them into a note or task (with vision/LLM)

**Games and personality**
- Rhythm mini-game built on the existing beat detection
- Laser pointer / firefly chase: the figure chases or pounces at a spot of light on the cursor (it already chases the waved pointer)
- Smooth hand-off when switching figures (the current one waves, the next one walks in)

## Known limits

- Holding a key to talk does not work while a program with administrator rights is in front.
- The mouth moves by vowels guessed from the sound, not by phonemes.
- The ring on the middle mouse button does not close by a click elsewhere on Wayland.

## Ideas, not planned

- A separate edition for adults (18+) with other reactions, only with an age check and only for figures that are clearly
  adults. This edition stays suitable for young people.
