class_name VrmAvatar
extends AvatarRig
## Adapter for humanoid glTF/VRM models.
##
## * VRM: import via the `godot-vrm` addon (V-Sekai). It retargets bones to
##   Godot's SkeletonProfileHumanoid names and adds spring bones (hair,
##   clothes) and MToon materials automatically.
## * Realistic PBR glTF: same adapter, provided the skeleton uses humanoid
##   bone names (retarget on import) and `expression_map` points to the
##   model's blend shapes (e.g. ARKit names).
##
## Expressions/visemes are resolved through `expression_map`
## (protocol name -> Array of blend shape names). Unknown names fall back to
## the VRM 1.0 / VRM 0.x defaults below.

## VRM 1.0 preset names and common VRM 0.x / VRoid fallbacks.
const DEFAULT_EXPRESSION_MAP := {
	&"happy": ["happy", "Joy", "Fcl_ALL_Joy"],
	&"angry": ["angry", "Angry", "Fcl_ALL_Angry"],
	&"sad": ["sad", "Sorrow", "Fcl_ALL_Sorrow"],
	&"relaxed": ["relaxed", "Fun", "Fcl_ALL_Fun"],
	&"surprised": ["surprised", "Surprised", "Fcl_ALL_Surprised"],
	&"blink": ["blink", "Blink", "Fcl_EYE_Close"],
	&"strain": ["strain"],
	&"focused": ["focused"],
	&"aa": ["aa", "A", "Fcl_MTH_A"],
	&"ih": ["ih", "I", "Fcl_MTH_I"],
	&"ou": ["ou", "U", "Fcl_MTH_U"],
	&"ee": ["ee", "E", "Fcl_MTH_E"],
	&"oh": ["oh", "O", "Fcl_MTH_O"],
}
## The same from the 52 face shapes of ARKit, which realistic models have:
## protocol name -> {shape: weight}. "L|R" stands for both sides.
const ARKIT_MAP := {
	&"happy": {"mouthSmileL|R": 0.8, "cheekSquintL|R": 0.5, "eyeSquintL|R": 0.3},
	&"angry": {"browDownL|R": 0.9, "noseSneerL|R": 0.5, "eyeSquintL|R": 0.3, "mouthFrownL|R": 0.4},
	&"sad": {"browInnerUp": 0.9, "mouthFrownL|R": 0.7, "mouthShrugLower": 0.3},
	&"relaxed": {"mouthSmileL|R": 0.35, "eyeBlinkL|R": 0.25},
	&"surprised": {"browInnerUp": 0.7, "browOuterUpL|R": 0.8, "eyeWideL|R": 0.7, "jawOpen": 0.3},
	&"blink": {"eyeBlinkL|R": 1.0},
	&"strain": {"browDownL|R": 0.8, "eyeSquintL|R": 0.9, "noseSneerL|R": 0.5, "mouthStretchL|R": 0.6},
	&"focused": {"browDownL|R": 0.45, "eyeSquintL|R": 0.4},
	&"aa": {"jawOpen": 0.6},
	&"ih": {"jawOpen": 0.2, "mouthStretchL|R": 0.4, "mouthSmileL|R": 0.2},
	&"ou": {"mouthPucker": 0.8, "jawOpen": 0.15},
	&"ee": {"jawOpen": 0.25, "mouthSmileL|R": 0.45},
	&"oh": {"mouthFunnel": 0.7, "jawOpen": 0.35},
}
const VISEMES: Array[StringName] = [&"aa", &"ih", &"ou", &"ee", &"oh"]
## Custom protocol expressions most models lack, built from standard ones:
## protocol name -> Array of [standard expression, weight scale].
const COMPOSITES := {
	# Gritted teeth, squinted eyes, frown.
	&"strain": [[&"angry", 0.6], [&"blink", 0.4], [&"ih", 0.45]],
	# Concentrated look: slight frown and narrowed eyes.
	&"focused": [[&"angry", 0.3], [&"blink", 0.2]],
}

