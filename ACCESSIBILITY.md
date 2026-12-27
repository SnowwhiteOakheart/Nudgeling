# Accessibility Statement

## Commitment

Nudgeling aims to be calm, welcoming, and usable for people with diverse needs,
interaction preferences, and sensory sensitivities. We welcome feedback on
barriers you encounter and treat accessibility reports as real bugs.

## Supported Environments

- **Windows 10 and Windows 11:** primary supported platform.
- **Linux (X11 and Wayland):** experimental support with limited testing.
- **macOS:** placeholder only (not yet functional).

## Current Accessibility and Comfort Features

- **Flexible interaction modes:** Nudgeling works completely without a
  microphone or a language model. You can interact by typing, by speaking
  (speech-to-text and text-to-speech), or with the mouse and keyboard.
- **Voice and audio controls:** volume, playback device, recording device,
  voice choice (with the large voice pack), and speaking pace can be adjusted
  in **Settings → Voice and sound**. Optional sound effects are **off by default**. You
  can mute audio from the tray icon menu at any time.
- **Keyboard shortcuts and navigation:**
  - On Windows, global shortcuts let you hide/show the companion (`Ctrl+Alt+N`
    by default), move it behind your windows (`Ctrl+Alt+U` by default), or hold
    a custom push-to-talk key. Shortcuts can be rebound in **Settings**.
  - The wheel around the figure (right-click or middle-click, with the chat field directly below it) can be operated with the keyboard:
    `Arrow` keys or `Tab` to select, `Enter` or number keys to activate, and
    `Escape` to go back.
  - Chat input sends with `Enter` and inserts a newline with `Shift+Enter`.
- **Sensory and distraction controls:**
  - Window nudging and pranks are **off by default**.
  - Quiet hours, fullscreen-app pausing, a mute toggle, and a quick hide toggle
    help reduce interruptions.
  - Companion liveliness and size can be adjusted in **Settings**.
- **Assistive technology support:** `accesskit` is enabled in the Windows setup
  assistant (`eframe`/`egui`), and speech bubble text exposes AccessKit labels.
- **Languages:** menus and prompts are available in English and German. The
  companion understands everyday requests in ten languages (English, German,
  French, Spanish, Italian, Portuguese, Russian, Chinese, Japanese, and Korean).

## Known Limitations

We want to be honest about areas that still need work:

- The transparent 3D overlay (`nudgeling-stage`, rendered with `wgpu` and
  `egui`) has **not yet** undergone a full screen-reader audit (NVDA, JAWS,
  Windows Narrator) or formal WCAG compliance audit.
- Some interactions on the figure itself — dragging, carrying, petting, and
  dropping files onto it — currently require a pointing device.
- Several mini-games (firefly chase, beat clicking, and clicking rock-paper-scissors
  hands) rely on mouse timing or visual cues.
- There is currently no dedicated high-contrast theme or automatic OS
  reduced-motion detection, although motion, liveliness, nudging, and sounds
  can be toned down or switched off manually in **Settings**.
- On Windows, push-to-talk does not trigger while a window running with
  administrator rights has focus. The shortcuts to hide Nudgeling
  (**Ctrl+Alt+N**) or put it behind your windows (**Ctrl+Alt+U**) work there too.

## Reporting Accessibility Barriers

If something in Nudgeling, its setup assistant, or its documentation is hard or
impossible to use, please let us know using our
**[Accessibility barrier issue form](https://github.com/SnowwhiteOakheart/Nudgeling/issues/new?template=accessibility.yml)**
(labeled `accessibility`).

Helpful details include:

- Your operating system and version
- Any assistive technology or OS accessibility settings you use (screen reader,
  magnifier, high contrast, reduced motion, etc.)
- What blocked or hindered you
- What change would make the experience better

We review accessibility reports openly and aim to respond as soon as possible.
