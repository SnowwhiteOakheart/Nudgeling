extends SceneTree
## Prints what the VRM importer produced for each model and how VrmAvatar
## binds it. Usage:
##   godot --headless --path stage --script res://tools/vrm_diagnose.gd -- res://avatars/a.vrm ...

const HUMANOID_BONES: Array[StringName] = [
	&"Hips", &"Spine", &"Chest", &"UpperChest", &"Neck", &"Head",
	&"LeftUpperArm", &"LeftLowerArm", &"LeftHand", &"RightUpperArm", &"RightLowerArm", &"RightHand",
	&"LeftUpperLeg", &"LeftLowerLeg", &"LeftFoot", &"RightUpperLeg", &"RightLowerLeg", &"RightFoot",
]


func _initialize() -> void:
	var paths: PackedStringArray = OS.get_cmdline_user_args()
	for path: String in paths:
		await _diagnose(path)
	quit()


func _diagnose(path: String) -> void:
	print("\n=== ", path)
	var packed: PackedScene = load(path) as PackedScene
	if packed == null:
		print("  ERROR: not loadable as PackedScene")
		return
	var model: Node3D = packed.instantiate() as Node3D
	root.add_child(model)
	print("  root: ", model.get_class(), " script=", model.get_script())
	var meta: Variant = model.get("vrm_meta")
	if meta != null and meta is Resource:
		var m: Resource = meta
		print("  meta: title=", m.get("title"), " spec=", m.get("spec_version"), " license=", m.get("license_name"),
			" redistribution=", m.get("allow_redistribution"))

	var avatar := VrmAvatar.new()
	root.add_child(avatar)
	model.get_parent().remove_child(model)
	avatar.setup(model)
	var skel: Skeleton3D = avatar.skeleton
	if skel == null:
		print("  ERROR: no skeleton")
		return
	print("  skeleton: ", skel.get_bone_count(), " bones")
	var missing: Array[StringName] = []
	for bone: StringName in HUMANOID_BONES:
		if skel.find_bone(bone) < 0:
			missing.append(bone)
	print("  humanoid bones missing: ", missing if not missing.is_empty() else "none")
	print("  measured height: %.3f m" % avatar.get_height())

	# Facing: VRM 1.0 / godot-vrm should face +Z. Check via the left arm side
	# (character's left is +X when facing +Z).
	var left: int = skel.find_bone(&"LeftUpperArm")
	var right: int = skel.find_bone(&"RightUpperArm")
	if left >= 0 and right >= 0:
		var lx: float = skel.get_bone_global_rest(left).origin.x
		var rx: float = skel.get_bone_global_rest(right).origin.x
		print("  arm x (skeleton space): left=%.3f right=%.3f -> facing %s" % [
			lx, rx, "+Z" if lx > rx else "-Z"])

	var shapes: int = 0
	for mesh: MeshInstance3D in _meshes(model):
		shapes += mesh.get_blend_shape_count()
	print("  meshes: ", _meshes(model).size(), ", blend shapes total: ", shapes)
	var bound: Array[String] = []
	var unbound: Array[String] = []
	for key: Variant in VrmAvatar.DEFAULT_EXPRESSION_MAP.keys():
		var name := StringName(str(key))
		var n: int = avatar.bound_count(name)
		if n > 0:
			bound.append("%s=%d[%s]" % [name, n, avatar.binding_sources.get(name, "?")])
		else:
			unbound.append(str(name))
	print("  expressions bound: ", ", ".join(bound))
	print("  expressions NOT bound: ", ", ".join(unbound) if not unbound.is_empty() else "none")

	# Functional check: weights must reach the mesh, overlapping ones add up.
	for expr: StringName in [&"happy", &"strain", &"aa"]:
		avatar.set_expression_weight(expr, 1.0)
		avatar._flush_blend_shapes()
		print("  %s=1.0 -> blend shapes > 0: %d" % [expr, _active_shapes(model)])
		avatar.set_expression_weight(expr, 0.0)
		avatar._flush_blend_shapes()
	print("  after reset -> blend shapes > 0: %d" % _active_shapes(model))
	# Body motions: after playing each clip the upper arms must leave the
	# T-pose (in T-pose they point sideways, y ~ 0).
	print("  body motions: ", avatar.body_motions())
	var arm: int = skel.find_bone(&"LeftUpperArm")
	var elbow: int = skel.find_bone(&"LeftLowerArm")
	var hips: int = skel.find_bone(&"Hips")
	for motion: String in avatar.body_motions():
		avatar.body_player.play(StringName("body/" + motion))
		avatar.body_player.advance(0.6)
		await process_frame
		await process_frame
		var dir: Vector3 = (skel.get_bone_global_pose(elbow).origin - skel.get_bone_global_pose(arm).origin).normalized()
		var hips_y: float = skel.get_bone_global_pose(hips).origin.y
		var rest_y: float = skel.get_bone_global_rest(hips).origin.y
		print("    %-6s left upper arm dir=(%.2f, %.2f, %.2f)  hips y %.3f (rest %.3f)  knee bend %.0f°  stance %.2f m  index curl %.0f°" % [
			motion, dir.x, dir.y, dir.z, hips_y, rest_y, _knee_bend(skel), _stance(skel), _finger_curl(skel)])

	var anim: AnimationPlayer = _find_anim(model)
	if anim != null:
		print("  AnimationPlayer animations: ", anim.get_animation_list())
	avatar.queue_free()


