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

All five figures originate from the [OtakuSoul data collection](https://github.com/SnowwhiteOakheart/otakusoul-data/tree/main/avatars/vrm)
and are licensed here by © 2026 Snowwhite Oakheart under
[CC BY-NC-ND 4.0](https://creativecommons.org/licenses/by-nc-nd/4.0/) (with matching embedded
[VRM Public License 1.0](https://vrm.dev/licenses/1.0/) metadata):
free to use and redistribute unmodified — including in forks and self-built versions of Nudgeling — for non-commercial
purposes with attribution (`Snowwhite Oakheart`). No modification, no commercial use.

`snowwhite_oakheart.vrm` also contains the animations `Wings_Fold`, `Wings_Unfold`, `Wings_Folded_Idle`, `Wings_Flap` and
`Wings_Glide`, which Nudgeling plays (`nudgeling-figure::wings`).

It wears one of four looks (`KHR_materials_variants`): `Dress`, `Bikini`, `Sport` and `Casual`. What a look does not have
wears the material `Not in this look`, which is never drawn.

More of that collection can be loaded in the menu ("Figure" → "More figures"). They are not part of this repository; name,
maker, licence and source are written beside each loaded file (`<file>.license.txt`). Fan figures are marked as such.

The application's MIT licence covers only the Rust code, not these figures.

Other files in this folder are ignored by git. Respect the licence of each model.