## Overrides for DEFAULT_EXPRESSION_MAP (protocol name -> Array[String]).
@export var expression_map: Dictionary = {}
## Model height in meters (measured from the skeleton if 0).
@export var height_override: float = 0.0
## Direction the model faces at rotation 0 (godot-vrm: +Z).
@export var model_forward: Vector3 = Vector3(0, 0, 1)
## Body motion role -> VRMA clip. Roles: the AvatarRig states, talk, dance.
@export var motion_clips: Dictionary = DEFAULT_MOTION_CLIPS
## Cross-fade between body motions in seconds.
@export var motion_blend_time: float = 0.35

const MOTION_DIR := "res://animations/quaternius-ual/"
const DEFAULT_MOTION_CLIPS := {
	&"idle": MOTION_DIR + "ual_idle.vrma",
	&"walk": MOTION_DIR + "ual_walk.vrma",
	&"talk": MOTION_DIR + "ual_talk.vrma",
	# Floating and straining reuse idle: the IK owns the arms while pushing.
	&"float": MOTION_DIR + "ual_idle.vrma",
	&"strain": MOTION_DIR + "ual_idle.vrma",
	&"held": MOTION_DIR + "ual_fall.vrma",
	&"fall": MOTION_DIR + "ual_fall.vrma",
	&"land": MOTION_DIR + "ual_land.vrma",
	&"dance": MOTION_DIR + "ual_dance.vrma",
	# Small steps on the spot while it turns around.
	&"step": MOTION_DIR + "ual_walk.vrma",
	&"jump": MOTION_DIR + "ual_jump.vrma",
	&"sit": MOTION_DIR + "ual_sit.vrma",
}
## Roles that play once and hold their last pose.
const ONE_SHOT_ROLES: Array[StringName] = [&"land", &"jump"]
## From the hips down to the seat (share of the body height).
const SEAT_BELOW_HIPS := 0.05
## States with the feet on the ground.
const GROUNDED_STATES: Array[StringName] = [STATE_IDLE, STATE_WALK, STATE_STRAIN]
## The walk clip is never played slower or faster than this.
const WALK_TEMPO := Vector2(0.6, 2.2)
## Height the body hangs from while carried (share of the body height).
const GRIP_HEIGHT := 0.85
## Roles played with the CALM profile (see `_calm_weights`). The UAL idle is a
## wide-legged, fists-clenched game stance; for a desktop companion the legs
## and hips stay close to a relaxed standing pose and the hands half open.
## `strain` keeps the full clip: its lunge reads well while pushing.
@export var calm_roles: Array[StringName] = [&"idle", &"talk", &"float"]
## How much of the clip the legs keep in calm roles (0 = straight standing).
@export_range(0.0, 1.0) var calm_leg_weight: float = 0.15
## How much of the finger curl the hands keep in calm roles.
@export_range(0.0, 1.0) var calm_finger_weight: float = 0.35
## The same for the legs while stepping on the spot.
const STEP_LEG_WEIGHT := 0.5

const LEG_BONES: Array[StringName] = [
	&"LeftUpperLeg", &"LeftLowerLeg", &"LeftFoot", &"LeftToes",
	&"RightUpperLeg", &"RightLowerLeg", &"RightFoot", &"RightToes",
]
const FINGER_MARKERS: Array[String] = ["Thumb", "Index", "Middle", "Ring", "Little"]

var skeleton: Skeleton3D
## Plays retargeted VRMA body clips (library "body").
var body_player: AnimationPlayer
var _body_state: StringName = STATE_IDLE
var _talking: bool = false
var _gesture: StringName = &""
var ik: HumanoidIkModifier
var _model: Node3D
## Pivot at the grip point; the model hangs below it.
var _hanger: Node3D
var _swing: float = 0.0
## protocol name -> Array of [MeshInstance3D, blend shape index, weight scale]
var _bindings: Dictionary = {}
var _blossom: BoneAttachment3D
## Key of `Blossom.COLORS`; empty without one.
var _blossom_color: String = ""
var _shape: BodyShape
## Dances added later, and the current one (roles in the "body" library).
var _dances: Array[StringName] = []
var _dance: StringName = &"dance"
## protocol name -> requested weight 0..1 (expressions and visemes)
var _weights: Dictionary = {}
var _weights_dirty: bool = false
## Where each binding came from (for diagnostics): protocol name -> String
var binding_sources: Dictionary = {}
var _height: float = 1.6
var _facing: float = 0.0
var _lean: float = 0.0
var _posture := MoodPosture.new()
var _seat_height: float = 0.0
## 0 = not measured yet; that only works inside the scene tree.
var _clip_walk_speed: float = 0.0
var _walk_speed: float = 1.0


