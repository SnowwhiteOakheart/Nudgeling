# Roadmap

Only what is still open. What is done stands in [CHANGELOG.md](CHANGELOG.md), how it works in
[ARCHITECTURE.md](ARCHITECTURE.md). As of 26 December 2026.

## Built, but not tried for real yet

All of this passes its tests, but only with played parts, made-up files or pictures. Somebody has to try it.

**The figure on the real desktop**
- the character: whether its growth over weeks feels right
- goals over days, late nights, long absences and the wish for a rematch in everyday use
- belly-lying elbows on the edge and firefly held too high (both reworked on 26 December 2026, to be looked at again)

**Music, weather and games**
- telling songs from videos with many real titles

**Sound, voice and camera**
- sound after the headset or microphone changes
- echo with laptop speakers
- being called by names in Chinese, Japanese and Korean speech
- the voices and the translated lines of the ten languages, judged by people who speak them

**Models and downloads**
- remote models with a real key (OpenAI-compatible, Gemini, Anthropic)
- a real embedding model for recall by meaning (hit rate, 250 ms limit, `min_similarity`)
- a real update of llama.cpp or CrispASR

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
