class_name VrmaClip
extends RefCounted
## Retargets a VRM Animation (VRMC_vrm_animation, stored as .glb so Godot
## imports it) onto a humanoid Skeleton3D using SkeletonProfileHumanoid bone
## names (godot-vrm models).
##
## Per bone the clip rotation is converted into a world-space delta against
## the clip's rest pose and re-applied relative to the target's rest pose:
##   delta  = srcParentRest * q * srcRest^-1
##   target = tgtParentRest^-1 * delta * tgtRest
## so rigs with different rest orientations get the same visible motion.
## Hips translation is scaled by the hips-height ratio; horizontal root motion
## is dropped (the stage moves the avatar itself).

const GLB_MAGIC := 0x46546C67
const JSON_CHUNK := 0x4E4F534A
## Key in the `weights` dictionary of `build()` for the hips translation.
const HIPS_POSITION := "HipsPosition"


## Reads `VRMC_vrm_animation.humanoid.humanBones` from a .glb:
## Godot bone name (e.g. "LeftUpperArm") -> glTF node name.
static func read_humanoid_mapping(path: String) -> Dictionary:
	var file: FileAccess = FileAccess.open(path, FileAccess.READ)
	if file == null:
		return {}
	if file.get_32() != GLB_MAGIC:
		return {}
	file.get_32()  # version
	file.get_32()  # total length
	var chunk_length: int = file.get_32()
	if file.get_32() != JSON_CHUNK:
		return {}
	var parsed: Variant = JSON.parse_string(file.get_buffer(chunk_length).get_string_from_utf8())
	if typeof(parsed) != TYPE_DICTIONARY:
		return {}
	var gltf: Dictionary = parsed
	var nodes: Array = gltf.get("nodes", [])
	var bones: Dictionary = gltf.get("extensions", {}).get("VRMC_vrm_animation", {}).get("humanoid", {}).get("humanBones", {})
	var mapping: Dictionary = {}
	for human: String in bones.keys():
		var index: int = int((bones[human] as Dictionary).get("node", -1))
		if index < 0 or index >= nodes.size():
			continue
		var node_name: String = str((nodes[index] as Dictionary).get("name", "node_%d" % index))
		# VRM humanoid names are camelCase; Godot's profile uses PascalCase.
		mapping[human.substr(0, 1).to_upper() + human.substr(1)] = node_name
	return mapping


## The scene of an imported clip, or of a file outside the project.
static func _open(path: String) -> Node:
	if path.begins_with("res://"):
		var packed: PackedScene = load(path) as PackedScene
		return packed.instantiate() if packed != null else null
	var bytes: PackedByteArray = FileAccess.get_file_as_bytes(path)
	var document := GLTFDocument.new()
	var state := GLTFState.new()
	if bytes.is_empty() or document.append_from_buffer(bytes, "", state) != OK:
		return null
	return document.generate_scene(state)


## Builds an Animation whose tracks drive `skeleton` bones, with paths
## relative to `player_root` (the AnimationPlayer's root node).
## Returns null if the clip cannot be read.
##
## `weights` scales the motion per bone (bone name -> 0..1, default 1):
## 0 keeps the bone at its rest pose, 1 plays the clip fully. `HIPS_POSITION`
## scales the vertical hips motion. Used to calm down parts of a clip, e.g.
## the wide-legged stance of a game idle.
static func build(path: String, skeleton: Skeleton3D, player_root: Node, weights: Dictionary = {}) -> Animation:
	var mapping: Dictionary = read_humanoid_mapping(path)
	var scene: Node = _open(path) if not mapping.is_empty() else null
	if scene == null:
		push_warning("VrmaClip: %s has no VRMC_vrm_animation humanoid data" % path)
		return null
	var players: Array[Node] = scene.find_children("*", "AnimationPlayer", true, false)
	if players.is_empty():
		scene.free()
		return null
	var src_player: AnimationPlayer = players[0] as AnimationPlayer
	var src_anim: Animation = src_player.get_animation(src_player.get_animation_list()[0])
	var src_root: Node = src_player.get_node(src_player.root_node)

	var out := Animation.new()
	out.length = src_anim.length
	out.loop_mode = Animation.LOOP_LINEAR
	var skel_path: String = str(player_root.get_path_to(skeleton))

	# Source rest data per mapped node (world rotations from the node chain).
	var src_nodes: Dictionary = {}  # node name -> Node3D
	for n: Node in scene.find_children("*", "Node3D", true, false):
		src_nodes[n.name] = n

	var hips_scale: float = 1.0
	var src_hips: Node3D = src_nodes.get(mapping.get("Hips", ""), null)
	var tgt_hips: int = skeleton.find_bone(&"Hips")
	if src_hips != null and tgt_hips >= 0:
		var src_h: float = _rest_world(src_hips).origin.y
		var tgt_h: float = skeleton.get_bone_global_rest(tgt_hips).origin.y
		if src_h > 0.01:
			hips_scale = tgt_h / src_h

	var rotated: Dictionary = {}  # bone names that got a rotation track
	var hips_moved: bool = false
	for t: int in src_anim.get_track_count():
		var track_path: NodePath = src_anim.track_get_path(t)
		var node: Node3D = src_root.get_node_or_null(NodePath(track_path.get_concatenated_names())) as Node3D
		if node == null:
			continue
		var bone_name: String = _bone_for(mapping, String(node.name))
		if bone_name == "":
			continue
		var bone: int = skeleton.find_bone(bone_name)
		if bone < 0:
			continue
		match src_anim.track_get_type(t):
			Animation.TYPE_ROTATION_3D:
				_retarget_rotation(src_anim, t, node, skeleton, bone, out, skel_path,
					float(weights.get(bone_name, 1.0)))
				rotated[bone_name] = true
			Animation.TYPE_POSITION_3D:
				if bone_name == "Hips":
					_retarget_hips_position(src_anim, t, node, skeleton, bone, out, skel_path,
						hips_scale, float(weights.get(HIPS_POSITION, 1.0)))
					hips_moved = true
			_:
				pass
	scene.free()
	# Every humanoid bone gets a track: bones a clip does not animate would
	# otherwise keep the pose of the previously played clip after a cross-fade.
	for bone_name: String in mapping.keys():
		var bone: int = skeleton.find_bone(bone_name)
		if bone >= 0 and not rotated.has(bone_name):
			var track: int = out.add_track(Animation.TYPE_ROTATION_3D)
			out.track_set_path(track, NodePath("%s:%s" % [skel_path, bone_name]))
			out.rotation_track_insert_key(track, 0.0, skeleton.get_bone_rest(bone).basis.get_rotation_quaternion())
	if not hips_moved and tgt_hips >= 0:
		var track: int = out.add_track(Animation.TYPE_POSITION_3D)
		out.track_set_path(track, NodePath("%s:Hips" % skel_path))
		out.position_track_insert_key(track, 0.0, skeleton.get_bone_rest(tgt_hips).origin / _motion_scale(skeleton))
	return out