## Wraps an instantiated model scene (from `load("res://avatars/x.vrm")`).
func setup(model: Node3D) -> void:
	_model = model
	_hanger = Node3D.new()
	_hanger.name = "Hanger"
	add_child(_hanger)
	_hanger.add_child(model)
	skeleton = _find_skeleton(model)
	if skeleton == null:
		push_error("VrmAvatar: model has no Skeleton3D")
		return
	_height = height_override if height_override > 0.0 else _measure_height()
	_hanger.position.y = _height * GRIP_HEIGHT
	model.position.y -= _height * GRIP_HEIGHT
	ik = HumanoidIkModifier.new()
	ik.model_forward = model_forward
	ik.body_height = _measure_height()
	ik.posture = _posture
	if RagdollPose.is_supported(skeleton):
		ik.rest_points = RagdollPose.points(skeleton, true, ik.body_height)
	skeleton.add_child(ik)
	_bind_blend_shapes()
	var meshes: Array[MeshInstance3D] = []
	_collect_meshes(_model, meshes)
	_shape = BodyShape.new(skeleton, meshes)
	_setup_body_motions()


## Retargets the configured VRMA clips onto this skeleton once at load time.
func _setup_body_motions() -> void:
	body_player = AnimationPlayer.new()
	body_player.name = "BodyMotions"
	add_child(body_player)
	var library := AnimationLibrary.new()
	var calm: Dictionary = _calm_weights(calm_leg_weight)
	var built: Dictionary = {}  # "path|weights" -> Animation (shared by roles)
	for role: Variant in motion_clips.keys():
		var path: String = str(motion_clips[role])
		var is_calm: bool = calm_roles.has(StringName(str(role)))
		var weights: Dictionary = calm if is_calm else {}
		if role == &"step":
			weights = _calm_weights(STEP_LEG_WEIGHT)
		var cache_key: String = "%s|%s" % [path, weights.hash()]
		if not built.has(cache_key):
			if not FileAccess.file_exists(path):
				push_warning("VrmAvatar: motion clip missing: %s" % path)
				continue
			built[cache_key] = VrmaClip.build(path, skeleton, body_player.get_node(body_player.root_node), weights)
		var anim: Animation = built[cache_key]
		if anim != null:
			if ONE_SHOT_ROLES.has(StringName(str(role))):
				anim.loop_mode = Animation.LOOP_NONE
			library.add_animation(StringName(str(role)), anim)
	body_player.add_animation_library(&"body", library)
	_seat_height = _measure_seat()
	_play_body_motion()


## Speed the walk clip is made for with these legs (m/s): how fast the foot on
## the ground moves backwards.
func _measure_walk() -> float:
	const SAMPLES := 48
	if not body_player.has_animation(&"body/walk"):
		return 1.0
	var clip: Animation = body_player.get_animation(&"body/walk")
	var feet: Array[int] = [skeleton.find_bone(&"LeftFoot"), skeleton.find_bone(&"RightFoot")]
	if feet[0] < 0 or feet[1] < 0:
		return 1.0
	var last: Array[Vector3] = []
	var speeds := PackedFloat32Array()
	for i: int in SAMPLES + 1:
		_pose_from(clip, clip.length * i / SAMPLES)
		var now: Array[Vector3] = [skeleton.get_bone_global_pose(feet[0]).origin, skeleton.get_bone_global_pose(feet[1]).origin]
		if i > 0:
			var lower: int = 0 if now[0].y < now[1].y else 1
			speeds.append((last[lower] - now[lower]).dot(model_forward) * SAMPLES / clip.length)
		last = now
	skeleton.reset_bone_poses()
	speeds.sort()
	return maxf(speeds[SAMPLES / 2], 0.1)


