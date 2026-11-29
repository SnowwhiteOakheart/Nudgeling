extends SceneTree
## Shows how Godot imported a VRMA clip (stored as .glb).
## godot --headless --path stage --script res://tools/vrma_inspect.gd -- res://animations/x.glb


func _initialize() -> void:
	for path: String in OS.get_cmdline_user_args():
		_inspect(path)
	quit()


func _inspect(path: String) -> void:
	print("\n=== ", path)
	var mapping: Dictionary = VrmaClip.read_humanoid_mapping(path)
	print("  humanoid mapping: ", mapping.size(), " bones, e.g. ", mapping.keys().slice(0, 6))
	var packed: PackedScene = load(path) as PackedScene
	var scene: Node = packed.instantiate()
	var player: AnimationPlayer = scene.find_children("*", "AnimationPlayer", true, false)[0] as AnimationPlayer
	for anim_name: StringName in player.get_animation_list():
		var anim: Animation = player.get_animation(anim_name)
		print("  animation '%s' length=%.2fs loop=%d tracks=%d" % [anim_name, anim.length, anim.loop_mode, anim.get_track_count()])
		for t: int in mini(anim.get_track_count(), 4):
			print("    track ", t, " type=", anim.track_get_type(t), " path=", anim.track_get_path(t), " keys=", anim.track_get_key_count(t))
	var skeletons: Array[Node] = scene.find_children("*", "Skeleton3D", true, false)
	print("  skeletons: ", skeletons.size())
	if not skeletons.is_empty():
		var skel: Skeleton3D = skeletons[0] as Skeleton3D
		print("  skeleton bones: ", skel.get_bone_count(), " first: ", skel.get_bone_name(0), ", ", skel.get_bone_name(1))
	scene.free()
