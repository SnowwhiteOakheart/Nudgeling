# Roadmap

Only what is still open. What is done stands in [CHANGELOG.md](CHANGELOG.md), how it works in
[ARCHITECTURE.md](ARCHITECTURE.md). As of 31 December 2026.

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
- making faces, also those as in an anime: whether they come at the right moments and not too often, and how the sounds that go with them come out in each voice
- the diary as a book: leafing with a real mouse, and whether what it says about the pages is nice or too much
- the question of the day, anniversaries and the look back at a month in everyday use
- its own place: whether pieces come at a good pace, and whether they are in the way on a full desktop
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
  warn. Nudgeling stays free and open source and gets no certificate of its own. Tried on 30 December 2026 with a copy of 0.12.0,
  registered for one user: figure and daemon start, connect, end from the menu and write nothing into the program folder.
  Not tried: the visible window, microphone, webcam, local models and the setup assistant inside such a package. Still to do:
  - data: a new folder in `%LOCALAPPDATA%` lands inside the package and would go with it when it is removed; memories need a place that stays
  - starting with Windows as a `StartupTask` instead of the entry in the registry
  - no search for new versions of Nudgeling in this edition, the Store updates it
  - whether the Store accepts that the setup loads llama.cpp and CrispASR (policies 10.2.2 to 10.2.4)
  - a way to report bad answers of the AI and a note about live AI (11.16), and a privacy policy on a page of its own (10.5.1)
  - a script that builds the package, with the identity from Partner Center
- An AppImage or Flatpak for Linux; so far there is an archive
- macOS: the adapter (CoreGraphics, Accessibility) is an empty stub; needs a Mac

**The figure on the phone**
- The figure on Android and iOS. To begin with the daemon goes on running on the computer, and only the client with the figure runs
  on the phone. The details are still open.

**Reasons to come back every day**

Drafts, in this order. None of them punishes staying away: no lost streaks, no guilty conscience, nothing to buy.
- Stories with visitors that go on from one visit to the next
- A gallery of content folders in the menu

**Desktop and physical life**
- Using a dropped content folder without a restart

## Known limits

- Holding a key to talk does not work while a program with administrator rights is in front.
- The mouth moves by the vowels in the sound. Consonants such as m and p do not close it by themselves.
- The wheel around the figure does not close by a click elsewhere on Wayland.

## Ideas, not planned

- A way to donate, once more people know Nudgeling. Nothing in the program will depend on it.
- A separate edition for adults (18+) with other reactions, only with an age check and only for figures that are clearly
  adults. This edition stays suitable for young people.
