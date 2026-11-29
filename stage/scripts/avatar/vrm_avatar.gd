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
	&"strain": ["strain", "Fcl_EYE_Close", "Fcl_MTH_I"],
	&"focused": ["focused", "Fcl_BRW_Angry"],
	&"aa": ["aa", "A", "Fcl_MTH_A"],
	&"ih": ["ih", "I", "Fcl_MTH_I"],
	&"ou": ["ou", "U", "Fcl_MTH_U"],
	&"ee": ["ee", "E", "Fcl_MTH_E"],
	&"oh": ["oh", "O", "Fcl_MTH_O"],
}
const VISEMES: Array[StringName] = [&"aa", &"ih", &"ou", &"ee", &"oh"]

## Overrides for DEFAULT_EXPRESSION_MAP (protocol name -> Array[String]).
@export var expression_map: Dictionary = {}
## Model height in meters (measured from the skeleton if 0).
@export var height_override: float = 0.0
## Direction the model faces at rotation 0 (godot-vrm: +Z).
@export var model_forward: Vector3 = Vector3(0, 0, 1)

var skeleton: Skeleton3D
var ik: HumanoidIkModifier
var _model: Node3D
## protocol name -> Array of [MeshInstance3D, blend shape index]
var _bindings: Dictionary = {}
var _height: float = 1.6
var _facing: float = 0.0
var _lean: float = 0.0


## Wraps an instantiated model scene (from `load("res://avatars/x.vrm")`).
func setup(model: Node3D) -> void:
	_model = model
	add_child(model)
	skeleton = _find_skeleton(model)
	if skeleton == null:
		push_error("VrmAvatar: model has no Skeleton3D")
		return
	_height = height_override if height_override > 0.0 else _measure_height()
	ik = HumanoidIkModifier.new()
	ik.model_forward = model_forward
	skeleton.add_child(ik)
	_bind_blend_shapes()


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


func _bind_blend_shapes() -> void:
	var meshes: Array[MeshInstance3D] = []
	_collect_meshes(_model, meshes)
	var names: Array = DEFAULT_EXPRESSION_MAP.keys()
	for key: Variant in expression_map.keys():
		if not names.has(key):
			names.append(key)
	for expr: Variant in names:
		var candidates: Array = expression_map.get(expr, DEFAULT_EXPRESSION_MAP.get(expr, []))
		var bound: Array = []
		for mesh: MeshInstance3D in meshes:
			for candidate: Variant in candidates:
				var idx: int = mesh.find_blend_shape_by_name(StringName(str(candidate)))
				if idx >= 0:
					bound.append([mesh, idx])
					break
		_bindings[StringName(str(expr))] = bound


func _collect_meshes(node: Node, out: Array[MeshInstance3D]) -> void:
	if node is MeshInstance3D:
		out.append(node as MeshInstance3D)
	for child: Node in node.get_children():
		_collect_meshes(child, out)


func _apply_blend(expression: StringName, weight: float) -> void:
	for pair: Array in _bindings.get(expression, []):
		var mesh: MeshInstance3D = pair[0]
		mesh.set_blend_shape_value(int(pair[1]), clampf(weight, 0.0, 1.0))


func get_height() -> float:
	return _height


func set_facing(direction: float) -> void:
	_facing = clampf(direction, -1.0, 1.0)


func set_expression_weight(expression: StringName, weight: float) -> void:
	_apply_blend(expression, weight)


func set_viseme(viseme: StringName, weight: float) -> void:
	for v: StringName in VISEMES:
		_apply_blend(v, weight if v == viseme else 0.0)


func set_look_target(world_target: Vector3, weight: float) -> void:
	if ik != null:
		ik.look_target = world_target
		ik.look_weight = weight


func set_hand_targets(left: Transform3D, right: Transform3D, weight: float) -> void:
	if ik != null:
		ik.left_hand_target = left.origin
		ik.right_hand_target = right.origin
		ik.hand_weight = weight


func set_effort_pose(lean: float, strain: float) -> void:
	_lean = lean
	if ik != null:
		ik.spine_lean = lean * (0.5 + 0.5 * strain)


func set_body_state(_state: StringName) -> void:
	# Hook for AnimationTree state machines (idle/walk/float/strain).
	pass


func _process(delta: float) -> void:
	if _model != null:
		_model.rotation.y = lerp_angle(_model.rotation.y, _facing * PI * 0.5, minf(delta * 8.0, 1.0))
