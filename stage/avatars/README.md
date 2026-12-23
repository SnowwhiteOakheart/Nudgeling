# Avatars

Model files are **not committed** (see `.gitignore`); respect each model's license.
Without a model the procedural `PlaceholderAvatar` is used.

## VRM (anime, recommended)

The **godot-vrm** importer and the MToon shader are vendored in `res://addons/`
(V-Sekai, MIT, commit noted in `addons/VENDORED.txt`) and enabled in `project.godot`.

The easy way: put `.vrm` files into the `avatars` folder of the data directory (menu, "Figur" → "Eigene Figuren …"
opens it) and choose one in the menu. They are read as they are, without importing (`scripts/avatar/figures.gd`), and
the choice is remembered. All 98 VRM models at hand loaded this way, in about 0.3 s each. For development:

1. Copy a `.vrm` into this folder and import the project once
   (`godot --headless --path stage --import`).
2. Choose the model: set `AvatarController.model_path` in `scenes/MainStage.tscn`,
   or pass it at runtime: `godot --path stage -- --model=res://avatars/seed_san.vrm`.
3. Check what was imported and bound:
   `godot --headless --path stage --script res://tools/vrm_diagnose.gd -- res://avatars/seed_san.vrm`

`VrmAvatar` binds expressions in this order: `expression_map` override → the VRM
expression animations godot-vrm generates (spec-correct for VRM 0.x and 1.0) →
blend-shape names → composites (`strain`, `focused` are built from
angry/blink/ih when a model has none). godot-vrm normalises both VRM versions to
face +Z.

### Tested models (Godot 4.8-rc1, godot-vrm e15199f)

| File | Source | License | Result |
|---|---|---|---|
| `seed_san.vrm` | [vrm-c/vrm-specification samples](https://github.com/vrm-c/vrm-specification/tree/master/samples/Seed-san) | CC0 (VRM meta: redistribution allowed) | VRM 1.0, all humanoid bones except optional `UpperChest`, all 13 expressions bound (11 from VRM animations, 2 composites), push/IK verified in the overlay |
| `hinzka_female.vrm` | [hinzka/52blendshapes-for-VRoid-face](https://github.com/hinzka/52blendshapes-for-VRoid-face) | README says free incl. redistribution, but the **embedded VRM meta says `Redistribution_Prohibited`** → local use only | VRM 0.x, 70 expressions incl. 52 ARKit, all 13 protocol expressions bound |
| three VRoid Studio exports (VRM 1.0) | local files | not in the repository | 1.59–1.91 m, all humanoid bones, all expressions bound; posture, walking, sitting, carrying and pushing checked in captures |

## Body animations

`VrmAvatar.motion_clips` maps roles (idle, walk, talk, float, strain) to VRM Animation
clips. godot-vrm cannot import `.vrma` yet, so clips are stored with a `.glb`
extension (a VRMA file is a glTF file) and retargeted by `VrmaClip` at load time.
The bundled set is the Quaternius Universal Animation Library starter subset (CC0),
see `animations/quaternius-ual/LICENSE.txt`.

## Realistic PBR glTF

Use a humanoid `.glb`, retarget the skeleton to `SkeletonProfileHumanoid` in
the import dialog and map ARKit/custom blend shapes in `expression_map`.