## Puts the skeleton into the pose of `clip` at `time`.
func _pose_from(clip: Animation, time: float) -> void:
	for track: int in clip.get_track_count():
		var bone: int = skeleton.find_bone(clip.track_get_path(track).get_concatenated_subnames())
		if bone < 0:
			continue
		match clip.track_get_type(track):
			Animation.TYPE_ROTATION_3D:
				skeleton.set_bone_pose_rotation(bone, clip.rotation_track_interpolate(track, time))
			Animation.TYPE_POSITION_3D:
				skeleton.set_bone_pose_position(bone, clip.position_track_interpolate(track, time) * skeleton.motion_scale)


## Height of the seat in the sitting clip: just below the hips.
func _measure_seat() -> float:
	var hips: int = skeleton.find_bone(&"Hips")
	if hips < 0 or not body_player.has_animation(&"body/sit"):
		return _height * 0.28
	var clip: Animation = body_player.get_animation(&"body/sit")
	var at: Vector3 = skeleton.get_bone_rest(hips).origin
	for track: int in clip.get_track_count():
		if clip.track_get_type(track) == Animation.TYPE_POSITION_3D:
			at = clip.position_track_interpolate(track, 0.0) * skeleton.motion_scale
	var parent: int = skeleton.get_bone_parent(hips)
	if parent >= 0:
		at = skeleton.get_bone_global_rest(parent) * at
	return maxf(at.y - _height * SEAT_BELOW_HIPS, 0.0)


## Per-bone weights for calm roles: legs nearly straight, hips height and tilt
## mostly at rest, fingers half open; arms, spine and head play fully.
func _calm_weights(legs: float) -> Dictionary:
	var weights: Dictionary = {
		&"Hips": 0.3,
		VrmaClip.HIPS_POSITION: legs,
	}
	for bone: StringName in LEG_BONES:
		weights[String(bone)] = legs
	for i: int in skeleton.get_bone_count():
		var bone_name: String = skeleton.get_bone_name(i)
		for marker: String in FINGER_MARKERS:
			if bone_name.contains(marker):
				weights[bone_name] = calm_finger_weight
				break
	# Typed StringName keys and String keys must both resolve in VrmaClip.
	var normalized: Dictionary = {}
	for key: Variant in weights.keys():
		normalized[str(key)] = weights[key]
	return normalized


func set_blossom(color: String) -> void:
	if color == _blossom_color or skeleton == null:
		return
	_blossom_color = color
	if _blossom != null:
		_blossom.queue_free()
		_blossom = null
	if color != "":
		var meshes: Array[MeshInstance3D] = []
		for node: Node in _model.find_children("*", "MeshInstance3D", true, false):
			meshes.append(node as MeshInstance3D)
		_blossom = Blossom.wear(skeleton, meshes, model_forward, _measure_height(), color)


func add_dances(files: PackedStringArray) -> void:
	if body_player == null or not body_player.has_animation_library(&"body"):
		return
	var library: AnimationLibrary = body_player.get_animation_library(&"body")
	for file: String in files:
		var role := StringName("dance_" + file.get_file().get_basename().validate_node_name())
		if library.has_animation(role):
			continue
		var clip: Animation = VrmaClip.build(file, skeleton, body_player.get_node(body_player.root_node))
		if clip != null:
			library.add_animation(role, clip)
			_dances.append(role)


func choose_dance() -> float:
	if _dances.is_empty():
		return 0.0
	# Not the same twice in a row.
	var others: Array[StringName] = _dances.filter(func(d: StringName) -> bool: return d != _dance)
	_dance = others.pick_random() if not others.is_empty() else _dances[0]
	return body_player.get_animation(StringName("body/" + _dance)).length


## Names of the body motions that were built (diagnostics).
func body_motions() -> PackedStringArray:
	if body_player == null or not body_player.has_animation_library(&"body"):
		return PackedStringArray()
	var names := PackedStringArray()
	for n: StringName in body_player.get_animation_library(&"body").get_animation_list():
		names.append(String(n))
	return names


func _play_body_motion() -> void:
	if body_player == null:
		return
	var role: StringName = _body_state
	if _body_state == STATE_IDLE:
		if _gesture == &"dance":
			role = _dance
		elif _gesture == &"turn_around":
			role = &"step"
		elif _talking:
			role = &"talk"
	var anim_name := StringName("body/" + String(role))
	if not body_player.has_animation(anim_name):
		anim_name = &"body/idle"
		if not body_player.has_animation(anim_name):
			return
	if body_player.current_animation != String(anim_name):
		body_player.play(anim_name, motion_blend_time)


