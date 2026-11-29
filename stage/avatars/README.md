# Avatars

Drop avatar models here and set `AvatarController.model_path` in
`scenes/MainStage.tscn` (e.g. `res://avatars/buddy.vrm`).

## VRM (Anime, empfohlen für den Start)

1. Install the **godot-vrm** addon (V-Sekai, MIT) into `res://addons/vrm/`
   (Asset Library: "VRM Importer" or https://github.com/V-Sekai/godot-vrm) and
   enable it under *Project → Project Settings → Plugins*.
2. Copy the `.vrm` file into this folder; godot-vrm imports it as a scene with
   MToon materials, spring bones (hair/clothes) and humanoid bone names.
3. Set `model_path`. `VrmAvatar` binds VRM 1.0 / VRM 0.x expression blend
   shapes automatically; override via `VrmAvatar.expression_map`.

## Realistic PBR glTF

Use a humanoid `.glb`, retarget the skeleton to `SkeletonProfileHumanoid` in
the import dialog and map ARKit/custom blend shapes in `expression_map`.

Without a model the procedural `PlaceholderAvatar` is used.
Model files are not committed (see `.gitignore`); respect each model's license.