## Godot multiplies position tracks by Skeleton3D.motion_scale (godot-vrm sets
## it to the hips height), so absolute positions must be divided by it.
static func _motion_scale(skeleton: Skeleton3D) -> float:
	return skeleton.motion_scale if skeleton.motion_scale > 0.0001 else 1.0


static func _bone_for(mapping: Dictionary, node_name: String) -> String:
	for bone: String in mapping.keys():
		if mapping[bone] == node_name:
			return bone
	return ""


## World rest transform of a source node, from local transforms up the chain
## (works without the scene being in the tree).
static func _rest_world(node: Node3D) -> Transform3D:
	var xf: Transform3D = node.transform
	var parent: Node = node.get_parent()
	while parent is Node3D:
		xf = (parent as Node3D).transform * xf
		parent = parent.get_parent()
	return xf


static func _parent_rest_world(node: Node3D) -> Transform3D:
	var parent: Node = node.get_parent()
	return _rest_world(parent as Node3D) if parent is Node3D else Transform3D.IDENTITY


static func _retarget_rotation(src: Animation, t: int, node: Node3D, skeleton: Skeleton3D, bone: int, out: Animation, skel_path: String, weight: float) -> void:
	var rest_local: Quaternion = skeleton.get_bone_rest(bone).basis.get_rotation_quaternion()
	var w: float = clampf(weight, 0.0, 1.0)
	var src_rest: Quaternion = _rest_world(node).basis.get_rotation_quaternion()
	var src_parent: Quaternion = _parent_rest_world(node).basis.get_rotation_quaternion()
	var tgt_rest: Quaternion = skeleton.get_bone_global_rest(bone).basis.get_rotation_quaternion()
	var parent_bone: int = skeleton.get_bone_parent(bone)
	var tgt_parent: Quaternion = Quaternion.IDENTITY
	if parent_bone >= 0:
		tgt_parent = skeleton.get_bone_global_rest(parent_bone).basis.get_rotation_quaternion()
	var track: int = out.add_track(Animation.TYPE_ROTATION_3D)
	out.track_set_path(track, NodePath("%s:%s" % [skel_path, skeleton.get_bone_name(bone)]))
	out.track_set_interpolation_type(track, Animation.INTERPOLATION_LINEAR)
	for k: int in src.track_get_key_count(t):
		var q: Quaternion = src.track_get_key_value(t, k)
		var delta: Quaternion = src_parent * q * src_rest.inverse()
		var local: Quaternion = (tgt_parent.inverse() * delta * tgt_rest).normalized()
		if w < 1.0:
			local = rest_local.slerp(local, w)
		out.rotation_track_insert_key(track, src.track_get_key_time(t, k), local)


static func _retarget_hips_position(src: Animation, t: int, node: Node3D, skeleton: Skeleton3D, bone: int, out: Animation, skel_path: String, scale: float, weight: float) -> void:
	var w: float = clampf(weight, 0.0, 1.0)
	var src_rest_local: Vector3 = node.transform.origin
	var src_parent_basis: Basis = _parent_rest_world(node).basis
	var tgt_rest: Vector3 = skeleton.get_bone_rest(bone).origin
	var parent_bone: int = skeleton.get_bone_parent(bone)
	var tgt_parent_inv := Basis.IDENTITY
	if parent_bone >= 0:
		tgt_parent_inv = skeleton.get_bone_global_rest(parent_bone).basis.inverse()
	var track: int = out.add_track(Animation.TYPE_POSITION_3D)
	out.track_set_path(track, NodePath("%s:%s" % [skel_path, skeleton.get_bone_name(bone)]))
	for k: int in src.track_get_key_count(t):
		var p: Vector3 = src.track_get_key_value(t, k)
		# Offset from rest in world units (handles scaled/rotated armatures).
		var world_delta: Vector3 = src_parent_basis * (p - src_rest_local)
		# Keep only vertical motion (bob, crouch); drop root motion in X/Z.
		var lift := Vector3(0.0, world_delta.y * scale * w, 0.0)
		out.position_track_insert_key(track, src.track_get_key_time(t, k),
			(tgt_rest + tgt_parent_inv * lift) / _motion_scale(skeleton))