func _find_skeleton(node: Node) -> Skeleton3D:
	if node is Skeleton3D:
		return node as Skeleton3D
	for child: Node in node.get_children():
		var found: Skeleton3D = _find_skeleton(child)
		if found != null:
			return found
	return null


func _measure_height() -> float:
	var head: int = skeleton.find_bone("Head")
	if head < 0:
		return 1.6
	# Head bone sits ~88% up the body.
	return skeleton.get_bone_global_rest(head).origin.y / 0.88


## Resolution order per expression:
## 1. explicit `expression_map` override (blend shape names),
## 2. the VRM expression animation godot-vrm generates (spec-correct for
##    VRM 0.x and 1.0, including per-shape weights),
## 3. blend shape names from DEFAULT_EXPRESSION_MAP,
## 4. the face shapes of ARKit (ARKIT_MAP),
## 5. COMPOSITES built from already bound expressions (strain, focused).
func _bind_blend_shapes() -> void:
	var meshes: Array[MeshInstance3D] = []
	_collect_meshes(_model, meshes)
	var anim: AnimationPlayer = _find_animation_player(_model)
	var names: Array = DEFAULT_EXPRESSION_MAP.keys()
	for key: Variant in expression_map.keys():
		if not names.has(key):
			names.append(key)
	for expr: Variant in names:
		var key := StringName(str(expr))
		var bound: Array = []
		var source: String = "none"
		if expression_map.has(expr):
			bound = _bind_by_name(meshes, expression_map[expr])
			source = "override"
		if bound.is_empty() and anim != null and anim.has_animation(key):
			bound = _bind_from_animation(anim, anim.get_animation(key))
			source = "vrm-animation"
		if bound.is_empty():
			bound = _bind_by_name(meshes, DEFAULT_EXPRESSION_MAP.get(expr, []))
			source = "blend-shape-name"
		if bound.is_empty():
			bound = _bind_arkit(meshes, ARKIT_MAP.get(expr, {}))
			source = "arkit"
		_bindings[key] = bound
		binding_sources[key] = source if not bound.is_empty() else "none"
	for key: StringName in COMPOSITES.keys():
		if not (_bindings.get(key, []) as Array).is_empty():
			continue
		var combined: Array = []
		for part: Array in COMPOSITES[key]:
			for binding: Array in _bindings.get(part[0], []):
				combined.append([binding[0], binding[1], float(binding[2]) * float(part[1])])
		_bindings[key] = combined
		binding_sources[key] = "composite" if not combined.is_empty() else "none"


func _bind_by_name(meshes: Array[MeshInstance3D], candidates: Array) -> Array:
	var bound: Array = []
	for mesh: MeshInstance3D in meshes:
		for candidate: Variant in candidates:
			var idx: int = mesh.find_blend_shape_by_name(StringName(str(candidate)))
			if idx >= 0:
				bound.append([mesh, idx, 1.0])
				break
	return bound


## Shapes are called `mouthSmileLeft`, `mouthSmile_L` or `MouthSmileLeft`,
## depending on where the model comes from.
static func _bind_arkit(meshes: Array[MeshInstance3D], shapes: Dictionary) -> Array:
	var bound: Array = []
	if shapes.is_empty():
		return bound
	var wanted: Dictionary = {}
	for shape: String in shapes:
		if shape.ends_with("L|R"):
			for side: String in ["left", "right"]:
				wanted[shape.trim_suffix("L|R").to_lower() + side] = shapes[shape]
		else:
			wanted[shape.to_lower()] = shapes[shape]
	for instance: MeshInstance3D in meshes:
		var mesh := instance.mesh as ArrayMesh
		if mesh == null:
			continue
		for idx: int in mesh.get_blend_shape_count():
			var shape: String = str(mesh.get_blend_shape_name(idx))
			if shape.ends_with("_L"):
				shape = shape.trim_suffix("_L") + "Left"
			elif shape.ends_with("_R"):
				shape = shape.trim_suffix("_R") + "Right"
			shape = shape.to_lower()
			if wanted.has(shape):
				bound.append([instance, idx, wanted[shape]])
	return bound


