# Roadmap

Only what is still open. What is done stands in [CHANGELOG.md](CHANGELOG.md), how it works in
[ARCHITECTURE.md](ARCHITECTURE.md). As of 26 December 2026.

## Built, but not tried for real yet

All of this passes its tests, but only with played parts, made-up files or pictures. Somebody has to try it.

**The figure on the real desktop**
- playing with desktop icons, peeking over a window, looking in from a corner, the hand as mouse pointer
- private places, rock-paper-scissors with the figure, coin and dice
- the livelier idle life, what it notices of the user's work, its reactions to the weather
- the wings, the acrobatics (somersaults, handstands that last or fail, cartwheel, pirouette) and the moves of head, hips and shoulders
- touching nose, ears and so on; taking off the shoes and fetching them; being out of breath; eyes that follow the hand; loose sleeves; starting every game by voice, with and without a language model
- the greeting at the start with real weather and real memories, aloud and in the quiet hours
- the icon beside the clock with its shortcut
- the list of figures to download, clicked through in the menu
- the character: whether its growth over weeks feels right, its postures and the play of its face while it talks
- the remaining sounds without words (after removing `Noise::Hum`) and the other quiet foley sounds besides reading, judged by ear
- knocking (now on Windows too), waving the pointer in front of the face, side-poke reactions, and pointer/front-of-window pranks (desktop icon swapping worked)
- lying on real windows and on the taskbar (new pose, phrases and place; leaning and falling over worked)
- the firefly led by the pointer, and clicking to the beat of real music while it already dances
- walking to another monitor on request, staying on one for the session, and flying where no way leads on foot
- switching figures with a life of its own for each
- climbing down from a window and then doing what was asked
- goals over days, late nights, long absences and the wish for a rematch in everyday use
- the ring on the middle mouse button: the new wheel, keyboard focus after the click, clicks beside it, the middle button also as a shortcut
- charades: buttons in the menu's language with an English-speaking figure, and guessing by voice
- paper planes and little signs, timers in seconds, and the props for the weather

**Music, weather and games**
- telling songs from videos with many real titles (dancing to real music worked)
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
- Turning a text or picture dropped onto the figure into a note or a task; so far it only talks about it
- Using a dropped content folder without a restart

## Known limits

- Holding a key to talk does not work while a program with administrator rights is in front.
- The mouth moves by vowels guessed from the sound, not by phonemes.
- The ring on the middle mouse button does not close by a click elsewhere on Wayland.

## Ideas, not planned

- A separate edition for adults (18+) with other reactions, only with an age check and only for figures that are clearly
  adults. This edition stays suitable for young people.
