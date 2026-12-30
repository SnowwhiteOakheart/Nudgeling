# Films

There are two ways to a film. **The studio** plays everything on a virtual screen: no second monitor, nothing on the desktop, the mouse stays
free. It makes the long film in which Snowwhite explains everything, and shorts in portrait format for TikTok, YouTube and Instagram. New films
are made this way. [The recording on a real desktop](#recording-on-a-real-desktop) is the way of the first demo video and of the older clips.

## The studio

The figures, the menu, the speech bubbles and the games are the real ones of the program, played without a window
(`daemon/crates/nudgeling-studio`). The other windows, the pointer and the background are drawn (`window.html`), so nothing private can get in.

It needs `ffmpeg` in the path, Edge, PowerShell 7, and in your own Nudgeling the speech model Qwen3-TTS and speech recognition. Nudgeling may
go on running: the studio starts its own voices on other ports.

```powershell
.\film\studio.ps1 film                      # all films of the story
.\film\studio.ps1 film tour                 # only the long one
.\film\studio.ps1 film short-friend         # only this short
.\film\studio.ps1 look sit 2.5              # one picture: part "sit", second 2.5
.\film\studio.ps1 look sit 2.5 -Shape tall  # the same in portrait format
.\film\studio.ps1 speak                     # only the voices
```

Only what changed is spoken and filmed again, so after a small correction a film is ready soon. Everything lands in `dist/film/<story>`:

| Folder | Holds |
| --- | --- |
| `film` | per film: `.mp4`, subtitles `.en.vtt` and `.de.vtt`, `.chapters.txt` for the description on YouTube |
| `voice` | every spoken line. The recognition listens to each; of up to four takes the best one stays |
| `wide`, `tall` | the filmed parts |
| `music` | put `wide.wav`, `tall.wav` or `<film>.wav` here, and it plays quietly under the voices. Without it the own music box plays (`-Music none`: nothing) |

`music.py` makes both pieces with MiniMax-Music3, if you have it; how it is called is written at its top. That takes about ten minutes a piece.
A piece shorter than the film is repeated.

Films in portrait format have large subtitles in the picture; the long one only has titles, and its subtitles are the two `.vtt` files.

### Writing a story

A story is one file, `film/stories/<name>.toml`; another one than `tour` is chosen with `-Story <name>`. Copy a part that is like yours:

```toml
[film.short-hello]                       # a film: its format and its parts. Without `parts`: all that are not `extra`
shape = "tall"                           # "wide" is 1920x1080, "tall" is 1080x1920
parts = ["hello", "cta"]

[[part]]
name = "hello"
title = "Says hello"                     # the line at the top
windows = [["notes", 660, 640, 640, 300]]  # what, x, y, width, height; numbered from 1, the last one is in front
stand = 960                              # where the figure stands
camera = [960, 740, 1.5]                 # middle of the picture and zoom
tall = [960, 740, 1.2]                   # the same in portrait format; without it the camera goes along with the figure
do = [[0.5, "gesture", "wave"]]          # second, action, and what it needs
[[part.line]]
how = "cheerful"                         # how the voice sounds
en = ["Hi there!", "Nice to see you."]   # spoken, and shown piece by piece
de = ["Hallo!", "Schön, dich zu sehen."]
do = [[0.2, "face", "happy"]]            # counted from the first word of this line
```

Every place is on a screen of 1920x1080; the floor is at 1040. A film in portrait format shows at most 940 of the 1920 across (zoom 1.15). More fields: `guest = true` (the visitor plays too), `mouse` (the pointer is seen),
`before` and `settle` (what happens before the picture begins, and how long that takes), `after` (seconds after the last word), `settings`,
`wings`, `chapter`, `extra`; in a line `who` (another one of the cast) and `wait`. They are described in `story.rs`.

| Actions | For |
| --- | --- |
| `gesture`, `face`, `posture`, `look`, `attention`, `bubble`, `start`, `stop`, `handstand` | what the figure does |
| `walk`, `place`, `sit`, `lie`, `lean`, `down`, `peek`, `push`, `behind`, `front`, `gone` | where it is, also on and behind windows |
| `move`, `drag`, `open`, `close`, `follow`, `between`, `shoved`, `free` | windows, and the figure with them |
| `mouse`, `hide_mouse`, `click`, `right_click`, `middle_click`, `press`, `release`, `type`, `letter`, `key` | the user; a place is `x, y`, `"head"` or a word in the menu |
| `wheel`, `page`, `food`, `settings`, `tell` | menu, settings, and any message of the protocol |
| `camera`, `tall`, `sound` | the picture (each only in its format) and a noise |

With `guest.` before it, an action is for the visitor. A mistake in the story is named with its part. New kinds of windows go into `window.html`.

### What we learned here

* Look at a part as pictures (`look`) before it is filmed; that takes seconds.
* The voice puts sighs into words like "phew" and into feelings like "relieved". Change the text rather than try again.
* What is said has to match what is drawn: who has the crosses, which way somebody goes.
* What looks best comes first: moving windows, dancing, coming close. Settings and explanations come at the end.
* Look at the legs, too, wherever the figure changes its place: a few pictures in a row show whether it walks or slides.
* Handstand and cartwheel are shown by a figure in trousers. So are hops: a skirt flies up. A window that gets pushed stands low, or the
  figure floats up to it and drops down afterwards.
* Cards: `start` without a place if it plays alone with the user, with the middle of the sofa if a visitor sits there too. The table and
  every move come as `tell` with `card_table`; `step` has to grow.
* `hands_on_hips` begins with a look down at the hand. Where the face counts, leave it out.
* The voices and, if a model made it, the music are made by machines. Say so where you publish the film. Before using a music model, read in its
  licence whether that is allowed for advertising.
* A film shows the program as it is in the repository. Publish it together with a release that can do all of it.

## Recording on a real desktop

The first demo video: Nudgeling is recorded on a real desktop, and Snowwhite explains it in the lower left corner, with the voice of
the local speech model. The subtitles (German and English), the clips and the stills come out of the same recording.

### What you need

* A second monitor with 1920x1080. The film happens only there. The figure is told to stay on it.
* On that monitor: Chrome with the [website](https://snowwhiteoakheart.github.io/Nudgeling/), and the Snipping Tool with
  `docs/images/Nudgeling-Social-Preview.png`. The scripts move both windows, scroll the page and click into it. No other window should lie there.
  The website is in English.
* `ffmpeg` in the path, the program in `dist/Nudgeling` (`package.ps1`), and in your own Nudgeling a language model and the speech model Qwen3-TTS.
* Your own Nudgeling must not run. The film uses its own data in `dist/film/data` and never touches yours.
* The wallpaper does not matter: `backdrop.ps1` puts `background.jpg` behind the windows for as long as it takes.

### The steps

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

### Clips without a recording

`film\clips.ps1` makes the clips of single functions without a second monitor and without a hand on the mouse. The figure is the real stage, played
without a window. The windows, the pointer and the background are drawn (`window.html`), so nothing private can get in and nothing appears on
the screen. It needs `ffmpeg`, Edge and PowerShell 7.

```powershell
.\film\clips.ps1                # all of them
.\film\clips.ps1 land,door      # some
```

Each clip becomes `docs/videos/<name>.mp4` for the website, `docs/videos/<name>.gif` for Markdown, and a still. For a new one, add a function to
`daemon/crates/nudgeling-stage/examples/clips.rs`, and its title, still and part of the picture to `clips.ps1`. Show jumps and falls with a figure in trousers.

### Clips out of the long film

`film\film-clips.ps1` cuts `feed`, `fish` and `cards` out of the parts of the long film (`studio.ps1 film tour` first), as `docs/videos/<name>.webp`
and a still. The old scenes `feed` and `fish` of the recording would overwrite them. For another clip, add its parts and seconds at the top of the script.

### Where to change what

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

### What we learned

* Look at every scene before cutting. The figure has a will of its own and sometimes declines; then record that scene again.
* Clicks on the figure hit only when its window is under the pointer. Otherwise they would land in the browser, so the scripts check first.
* The voice stumbles over some words. Listen to every part, and rather change the text than try again.
* `scenes.ps1` still clicks where the menu was up to 0.8.0. Since then a right click opens the wheel, so every `Open-Menu` and
  `Pick` (and `wheel`) has to be measured again before the next recording.
* Handstand and cartwheel are shown by a figure in trousers.
* Nothing private may be visible: no bookmarks, no other tabs, no notifications. The taskbar is blurred.

### Afterwards

Copy the film as `nudgeling-demo.mp4` and the subtitles as `demo.de.vtt` and `demo.en.vtt` to `docs/videos/`. The studio's film is large, so make it
smaller first (`-c:v libx264 -preset slower -crf 26 -c:a aac -b:a 128k -movflags +faststart`). The poster is `docs/site/demo-poster.webp`. Check the length named in `README.md`, `docs/FEATURES.md` and both `index.html`.
On YouTube the subtitles are added under Subtitles → Upload file → With timing. The chapters are the start times of the parts.
