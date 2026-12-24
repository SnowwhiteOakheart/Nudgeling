# Making a figure with Blender

A figure is one binary glTF file (`.glb`). Blender exports it without an add-on. What glTF has no place for (toon
shading, swinging hair) is said with **custom properties**.

Check a file with

```powershell
cargo run -p nudgeling-figure --example inspect -- figure.glb
```

## Body

- One armature in **T-pose**, 1 unit = 1 m, feet at the origin. It looks along **-Y in Blender** (front view), which
  becomes +Z in glTF.
- Bones are recognized by name: `Hips`, `Spine`, `Chest`, `UpperChest`, `Neck`, `Head`, `LeftEye`, `LeftShoulder`,
  `LeftUpperArm`, `LeftLowerArm`, `LeftHand`, `LeftUpperLeg`, `LeftLowerLeg`, `LeftFoot`, `LeftToes`,
  `LeftIndexProximal` / `Intermediate` / `Distal`, ... and the same with `Right`. Names of Mixamo, VRoid and Rigify's
  deform bones (`DEF-...`) work as well. Fingers, toes, eyes, shoulders and `UpperChest` are optional.
- At most four bones per point.
- Animations are not needed: the program brings its own and fits them to the figure.

## Face

Shape keys called `happy`, `angry`, `sad`, `relaxed`, `surprised`, `blink` (or `blinkLeft` and `blinkRight`), and for
speaking `aa`, `ih`, `ou`, `ee`, `oh`. Alternatively the 52 shapes of ARKit (`mouthSmileLeft`, `jawOpen`, ...).

## Custom properties

**Material** (Properties → Material → Custom Properties). With `toon_shade_color` it is drawn as a toon surface,
without it as an ordinary PBR surface:

| Name | Type | Meaning |
|---|---|---|
| `toon_shade_color` | 3 floats | color in the shade, linear, multiplied with the texture |
| `toon_shift` | float | border between light and shade, -1..1 (usual: -0.05) |
| `toon_hardness` | float | 0 soft .. 1 hard border (usual: 0.95) |
| `rim_color`, `rim_power` | 3 floats, float | light along the edge of the body |
| `outline_width`, `outline_color` | float, 3 floats | line around it, in meters (usual: 0.001) |
| `depth_write` | int | 1 for transparent surfaces that cover what is behind, e.g. eyelashes |

Blender's own shader nodes for toon shading are not exported; only the Principled BSDF with its textures is.

**Pose bone** (Pose Mode → Properties → Bone → Custom Properties) at the first bone of a strand of hair or cloth;
the bones below it take over the values:

| Name | Meaning |
|---|---|
| `spring_stiffness` | how strongly it returns to its shape, about 0.5..4; makes the strand swing |
| `spring_drag` | 0..1, how quickly it calms down (0.4) |
| `spring_gravity` | pull downwards (0) |
| `spring_radius` | its thickness in meters for collisions (0.02) |

**Collisions:** an empty, parented to a bone, with `collider_radius` (meters). Hair and clothes stay outside of it.
Two or three for head and chest and one per thigh are enough.

**Helper bones** (twisted forearms): `follow_bone` = name of the other bone, `follow_kind` = `roll`, `aim` or
`rotation`, `follow_axis` = `X`, `Y`, `Z`, `follow_weight`.

## Export

File → Export → glTF 2.0, format **glTF Binary**; then

- Include → **Custom Properties** on
- Data → Mesh: **UVs**, **Normals**; Shape Keys on, with **Shape Key Normals**
- Data → Skinning on, Armature → **Use Rest Position Armature** on (off if the T-pose is a pose and not the rest)
- Animation off

## From VRM

`.vrm` files need no conversion. To change one in Blender: rename it to `.glb`, import it, name the bones as above,
set the properties and export. `avatars/seed_san.glb` was made this way.
