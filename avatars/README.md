# Figures

`.glb` files (made with Blender, see [docs/FIGURES.md](../docs/FIGURES.md)) and `.vrm` files (0.x and 1.0) are read as
they are. Your own ones belong into the `avatars` folder of the data directory; the menu opens it.

The five bundled models were created by **Snowwhite Oakheart** with VRoid Studio and Blender.
Snowwhite Oakheart is the default on first launch.

| Figure | File |
|---|---|
| Snowwhite Oakheart | `snowwhite_oakheart.vrm` |
| Finn Flinkfuß | `finn_flinkfuss.vrm` |
| Nia Quill | `nia_quill.vrm` |
| Lyra Sternenhain | `lyra_sternenhain.vrm` |
| Leo Winter | `leo_winter.vrm` |

All five files come from the [OtakuSoul data collection](https://github.com/SnowwhiteOakheart/otakusoul-data/tree/main/avatars/vrm).
They are © 2026 Snowwhite Oakheart under the
[OtakuSoul Avatar License 1.0](https://github.com/SnowwhiteOakheart/otakusoul-data/blob/main/avatars/vrm/OTAKUSOUL-AVATAR-LICENSE.md):
use only in the builds of Nudgeling, OtakuSoul and OtakuSoul for Android published by Snowwhite Oakheart, not in forks or
self-built versions, which must remove them. No redistribution of the files (unmodified installers may be passed on), no
modification, no publications that generate revenue. The files are unchanged apart from their filenames.

`snowwhite_oakheart.vrm` also contains the animations `Wings_Fold`, `Wings_Unfold`, `Wings_Folded_Idle`, `Wings_Flap` and
`Wings_Glide`, which Nudgeling plays (`nudgeling-figure::wings`).

More of that collection can be loaded in the menu ("Figur" → "Weitere Figuren"). They are not part of this repository; name,
maker, licence and source are written beside each loaded file (`<file>.license.txt`). Fan figures are marked as such.

The application's MIT licence covers only the Rust code, not these figures.

Other files in this folder are ignored by git. Respect the licence of each model.