## Extracts blend shape targets from a godot-vrm expression animation.
func _bind_from_animation(player: AnimationPlayer, animation: Animation) -> Array:
	var bound: Array = []
	var base: Node = player.get_node_or_null(player.root_node)
	if base == null:
		return bound
	for track: int in animation.get_track_count():
		var path: NodePath = animation.track_get_path(track)
		var shape: String = path.get_concatenated_subnames()
		match animation.track_get_type(track):
			Animation.TYPE_BLEND_SHAPE:
				pass
			Animation.TYPE_VALUE:
				if not shape.begins_with("blend_shapes/"):
					continue
				shape = shape.trim_prefix("blend_shapes/")
			_:
				continue  # material/UV expression binds are not supported yet
		var mesh := base.get_node_or_null(NodePath(path.get_concatenated_names())) as MeshInstance3D
		if mesh == null:
			continue
		var idx: int = mesh.find_blend_shape_by_name(StringName(shape))
		if idx < 0:
			continue
		var target: float = 0.0
		for k: int in animation.track_get_key_count(track):
			target = maxf(target, float(animation.track_get_key_value(track, k)))
		if target > 0.0:
			bound.append([mesh, idx, target])
	return bound


func _find_animation_player(node: Node) -> AnimationPlayer:
	if node is AnimationPlayer:
		return node as AnimationPlayer
	for child: Node in node.get_children():
		var found: AnimationPlayer = _find_animation_player(child)
		if found != null:
			return found
	return null


func _collect_meshes(node: Node, out: Array[MeshInstance3D]) -> void:
	if node is MeshInstance3D:
		out.append(node as MeshInstance3D)
	for child: Node in node.get_children():
		_collect_meshes(child, out)


## Number of blend-shape targets bound for a protocol expression/viseme.
func bound_count(expression: StringName) -> int:
	return (_bindings.get(expression, []) as Array).size()


func _set_weight(expression: StringName, weight: float) -> void:
	var w: float = clampf(weight, 0.0, 1.0)
	if not is_equal_approx(float(_weights.get(expression, 0.0)), w):
		_weights[expression] = w
		_weights_dirty = true


## Sums all active expressions per blend shape (overlapping expressions such
## as happy + blink add up instead of overwriting each other).
func _flush_blend_shapes() -> void:
	var totals: Dictionary = {}
	for expression: StringName in _bindings.keys():
		var weight: float = float(_weights.get(expression, 0.0))
		for binding: Array in _bindings[expression]:
			var mesh: MeshInstance3D = binding[0]
			var slot: String = "%d:%d" % [mesh.get_instance_id(), int(binding[1])]
			var entry: Array = totals.get(slot, [mesh, int(binding[1]), 0.0])
			entry[2] = float(entry[2]) + weight * float(binding[2])
			totals[slot] = entry
	for entry: Array in totals.values():
		var mesh: MeshInstance3D = entry[0]
		mesh.set_blend_shape_value(int(entry[1]), clampf(float(entry[2]), 0.0, 1.0))
	_weights_dirty = false


func get_height() -> float:
	return _height


func get_visible_aabb() -> AABB:
	var box: AABB = get_world_aabb()
	if ik == null or not ik.outline.has_volume():
		return box
	return box.merge((skeleton.global_transform * ik.outline).grow(_height * 0.09))


func get_shape() -> Array[PackedVector3Array]:
	var pieces: Array[PackedVector3Array] = []
	if _shape != null:
		pieces = _shape.pieces(skeleton.global_transform)
	return pieces if not pieces.is_empty() else super.get_shape()


func get_eye_position() -> Vector3:
	if ik == null or not ik.outline.has_volume():
		return super.get_eye_position()
	return skeleton.global_transform * ik.head_position + Vector3(0.0, _height * 0.04, 0.0)


func set_facing(direction: float) -> void:
	_facing = clampf(direction, -1.0, 1.0)


func set_expression_weight(expression: StringName, weight: float) -> void:
	_set_weight(expression, weight)


func set_viseme(viseme: StringName, weight: float) -> void:
	for v: StringName in VISEMES:
		_set_weight(v, weight if v == viseme else 0.0)


