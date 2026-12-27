# The demo video

This folder makes the demo video: Nudgeling is recorded on a real desktop, and Snowwhite explains it in the lower left corner, with the voice of
the local speech model. The subtitles (German and English), the clips and the stills come out of the same recording.

## What you need

* A second monitor with 1920x1080. The film happens only there. The figure is told to stay on it.
* On that monitor: Chrome with the [website](https://snowwhiteoakheart.github.io/Nudgeling/), and the Snipping Tool with
  `docs/images/Nudgeling-Social-Preview.png`. The scripts move both windows, scroll the page and click into it. No other window should lie there.
  The website is in English.
* `ffmpeg` in the path, the program in `dist/Nudgeling` (`package.ps1`), and in your own Nudgeling a language model and the speech model Qwen3-TTS.
* Your own Nudgeling must not run. The film uses its own data in `dist/film/data` and never touches yours.
* The wallpaper does not matter: `backdrop.ps1` puts `background.jpg` behind the windows for as long as it takes.

## The steps

```powershell
.\film\film.ps1 start            # the figure and the background
.\film\film.ps1 record           # all scenes, or some: record push,title
.\film\film.ps1 stop
.\film\film.ps1 cut              # the picture of every part
.\film\film.ps1 speak            # the voice of every part
.\film\film.ps1 narrate          # the figure that explains
.\film\film.ps1 mix              # the film and both subtitles
.\film\film.ps1 clips            # clips, stills and pictures under docs/
```

Everything lands in `dist/film`: `raw` (recordings), `cut`, `voice`, `nudgeling-demo.mp4`, `demo.de.vtt`, `demo.en.vtt`.
**Hands off the mouse while it records.** If you move it, the scene starts again. After `cut`, `speak` or a changed text,
run `narrate` and `mix` again, because the times shift. `narrate.rgba` takes about 8 GB and can go afterwards.

## Clips without a recording

`film\clips.ps1` makes the clips of single functions without a second monitor and without a hand on the mouse. The figure is the real stage, played
without a window. The windows, the pointer and the background are drawn (`window.html`), so nothing private can get in and nothing appears on
the screen. It needs `ffmpeg`, Edge and PowerShell 7.

```powershell
.\film\clips.ps1                # all of them
.\film\clips.ps1 land,door      # some
```

Each clip becomes `docs/videos/<name>.mp4` for the website, `docs/videos/<name>.gif` for Markdown, and a still. For a new one, add a function to
`daemon/crates/nudgeling-stage/examples/clips.rs`, and its title, still and part of the picture to `clips.ps1`. Show jumps and falls with a figure in trousers.

## Where to change what

| File | Holds |
| --- | --- |
| `scenes.ps1` | what happens in each scene: before the recording, and during it |
| `story.ps1` | the film in order: which seconds of which scene, the crop, the title, the spoken text, the German subtitle, what the narrator does |
| `edit.ps1` | cutting, speaking, mixing, subtitles, and which clips and stills are made |
| `stage.ps1` | mouse, windows and recording |
| `daemon/crates/nudgeling-stage/examples/narrate.rs` | draws the narrator, without a window |
| `daemon/crates/nudgeling-daemon/examples/film_data.rs` | the data of the figure in the film |

For a new function: add a scene, `record` it, add a part to the story, then run the steps from `cut` on for the new names
(`cut new`, `speak new`, `narrate`, `mix`).

## What we learned

* Look at every scene before cutting. The figure has a will of its own and sometimes declines; then record that scene again.
* Clicks on the figure hit only when its window is under the pointer. Otherwise they would land in the browser, so the scripts check first.
* The voice stumbles over some words. Listen to every part, and rather change the text than try again.
* `scenes.ps1` still clicks where the menu was up to 0.8.0. Since then a right click opens the wheel, so every `Open-Menu` and
  `Pick` (and `wheel`) has to be measured again before the next recording.
* Handstand and cartwheel are shown by a figure in trousers.
* Nothing private may be visible: no bookmarks, no other tabs, no notifications. The taskbar is blurred.

## Afterwards

Copy the film and the subtitles to `docs/videos/`, and check the length named in `README.md`, `docs/FEATURES.md` and both `index.html`.
On YouTube the subtitles are added under Subtitles → Upload file → With timing. The chapters are the start times of the parts.