## Angle between thigh and shin of the left leg (0 = straight).
func _knee_bend(skel: Skeleton3D) -> float:
	var hip: Vector3 = skel.get_bone_global_pose(skel.find_bone(&"LeftUpperLeg")).origin
	var knee: Vector3 = skel.get_bone_global_pose(skel.find_bone(&"LeftLowerLeg")).origin
	var ankle: Vector3 = skel.get_bone_global_pose(skel.find_bone(&"LeftFoot")).origin
	return rad_to_deg((knee - hip).angle_to(ankle - knee))


## Horizontal distance between the feet.
func _stance(skel: Skeleton3D) -> float:
	var l: Vector3 = skel.get_bone_global_pose(skel.find_bone(&"LeftFoot")).origin
	var r: Vector3 = skel.get_bone_global_pose(skel.find_bone(&"RightFoot")).origin
	return Vector2(l.x - r.x, l.z - r.z).length()


## Bend of the left index finger (proximal -> distal tip direction vs hand).
func _finger_curl(skel: Skeleton3D) -> float:
	var hand: int = skel.find_bone(&"LeftHand")
	var prox: int = skel.find_bone(&"LeftIndexProximal")
	var dist: int = skel.find_bone(&"LeftIndexDistal")
	if hand < 0 or prox < 0 or dist < 0:
		return -1.0
	var h: Vector3 = skel.get_bone_global_pose(hand).origin
	var p: Vector3 = skel.get_bone_global_pose(prox).origin
	var d: Vector3 = skel.get_bone_global_pose(dist).origin
	return rad_to_deg((p - h).angle_to(d - p))


func _active_shapes(model: Node) -> int:
	var count: int = 0
	for mesh: MeshInstance3D in _meshes(model):
		for i: int in mesh.get_blend_shape_count():
			if mesh.get_blend_shape_value(i) > 0.001:
				count += 1
	return count


func _meshes(node: Node) -> Array[MeshInstance3D]:
	var out: Array[MeshInstance3D] = []
	if node is MeshInstance3D:
		out.append(node as MeshInstance3D)
	for child: Node in node.get_children():
		out.append_array(_meshes(child))
	return out


func _find_anim(node: Node) -> AnimationPlayer:
	if node is AnimationPlayer:
		return node as AnimationPlayer
	for child: Node in node.get_children():
		var found: AnimationPlayer = _find_anim(child)
		if found != null:
			return found
	return null