func set_look_target(world_target: Vector3, weight: float) -> void:
	if ik != null:
		ik.look_target = world_target
		ik.look_weight = weight


func set_hand_targets(left: Transform3D, right: Transform3D, weight: float) -> void:
	if ik != null:
		ik.left_hand_target = left.origin
		ik.right_hand_target = right.origin
		ik.hand_weight = weight


func set_sole_targets(left: Vector3, right: Vector3, weight: float) -> void:
	if ik != null:
		ik.left_sole_target = left
		ik.right_sole_target = right
		ik.sole_weight = weight


func set_crouch(amount: float) -> void:
	if ik != null:
		ik.crouch = amount


func set_effort_pose(lean: float, strain: float) -> void:
	_lean = lean
	if ik != null:
		ik.spine_lean = lean * (0.5 + 0.5 * strain)


func set_body_state(state: StringName) -> void:
	_body_state = state
	_play_body_motion()


func set_breath(breath: float) -> void:
	if ik != null:
		ik.breath = breath


func set_gesture(gesture: StringName, time: float) -> void:
	if ik != null:
		ik.gesture = gesture
		ik.gesture_time = time
	if gesture != _gesture:
		_gesture = gesture
		_play_body_motion()


func make_ragdoll(velocity: Vector3) -> Ragdoll:
	if ik == null or ik.rest_points.is_empty():
		return null
	var to_world: Transform3D = skeleton.global_transform
	var scale_up: float = to_world.basis.get_scale().y
	var now: PackedVector3Array = ik.points if not ik.points.is_empty() else ik.rest_points
	return Ragdoll.new(to_world * ik.rest_points, to_world * now, velocity, _height,
		RagdollPose.lengths(skeleton, &"LeftUpperArm", &"LeftLowerArm", &"LeftHand") * scale_up,
		RagdollPose.lengths(skeleton, &"LeftUpperLeg", &"LeftLowerLeg", &"LeftFoot") * scale_up)


func set_ragdoll(doll: Ragdoll, weight: float) -> void:
	if ik != null:
		ik.ragdoll = doll
		ik.ragdoll_weight = weight


func get_hips_height() -> float:
	if ik == null or ik.rest_points.is_empty():
		return super.get_hips_height()
	return ik.rest_points[Ragdoll.Joint.HIPS].y


func set_swing(angle: float) -> void:
	_swing = angle


func set_walk_speed(meters_per_s: float) -> void:
	_walk_speed = meters_per_s
	if _clip_walk_speed <= 0.0 and is_inside_tree():
		_clip_walk_speed = _measure_walk()


func set_mood_style(label: StringName, _energy: float) -> void:
	_posture.set_mood(label)


func get_seat_height() -> float:
	return _seat_height


func set_talking(talking: bool) -> void:
	_talking = talking
	_play_body_motion()


func _process(delta: float) -> void:
	if _weights_dirty:
		_flush_blend_shapes()
	_update_posture(delta)
	if _model != null:
		_hanger.rotation.z = _swing
		_model.rotation.y = _step_yaw(_facing, GesturePose.turn(_gesture, ik.gesture_time if ik != null else 0.0), delta)


func _update_posture(delta: float) -> void:
	if ik == null:
		return
	var idle: bool = _body_state == STATE_IDLE
	_posture.update(delta, idle and not _talking and _gesture == &"")
	var sits: bool = _body_state == STATE_SIT
	ik.dangle = move_toward(ik.dangle, 1.0 if sits else 0.0, delta * 2.0)
	ik.dangle_time += delta
	if body_player != null:
		var calm: bool = (idle and not _talking and _gesture != &"dance" and _gesture != &"turn_around") or sits
		var tempo: float = _posture.clip_speed if calm else 1.0
		if _body_state == STATE_WALK:
			tempo = clampf(_walk_speed / maxf(_clip_walk_speed, 0.1), WALK_TEMPO.x, WALK_TEMPO.y)
		body_player.speed_scale = tempo
	var on_ground: bool = GROUNDED_STATES.has(_body_state) and _gesture != &"dance"
	ik.grounded = move_toward(ik.grounded, 1.0 if on_ground else 0.0, delta * 4.0)
