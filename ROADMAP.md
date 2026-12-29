# Roadmap

Only what is still open. What is done stands in [CHANGELOG.md](CHANGELOG.md), how it works in
[ARCHITECTURE.md](ARCHITECTURE.md). As of 29 December 2026.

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
- goals over days, late nights, long absences and the wish for a rematch in everyday use

**Full access and files**
- the remarks about what you are doing: whether they come at good moments and are worth hearing
- finding and reading real files, above all PDF

**Sound, voice and camera**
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
- an update of Nudgeling itself from a real release on GitHub; it needs one that is newer than the installed version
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
- Using a dropped content folder without a restart

## Known limits

- Holding a key to talk does not work while a program with administrator rights is in front.
- The mouth moves by vowels guessed from the sound, not by phonemes.
- The wheel around the figure does not close by a click elsewhere on Wayland.

## Ideas, not planned

- A separate edition for adults (18+) with other reactions, only with an age check and only for figures that are clearly
  adults. This edition stays suitable for young people.
