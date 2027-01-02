# Making a content folder

More to say, more dances, more to wear: all of it as plain files, without programming. Nothing in a content folder is
ever run, it is only read.

Put a folder into `%LOCALAPPDATA%\Nudgeling\packs` (menu, "Settings" → "System" opens the data folder):

```text
packs\carnival\
  pack.toml          required
  lines\de.json      more to say, one file per language: de en fr es it pt ru zh ja ko
  dances\polka.vrma  dances (VRM Animation)
  things\nose.glb    something to wear
```

Or drag the folder onto the figure, which copies it there. The menu lists all of them under "Settings" → "Figure" → "More content":
each one can be switched off, and what you put there counts at once when you open that page or press "Read again". What does not fit is left out; the log (`logs\nudgeling.log` for lines and folders,
`logs\stage.log` for dances and things) says why.

## pack.toml

```toml
title = "Carnival"
author = "Your name"          # optional
license = "CC0-1.0"           # optional; say it if you pass the folder on

[things.nose]                 # only for things that need it: the file name without .glb
title = "Clown's nose"        # otherwise the file name
place = "eyes"                # "head" (on top, the usual place) or "eyes" (between the eyes, before the face)
```

## Lines

Occasions and what to say then:

```json
{
  "joke": ["Was ist rot und schlecht für die Zähne? Ein Ziegelstein."],
  "good_night": ["Schlaf gut, du Nachteule!"],
  "task_done": ["{task} ist weg, hurra!"]
}
```

The names are those in [`lines/en.json`](../daemon/crates/nudgeling-brain/src/companion/lines/en.json), both the lists
at the top and those under `topics` (write them side by side here). The new lines join the ones that are there.

- Places such as `{task}` or `{number}` have to be the same as in the lines that are there, otherwise a line is left out.
- At most 240 letters per line and 500 lines per occasion.
- `skills`, `catches`, `friend_says` and `friend_answers` cannot be extended, their order has a meaning.

## Dances

`.vrma` files; the figure shows a new one first, then picks one of all dances each time, and now and then one of its own. Feet that hover or slide are
put on the floor while the file is read, and a long way through a room is kept to a small one. Mind the licence of the motion.

## Things

A binary glTF file (`.glb`), for example from Blender:

- Its **origin** is the place where it sits: the lower edge of a hat in the middle, the back of a nose.
- 1 unit = 1 m for a figure 1.6 m tall. It is made larger or smaller for others and for large heads.
- Its front is **-Y in Blender**, as with figures.
- Every material is drawn in **one color**, its base color; a texture counts with its average. Several materials give
  several colors. Bones and animations do nothing.
- At most 20,000 triangles and 16 MB.

It then stands in the menu under "Settings" → "Figure" → "To wear". A few things of the program itself are there as well; they come with the friendship.
