# Nudgeling user guide

[Back to Nudgeling](../README.md) · [Controls](#living-with-it) · [Backups](#backups) · [Voice and models](#voice-and-mind) · [Plugins](#plugins) · [All features](FEATURES.md) · [Developer commands](#developer-commands)

## Windows setup

With pictures and our advice for every page: [Setup, step by step](https://snowwhiteoakheart.github.io/Nudgeling/#setup) and [the settings](https://snowwhiteoakheart.github.io/Nudgeling/#settings).

Extract the downloaded ZIP file and run `Nudgeling-Setup.exe` to install Nudgeling for your user account. If you're building from source, follow the
[Windows build instructions](../README.md#build-on-windows) first.

The setup assistant helps you choose

* a local language model (Gemma 4 12B in two sizes or Qwen3.5 4B), a remote provider with your own key, or no model.
  It recommends a model based on the memory available on your graphics card.
* a large or small voice, or text only, and whether to enable the microphone.
* a figure, a language and what your companion can do and notice.

Before downloading anything, the assistant shows the sources, sizes and licences. It checks each download against a
fixed checksum and can resume interrupted downloads. Open "Set up Nudgeling" ("Nudgeling einrichten" on a German Windows) in the Start menu to change models
later. The assistant keeps the old `voice.toml` beside the new one.

Nudgeling itself needs nothing else. Local models and local speech need the [Microsoft Visual C++ Redistributable (x64)](https://aka.ms/vs/17/release/vc_redist.x64.exe).
If it is missing or too old, the assistant downloads it from Microsoft and installs it; Windows asks for permission once.
Version 0.6.0 did not do that yet: if `VCRUNTIME140.dll` is reported missing there, install 0.6.1 over it.

Uninstalling from Windows leaves your memories, settings and figures in place. You can choose whether to keep the models.

## Living with it

**Pet it** by wiggling the pointer over it or clicking its head. Over it the pointer is a hand. It has private places too: stroke it there and it is embarrassed,
says no and may gently push your pointer aside. Annoyed, it flings it to the edge of the screen.
A tap on the shoulder makes it turn to you, a poke in the side tickles, slow strokes over its head calm it.
It feels where you touch it, with a click or with strokes, and has its own answer for nose, cheeks, ears, neck, shoulders, arms, hands,
belly, back, legs, knees and feet. Its feet are the most ticklish: it giggles and pulls the foot away. Go on and on, and it has had enough.
**Play with it** without any menu: shake the window it sits on, wave the pointer in front of its nose, or click a free spot of the
desktop, and it comes to look. Click the title bar of a window with Ctrl held, and it hops up there.
It sits, lies and leans on your windows by itself, or when you ask. Pull the one away it leans on, and it
stumbles or, after a hard jerk, falls over. Drag a window past it, and now and then it runs after it and hops on. Push two windows
together with it in between, and it gets squashed until there is room again.
With **Settings → Behavior → Windows push it aside** (off at first) a window you drag into it pushes it along, also while it stands in front
of your windows. Behind them it always works like that, as long as **Join in when you drag windows** is on.
**Take it by the hand** or by a foot and pull gently: it stays on its feet and gives way, stands on one leg, or walks along with you. Sitting on a window it gives you its hand or foot too, and stays seated.
Pull harder or upwards, and you lift it.
**Carry it** by dragging it anywhere else: it dangles from the hand or foot you
hold, and let go above a window it sits down there. In its bed, on its sofa or in its armchair it stays where it is comfortable:
dragging then pushes it to the left or right with its furniture, and it goes on with what it does. Pull clearly upwards, and you lift it out. **Right-click** it (or click it with
the middle button) and a wheel opens around it, with a field to write in below. Just type: Enter sends, Shift+Enter starts a new line.

* **Feed**, **Play** and **Keep busy** open a second ring with foods, games and things to do. Food is in your hand first: if your companion likes it or is hungry, it comes and takes it;
  while it sits, is busy or does not care for it, bring it over. A click beside your companion puts it away
* **Your day** has your tasks, reminders, appointments, timers and the notepad you share
* **Album** shows how the two of you get on, how your companion feels, its diary and its photos
* **Settings**, and **Make room** to put it behind your windows, hide it or quit

As long as you have written nothing, arrows or Tab choose and Enter does it. Escape goes back. The wheel closes by a click elsewhere and
after a few seconds without the pointer; what you have written is still there the next time.
Choose "Quit" and it looks in from a corner of the screen, with a huge and very sad face, and asks whether you
really mean it.

**Now and then it vanishes**, and only its head looks in from a corner of the screen, giant and curious. A click shoos it
away, "Look in from the corner" brings it on.

**Come closer** in the wheel, or said, brings it right in front of you to talk: only its head and shoulders are in the picture then. There you can
still pet and feed it, play games that need no legs, and drag it to the left or right, or clearly upwards to pick it up. Hold the mouse still
beside its face, and it lays its hand against it. "Knock on the glass" and "Draw a heart on the glass" work there best. So do faces: "Stick out your tongue", "Make a face", "Roll your eyes", "Make heart eyes", "Puff out your cheeks". "Step back" sends it to its place again.

**Ask it to do things**: "Raise your right arm", "Turn around", "Jump onto the next window" or "Come here". It
mostly does, but it has a will of its own; ask again and it gives in.

**It greets you** when it starts, with a word that fits the hour, the weather or the season. On a new day it also picks up something from
yesterday or last week. During the quiet hours it only writes its greeting.

**Its diary**: in the evening it writes two or three sentences about the day. The pages are in the album, and the cross removes one.
Open it as a large book from the album, or say "Show me your diary": leaf through it, with pictures of your days, and let it read a page to you.

**Its own place**: "Album" → "Own place" shows what your finds become and what stands where. Put your companion where you want the place and press "Settle here".

**Something new every day**: a question of the day or an early find. Skipping days costs nothing; "Settings" → "Daily life" switches it off.

**Very close**: ask it to come close, then for tea, a book, cards or "Show me your outfit". It does all of that right in front of you.
The album also keeps small pictures of first times, such as the first handstand. They show only the figure, never your desktop, stay on this
computer and are not part of the backups; the cross beside a picture deletes it. What
you talked about only gets in if it may remember conversations.

**Do things together**, from the wheel or by voice:

* rock-paper-scissors, tic-tac-toe, four in a row, hide and seek, playing ball, guessing a number, coin and dice
  * Rock-paper-scissors is played with your companion itself: it comes closer, you click one of the three hands in front of
    it, you both count, and whoever wins two rounds wins. A right-click on it ends the game.
* cards on the sofa: Mau-Mau, Blackjack (five rounds for cookies) and Last Card, in which you get rid of cards in four colors.
  Your cards are beside the sofa; take the panel at its head to move it. Click the ones that stand out, or the buttons below. To draw you can also click on the stock, and in Blackjack just say “one more” or “enough”. To play another card game, pick it in the menu or say “let's switch to Blackjack”: the cards are gathered and dealt anew. It works without a language model.
  A visiting friend sometimes wants to play too; then they ask whether you want to join.
* charades: your companion acts something out and you guess, by typing, speaking or clicking one of four answers, over five
  rounds. "Hint" helps, "stop" ends it. It works without a language model, in all ten languages; it also ends by itself
  after two rounds without a right answer, or when a meeting begins.
* chasing a firefly that you lead around with the mouse pointer, and clicking to the beat of the music that is playing
* timer ("Timer 30 seconds", "Timer 10 minutes"), pomodoro (with a goal, if you like) and a list of tasks ("Add buy milk to my list", "Buy milk is done")
* reminders that come back ("Remind me every two hours to drink", "Remind me every Monday at 8 to take out the bins")
* cooking together, in German and English: "Let's make pancakes for four people", "What should I cook today?". Say "next", "back", "again",
  "ingredients" or "how much milk?", "timer" when something is on the stove, and "put the ingredients on my list" to go shopping.
  It knows ten recipes; with a language model you can ask for any other dish. "Stop cooking" ends it.
* your day: "What's on today?" tells you the weather, appointments, alarms and tasks, "How was our day?" looks back at it
* breaks together: "Let's take an eye break" and you both look into the distance for twenty seconds, "Let's stretch together" and it shows
  you a minute of exercises; "stop" ends either
* the end of your working day: "I'm done for today" goes through your open tasks and asks what comes first tomorrow; the next morning it reminds you
* its finds: while you work it now and then finds something small and shows it to you; "What did you find?" tells you what it has so far, and the album
  shows how many of the twelve are still missing. Settings → Figure → Extras switches this off.
* appointments ("I have a meeting tomorrow at 14:00 for an hour"). During a meeting your companion is silent and stands behind your windows;
  reminders only show up as a silent bubble. "The meeting is over" ends that early.
* reading, tea, fishing, working along, dancing, watching television on the sofa ("Watch TV")
* inviting a friend: a second figure drops in for a few minutes; they greet each other with a hug, a fist bump or a high five, talk about films, books and their own stories, play board games, cards and ball, compete, dance, have tea or watch a film on the sofa

**Drop files onto it**: a figure (`.vrm`, `.glb`) is copied to your figures and your companion changes into it. A content folder
([PACKS.md](PACKS.md)) is copied too and counts at once; under "Settings" → "Figure" → "More content" you switch such folders on and off. With a text (also
`.pdf`, `.docx`, `.pptx`, `.odt`, `.odp`) or a picture (`.png`, `.jpg`) it asks what to do: put the text onto the notepad, take its lines as tasks, or just have a look. With the
language model on this computer it then says something about a text, and with one that can see also about a picture; neither gets into its diary.

**Ask for the weather**: "What will the weather be like tomorrow?" First name your town under "Settings" → "Daily life" → "Weather", or press
"Find my location automatically" there (Windows, which may ask you for permission). It knows today and tomorrow, and mentions
rain, snow, storms, heat or frost by itself, once a day at most. It also shows how such a day feels: it shivers, fans itself, holds its hands over its head or cheers
about snow, now and then until 6 p.m. The cross beside the place switches it off again.

"Settings" has six areas on the left, and a search that finds a setting in any of them. Explanations are short; the small arrow behind one unfolds the rest.

* **Figure:** which one, the language it speaks and understands (German, English, French, Spanish, Italian, Portuguese,
  Russian, Chinese, Japanese, Korean), its character, which you can shape yourself (six sliders, and a text about who it is; the text needs a language model), its size, things to wear, a wardrobe with what its file brings to take off or change (clothes with nothing below them stay on; Snowwhite has a dress, a bikini, sportswear and casual clothes, also on “put on your bikini”; shoes it took off can be moved with the mouse or hidden), ragdoll falls. Your own `.glb` and
  `.vrm` files go into the folder that "Add your own figures …" opens. "More figures" there lists those of the
  collection [otakusoul-data](https://github.com/SnowwhiteOakheart/otakusoul-data): search a name, press "Load …", read size,
  maker and licence, agree, and your companion changes into it. Loaded figures lie in the same folder; delete the file to get rid of one.
* **Behavior:** nudging windows (off at first), joining in when you drag windows, how lively it is, visitors, pranks (off at first; icons it swaps go back by themselves), staying on one
  monitor, strict needs, dancing to music, and watching you play.
* **Daily life:** quiet hours, the morning summary, the end of your working day (off at first), the evening chat, breaks (reminders to drink, to rest your eyes and to move together; all off at first), the weather, and whether it notices battery and load.
* **Voice and sound:** volume, the playback and the recording device, which of nine voices it has (with the large voice; it wins over `voice` in `voice.toml`) and how fast it speaks (each figure keeps its own voice and pace), quiet sounds of what it does (steps, pages, a cup; off at first), microphone, a key to talk, answering only to its name, interrupting it. A short "yes" or "right" does not stop it: it finishes, then answers. Keep talking, say "stop" or its name, and it is silent at once.
* **Privacy:** everything it notices, remembers and sends to the internet: window titles, songs, typing, conversations and its memories, to read and to
  delete, whole conversations kept word for word for 7 to 365 days (off at first; then you can ask "What did I tell you about my sister last week?"), looking things up, and keeping private things to itself while others watch. At the bottom: full access without asking (off at first).
* **System:** the language of the menu and of its questions (German, English or Chinese), starting with Windows, the leaner renderer, graphics memory for games and the
  data folder. "About Nudgeling" shows the version and what is new in it.

### Keys of your own

Press "Choose a key" and then the key, a combination or a mouse button (the middle one, 4 or 5). Letters and other keys you type with need
Ctrl, Alt or Windows; the cross removes the key again.

* **Key to talk** (area Voice and sound, none at first): hold it and speak. The microphone is open only for as long, even if it is switched off
  otherwise, and your companion needs no name and falls silent at once. A pause does not end your sentence, letting go does. At most 30 seconds.
* **Behind the windows and back** (area System, Ctrl+Alt+U at first): the figure stands behind your windows, in front of the desktop
  only, or comes back. Its menu, its questions and carrying it bring it in front meanwhile, an alarm for good.
* **Hide and bring back** (area System, Ctrl+Alt+N at first): the figure goes away completely or comes back, see below.

A key is only for one of these: chosen for another one, it changes over. It keeps doing what it does elsewhere: mouse button 4 also goes back in the browser. While a program that runs as administrator
is in front, Windows does not tell Nudgeling about the key to talk; the other two work there too, unless
another program has taken them. Windows only.

### The icon beside the clock

A left click hides the figure or brings it back, just like **Ctrl+Alt+N** (or the key you chose) from anywhere. Hidden, it closes the microphone and starts
nothing by itself; an alarm brings it back. Windows 11 puts new icons behind the little arrow; drag it out to keep it in
sight. A right click opens a menu:

* **Behind the windows:** puts the figure behind your windows and back
* **Mute:** it only writes, until you switch it off again or move the volume
* **Microphone:** opens and closes it
* **Back up memories now** and **Restore a backup:** see below
* **Open logs**, **Shortcut** (switches the key that hides it on and off) and **Quit**

### Backups

The memory (talks, friendship, settings) is copied once a day into `%LOCALAPPDATA%\Nudgeling\backups`: the newest of each of the last
seven days and the three newest ones are kept. Before an old one is restored, the present state is backed up too, so you can go back.
Nudgeling starts again for it. If the memory is ever damaged, the newest sound backup is used by itself and it tells you so.

When you delete something it knows about you, for example a memory, a task or an appointment, all copies go too and a new one is made
right away, so that nothing of it is left.

The copies are on the same disk. Against a broken one, copy the folder elsewhere now and then.

### If something goes wrong

The logs are in `%LOCALAPPDATA%\Nudgeling\logs`: `nudgeling.log` for the program, `stage.log` for the figure and `crash.log` after a
crash. Nothing is sent anywhere. What you say is not in there, only how long it was. `crash.log` can contain bits of text, so read it before you pass it on.

## Voice and mind

Run the Cargo commands below from the `daemon` directory.

The program runs llama.cpp (`llama-server`) and CrispASR (speech in and out) as local child processes. The setup assistant fills in
everything. By hand: on first start the daemon writes `%LOCALAPPDATA%\Nudgeling\voice.toml`; fill in the model paths (LLM GGUF +
optional `mmproj`, Qwen3-TTS model + tokenizer, whisper model). If OtakuSoul is installed, the runtime paths are detected
automatically. With a Vulkan build, `card = 1` in `[llm]`, `[tts]` and `[stt]` picks the graphics card
(`llama-server --list-devices` and `crispasr --diagnostics` count them, each in its own order); without it the build decides.

**Speech recognition** (Settings → Voice → Listening): "Exact" is Whisper, which needs about 1 GB of graphics memory. "Light" is TinyASR on the
processor: no graphics memory, not fooled by noises, but a little worse with long sentences and names, and it only knows the language of the
figure. "Automatic" is Whisper as long as there is room, and TinyASR when graphics memory runs short or a game has it. For "Automatic"
and "Light" Nudgeling loads about 40 MB once from Hugging Face, and again for a language of another group.

**New versions** of both programs: once a week Nudgeling looks on GitHub, tells you what there is and how large it is, and only loads it
after your yes. It tries the new version out, and if the models do not run in it, the old one comes back. "Check" in the area System
looks right away; the switch above it turns the look off. Programs you put somewhere else yourself are left alone.

**A new version of Nudgeling itself** is looked for once a day. As long as there is one, your companion asks you once a day from a corner of
the screen. After your yes it loads the installer, ends, is replaced and starts again; settings, memories and models stay as they are. If it
does not work, the old version comes back and says so, and `logs\update.log` in the data folder tells why. If you unpacked Nudgeling instead
of installing it, and on Linux, it offers to open the page with the download.

If you plug in a headset or choose another output, the sound follows by itself. Windows often leaves the microphone as it was, though: choose the
playback and the recording device yourself under "Settings" → "Voice and sound". While a chosen device is unplugged, that of the system is used.
If the driver of your microphone swallows the beginnings of words, try **Unfiltered microphone** there (Windows): the sound then comes without
the noise and echo removal of the driver, so use headphones. If the driver cannot do that, the microphone is opened as always.

None of this is required. Without a language model (`enabled = false` under `[llm]`, or nothing configured) the buddy still
lives, plays and obeys fixed phrases, typed or spoken: "Timer 10 minutes", "Sit down", "Read a book",
"Play rock, paper, scissors with me", "Flip a coin". It also gets the gist of other wordings ("I could use
a break"), in all its languages, asks a small question now and then and remembers your name, birthday and favourites
("My name is Kim", "What do you know about me?", "Forget everything about me"). It keeps a list of tasks: "Add buy milk to my
list", "Buy milk is done". Without a voice it writes into its speech bubble.

In German and English it can do more without a model: "Open Spotify", "Push the browser to the left", "Make the window bigger",
"Write down: call Mum", "Read me the notepad", "Remember that my key is under the mat", "What is 15 percent of 80?", "How many
days until Christmas?", "What is an axolotl?" (from Wikipedia, if looking things up is allowed), "Cancel the alarm at 7",
"Let's play a quiz", "Tell me a riddle" or "Tell me a story in which I decide". If it is not sure what you mean, it asks.
Drop a text, a PDF or a picture with words onto it to have it read aloud.

On Windows it also finds its way around in other programs, with or without a model, in the window you used last:
* "Where is the save button?", "Where do I find the settings?": it draws a frame around it for a few seconds, goes there and points at it. It
  only finds what is visible right now, not what is inside a closed menu, and it never clicks.
* "Let me know when the download is finished": it looks for a progress bar every five seconds and tells you once it is done. Without such a bar
  name the words to wait for: "Tell me when Ready appears", "Tell me when Please wait is gone". It watches up to three windows for
  up to six hours; "Stop watching" ends it.

It reads the labels only when you ask for this, keeps none of them and gives none to a language model. What you typed into a field it does
not read. Some programs do not tell what they show. Switching off window titles switches this off too.

"What song is playing?" gets the name of the song, whether it plays in a music program or on a page like YouTube. It takes the
name from the media display of the system, so nothing is recorded. If it says nothing about a song, the title did
not tell that it is one; asking works anyway. Switching off window titles switches this off too.
With "Remember songs" under Settings → Privacy (off at first) it counts which songs you play. If one comes often it says so, or asks whether
it is your favourite. A song counts after 45 seconds. One that a player repeats without a break counts once.

"What does my packing list say?" lets it look for that file in your folders and read it, after you agreed; "What is in my downloads?" lists a
folder. It reads texts, PDF, Word and OpenDocument files and looks at pictures, but changes nothing. This needs a language model on your computer.
"Read me what is on the notepad" reads the open sheet aloud.

With **full access without asking** ("Settings" → "Privacy") it no longer asks before it looks, and now and then, about every ten minutes, it looks by
itself what you are doing and says something about it. By itself it leaves out private browser windows and password managers, and it stays quiet
in meetings, in quiet hours and while others are watching. The switch is only there while no remote model is set up, and stays on until you switch it off. It also switches on that it sees and remembers window titles and songs and
notices typing; you can switch each of these off again by itself.

With more than one monitor, "Go to the next screen" (or the left or right one) sends it there. "Stay on this screen" keeps it
where it is until you say "You may go everywhere again" or the program ends; the switch under "Settings" → "Behavior" lasts.

It knows what it wears and what else it has: "What are you wearing?", "Take off your wings", "Put on the crown", spoken or written.
That covers everything under "To wear" and "Wardrobe" in the menu, and nothing else: clothes with nothing below them stay on.

"Tell me something about this song" makes it look the song up in the Wikipedia and in [MusicBrainz](https://musicbrainz.org)
(year, album, genre) and answer in a sentence or two. If neither knows the song, it searches the internet for it. Only title and artist
go out, and only when you ask. Lyrics are not looked up.

If you ask about something it does not know or that may have changed ("Who won yesterday?", "What does a litre of petrol
cost right now?", "Look up when ..."), it says that it will check, searches the internet and answers in a sentence or two. The
search goes to [Exa](https://exa.ai), without an account or a key, and to the Wikipedia if Exa does not answer. Without a key Exa gives only
a few searches for free; the figure says so once a day when they are used up. With an account there you can enter a key of your own under
Settings → Privacy. It is kept in the password store of the system and goes only to Exa, which can then tell that the searches are yours. Only the words to
search for go out, or your question as you asked it if a small model announces a search and does not do it itself. Words from window titles and from its memories stay here unless you said them yourself; songs may be searched for. If the first
search does not hold the answer, it searches once more. Below its bubble you see what it searched for and which pages were found; a click
opens one in your browser. Click the figure, and for ten minutes the same stands below the field to write in. It opens no pages itself, fills in no forms and signs in nowhere, and it can be wrong, like any search. During a visit the two figures
may also search for films and books to talk about, with nothing about you in it. The switch for all this and for the songs is "Look things up" in the settings.

With an `mmproj` the buddy can look at a window ("What does this window say?"), on Windows also at the whole screen the mouse
pointer is on ("Have a look at my desktop"), and on Windows and Linux through the webcam ("What am I holding up?"). On Linux
with Wayland it can look at the screen only: your desktop asks in a window of its own (`xdg-desktop-portal`) what may be in the
picture, and the file it writes for that is read and removed. The webcam needs the rights on `/dev/video*`, which the user at
the desk usually has; otherwise add your account to the `video` group. Each time it asks first,
takes one picture and does not store it. "Yes, for this session" lets it look at windows and the screen without asking until
Nudgeling ends; for the webcam it always asks.

**It watches you play.** While a game fills one screen, your companion sits down on another one with popcorn or a
controller and looks over. With only one screen it stays out of the game. "Watch you play" under Behavior switches it off.
Switch on "Comment on the game" there, and it says something about it every few minutes. For that it takes a picture of the
game without asking; the picture stays on your computer and is not stored. It needs a language model that can see, and keeps
quiet while the graphics card is nearly full.

**While you play** ("Free graphics memory for games" under System) you choose when the language model, the voice and the speech
recognition leave the graphics card:

- **Automatic** (at first): only when less than a tenth of the memory, or 1.5 GB, is left beside the game
- **Always:** as soon as a game fills the screen for five seconds
- **Never:** they stay

Until the game ends, the microphone is closed and the buddy only understands typed fixed phrases; then everything comes back by
itself. With the speech recognition on "Automatic" or "Light" the microphone stays open, and it understands the fixed phrases when you
say its name first. A minimized game counts as running for half an hour. Films, browsers and slides are no games. Model servers you started
yourself are left alone.

Without enough free VRAM a remote model can step in. This is off by default; if you turn it on, the conversation
and what the buddy remembers and knows about its own looks go to that provider (pictures never do):

```toml
[remote]
policy = "prefer_local"              # local_only (default), prefer_local, prefer_remote, fastest, cheapest
patience_secs = 15                   # a model that takes longer to begin is skipped
url = "https://api.openai.com/v1"    # any OpenAI-compatible API, with version
model = "<model name>"

[[remote.more]]                      # as many as you like
api = "anthropic"                    # openai (default), anthropic, gemini; the last two need no url
model = "claude-opus-5-6"
effort = "low"                       # how long it thinks; "none" for older models without this setting
price_in = 4.0                       # dollars per million tokens, only for "cheapest"
price_out = 20.0
```

The key goes into the system's password store (it asks for it without showing it), or into the environment
variable `NUDGELING_API_KEY`:

```powershell
cargo run -p nudgeling-daemon -- set-key                            # for the model under [remote]
```
```powershell
cargo run -p nudgeling-daemon -- set-key --host api.anthropic.com   # for one under [[remote.more]]
```

By default the buddy finds what it knows about you by words. With a small embedding model (any GGUF that
`llama-server --embedding` loads, e.g. Qwen3-Embedding-0.6B) it also finds what means the same, and understands more wordings while there is no language model; it runs on the
processor:

```toml
[embedding]
model = "C:/models/Qwen3-Embedding-0.6B-Q8_0.gguf"
min_similarity = 0.5                 # from which on a memory is related; depends on the model
```

On Windows it starts what is in your start menu, programs and games ("Open the calculator", "Start Blender"). Others go into
`apps.toml` in the same folder (name, full path, fixed arguments); on Linux only those are started.
It starts them right away when you ask, at most four a minute; `audit` in the console lists what it did.

Ask it to write something ("Write me a mail to ...", "Write a shopping list in Notepad"), and it puts the finished text into
the clipboard and tells you; you paste it with Ctrl+V where you want it. It never reads the clipboard and does not type into programs.

With `microphone = true` you can just speak. Without a headset switch off "Allow interrupting" in the menu so the buddy does not hear itself.
With "Only when called by name" it only answers after it is called by its name, and for 30 seconds after it spoke
without it. It answers to the name you gave it (Settings → Figure, or "I'll call you Lumi"), to the one in its
file and to the first word of each. More names go into `wake_words = ["Mia", "Kiko"]` in `voice.toml`.
`barge_in` and `wake_words` there only decide how these two switches start out: once you have changed a setting in the
menu, the menu counts.

### Plugins

A plugin gives the buddy one more thing it can do. It is a folder in `%LOCALAPPDATA%\Nudgeling\plugins` with a program
of any language and a `plugin.toml`:

```toml
title = "Weather"                                            # shown to you
description = "Tells today's weather for a city."            # tells the model when to use it
program = "weather.exe"                                      # in this folder or an absolute path; no scripts
# args = ["--short"]
# timeout_secs = 10

[parameters.city]
type = "string"                                              # string, number or boolean
description = "Name of the city"
# optional = true
```

It gets `{"city":"Cologne"}` on its standard input and prints its answer as text. The buddy shows you what it is going to
send and asks every time. Still, only install plugins you trust: like any program they can do what you can do.

### Content folders

More to say, dances and things to wear can be added as plain files, without programming: [Content packs](PACKS.md).

To see what a figure or a content folder holds, open **Figure** > **Choose a figure** > **Look into the files**. It shows
size, triangles, expressions, what can be taken off, wings and missing bones, and says why a file is left out.

## Developer commands

Run these commands from the `daemon` directory.

The daemon with its console starts the stage too; a stage that crashes comes back, closing it ends the daemon as well:

```powershell
cargo build -p nudgeling-stage                                  # the daemon looks for it beside itself
```
```powershell
cargo run -p nudgeling-daemon                                   # add `-- run --no-stage` to start the stage yourself
```

`help` in the console lists its commands, among them `windows`, `push right 400 <title>`, `mood`, `bond`, `memories`, `forget 12`,
`gesture wave`, `peek`, `corner`, `icon`, `alarm 25 Tee`, `pomodoro start`, `hide`, `show`, `mute on`, `backup`, `backups` and
`restore <file>`. The same works in the text field of the menu with a slash: `/push right 300 Editor`. `say <text>` talks to it.
`grow <title>` and `shrink <title>` resize a window; `nudge [push|squeeze|peek]` does at once what it otherwise only does to
windows when it is bored. The program that is running takes the same commands from a terminal, for debugging:

```powershell
cargo run -p nudgeling-daemon -- send nudge squeeze
```

`run --temperament <curious|lazy|playful|cuddly|shy>` picks the pace at which the first figure starts.

Demos that only move a window of their own:

```powershell
cargo run -p nudgeling-daemon -- demo-push                      # add --wait-stage 20 to see the figure push
```
```powershell
cargo run -p nudgeling-daemon -- demo-sit --down rope           # sits on it and abseils (or jump, climb)
```

For those start the stage in a second terminal; `-- --screen=0` keeps it on one monitor:

```powershell
cargo run --release -p nudgeling-stage
```

Check the voice without a microphone (plays audio on your speakers):

```powershell
cargo run -p nudgeling-daemon -- voice-test --roundtrip --say "Hallo, wie geht es dir?"  # --mute: no sound
```
