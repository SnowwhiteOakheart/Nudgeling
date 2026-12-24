class_name PlaceholderAvatar
extends AvatarRig
## Procedural stand-in figure (no assets needed) so the full pipeline —
## IPC, look-at, expressions, lip-sync, window push IK — can be tested
## before a VRM model is installed.

const HEIGHT := 1.6
const LEG := 0.6
const TORSO_BOTTOM := 0.24

var _body: Node3D
var _legs: Array[MeshInstance3D] = []
var _torso: MeshInstance3D
var _head: Node3D
var _eyes: Array[MeshInstance3D] = []
var _mouth: MeshInstance3D
var _arms: Array[Node3D] = []      # shoulder pivots [left, right]
var _shoulders: Array[Vector3] = [] # local shoulder positions
var _skin: StandardMaterial3D
var _cloth: StandardMaterial3D

var _facing: float = 0.0
var _expr: Dictionary = {}
var _viseme_weight: float = 0.0
var _viseme_shape: StringName = &"sil"
var _look_target: Vector3 = Vector3.ZERO
var _look_weight: float = 0.0
var _hand_left: Transform3D
var _hand_right: Transform3D
var _hand_weight: float = 0.0
var _lean: float = 0.0
var _strain: float = 0.0
var _state: StringName = STATE_IDLE
var _energy: float = 0.6
var _time: float = 0.0
var _breath: float = 0.0
var _gesture: StringName = &""
var _gesture_time: float = 0.0
var _swing: float = 0.0
var _crouch: float = 0.0


func _ready() -> void:
	_skin = _material(Color(1.0, 0.86, 0.76))
	_cloth = _material(Color(0.35, 0.55, 0.95))
	_body = Node3D.new()
	add_child(_body)

	_torso = _capsule(0.22, 0.75, _cloth)
	_torso.position = Vector3(0, 0.62, 0)
	_body.add_child(_torso)

	for side: float in [-1.0, 1.0]:
		var leg: MeshInstance3D = _capsule(0.07, 0.6, _cloth)
		leg.position = Vector3(0.09 * side, LEG * 0.5, 0)
		_body.add_child(leg)
		_legs.append(leg)

	_head = Node3D.new()
	_head.position = Vector3(0, 1.32, 0)
	_body.add_child(_head)
	var skull := MeshInstance3D.new()
	var sphere := SphereMesh.new()
	sphere.radius = 0.2
	sphere.height = 0.4
	skull.mesh = sphere
	skull.material_override = _skin
	_head.add_child(skull)

	var eye_mat: StandardMaterial3D = _material(Color(0.1, 0.1, 0.15))
	for side: float in [-1.0, 1.0]:
		var eye := MeshInstance3D.new()
		var eye_mesh := SphereMesh.new()
		eye_mesh.radius = 0.03
		eye_mesh.height = 0.06
		eye.mesh = eye_mesh
		eye.material_override = eye_mat
		eye.position = Vector3(0.07 * side, 0.03, 0.18)
		_head.add_child(eye)
		_eyes.append(eye)

	_mouth = MeshInstance3D.new()
	var mouth_mesh := BoxMesh.new()
	mouth_mesh.size = Vector3(0.08, 0.02, 0.02)
	_mouth.mesh = mouth_mesh
	_mouth.material_override = _material(Color(0.6, 0.15, 0.2))
	_mouth.position = Vector3(0, -0.08, 0.185)
	_head.add_child(_mouth)

	for side: float in [-1.0, 1.0]:
		var shoulder := Vector3(0.27 * side, 1.08, 0)
		var pivot := Node3D.new()
		pivot.position = shoulder
		_body.add_child(pivot)
		var arm: MeshInstance3D = _capsule(0.05, 0.55, _skin)
		# Arm hangs along -Y from the pivot.
		arm.position = Vector3(0, -0.27, 0)
		pivot.add_child(arm)
		_arms.append(pivot)
		_shoulders.append(shoulder)


func _material(color: Color) -> StandardMaterial3D:
	var mat := StandardMaterial3D.new()
	mat.albedo_color = color
	mat.roughness = 0.8
	return mat


func _capsule(radius: float, height: float, mat: Material) -> MeshInstance3D:
	var mesh := CapsuleMesh.new()
	mesh.radius = radius
	mesh.height = height
	var inst := MeshInstance3D.new()
	inst.mesh = mesh
	inst.material_override = mat
	return inst


func get_height() -> float:
	return HEIGHT


func get_hand_height() -> float:
	return 1.0


func get_reach() -> float:
	return 0.42


func set_facing(direction: float) -> void:
	_facing = clampf(direction, -1.0, 1.0)


func set_expression_weight(expression: StringName, weight: float) -> void:
	_expr[expression] = weight


func set_viseme(viseme: StringName, weight: float) -> void:
	_viseme_shape = viseme
	_viseme_weight = weight


func set_look_target(world_target: Vector3, weight: float) -> void:
	_look_target = world_target
	_look_weight = weight


func set_hand_targets(left: Transform3D, right: Transform3D, weight: float) -> void:
	_hand_left = left
	_hand_right = right
	_hand_weight = weight


func set_crouch(amount: float) -> void:
	_crouch = amount


func set_effort_pose(lean: float, strain: float) -> void:
	_lean = lean
	_strain = strain


func set_body_state(state: StringName) -> void:
	_state = state


func set_mood_style(_label: StringName, energy: float) -> void:
	_energy = energy


func set_breath(breath: float) -> void:
	_breath = breath


func set_gesture(gesture: StringName, time: float) -> void:
	_gesture = gesture
	_gesture_time = time


func set_swing(angle: float) -> void:
	_swing = angle


func get_visible_aabb() -> AABB:
	var box: AABB = get_world_aabb()
	# Arms raised above the head and stretched to the sides.
	if _gesture == &"" and _hand_weight <= 0.0:
		return box
	box = box.grow(0.35)
	box.position.x -= 0.2
	box.size.x += 0.4
	return box


func _process(delta: float) -> void:
	_time += delta
	# Facing: rotate around Y (0 = towards camera).
	_body.rotation.y = _step_yaw(_facing, GesturePose.turn(_gesture, _gesture_time), delta)

	# Body motion per state.
	var bob: float = 0.0
	match _state:
		STATE_WALK:
			bob = absf(sin(_time * 9.0)) * 0.04
		STATE_FLOAT:
			bob = sin(_time * 2.0) * 0.05 + 0.05
		STATE_STRAIN:
			bob = sin(_time * 14.0) * 0.008 * _strain
		_:
			bob = _breath * 0.008
			if _gesture == &"dance":
				bob = absf(sin(_time * 6.0)) * 0.06
	# Shorter legs, so that the feet stay on the floor, until the torso touches it.
	var sunk: float = minf(_crouch * HumanoidIkModifier.CROUCH.x * HEIGHT, TORSO_BOTTOM)
	for leg: MeshInstance3D in _legs:
		leg.scale.y = (LEG - sunk) / LEG
		leg.position.y = (LEG + sunk) * 0.5
	bob -= sunk
	_body.rotation.z = _swing
	# Hangs from the head: the feet swing, the head stays.
	_body.position = Vector3(HEIGHT * sin(_swing), bob + HEIGHT * (1.0 - cos(_swing)), 0.0)
	# Lean into the push: rotate around the facing-local X axis.
	_body.rotation.x = lerpf(_body.rotation.x, _lean * 0.35 + GesturePose.spine_bend(_gesture, _gesture_time), minf(delta * 6.0, 1.0))

	_update_face()
	_update_head(delta)
	_update_arms(delta)


func _update_face() -> void:
	var happy: float = float(_expr.get(&"happy", 0.0))
	var strain: float = maxf(float(_expr.get(&"strain", 0.0)), _strain)
	var surprised: float = float(_expr.get(&"surprised", 0.0))
	var blink: float = float(_expr.get(&"blink", 0.0))
	var eye_y: float = clampf(1.0 - 0.7 * strain - 0.9 * blink + 0.4 * surprised - 0.3 * happy, 0.1, 1.5)
	for eye: MeshInstance3D in _eyes:
		eye.scale = Vector3(1.0, eye_y, 1.0)
	var open: float = _viseme_weight if _viseme_shape != &"sil" else 0.0
	var wide: float = 1.0 + happy * 0.6 + strain * 0.5
	match _viseme_shape:
		&"ou", &"oh":
			wide *= 0.6
		&"ee", &"ih":
			wide *= 1.3
	_mouth.scale = Vector3(wide, 1.0 + open * 4.0 + surprised * 2.0, 1.0)


func _update_head(delta: float) -> void:
	var tilt: Vector3 = GesturePose.head_tilt(_gesture, _gesture_time)
	if _look_weight <= 0.0:
		_head.rotation = _head.rotation.lerp(tilt, minf(delta * 5.0, 1.0))
		return
	var local_target: Vector3 = _body.global_transform.affine_inverse() * _look_target
	var dir: Vector3 = (local_target - _head.position).normalized()
	var yaw: float = clampf(atan2(dir.x, dir.z), -0.9, 0.9) * _look_weight
	var pitch: float = clampf(-asin(clampf(dir.y, -1.0, 1.0)), -0.5, 0.5) * _look_weight
	_head.rotation = _head.rotation.lerp(Vector3(pitch + tilt.x, yaw + tilt.y, tilt.z), minf(delta * 8.0, 1.0))


func _update_arms(delta: float) -> void:
	# Pivot 0 is on screen-left = the figure's right side.
	var targets: Array[Vector3] = [_hand_left.origin, _hand_right.origin]
	var weight: float = _hand_weight
	var gesturing: bool = weight <= 0.0 and _gesture != &""
	if gesturing:
		weight = GesturePose.weight(_gesture, _gesture_time)
		for i: int in 2:
			targets[i] = _body.global_transform * GesturePose.hand_target(
				_gesture, i == 1, _gesture_time, _head.position, Vector3(0.0, 0.85, 0.0), HEIGHT)
	for i: int in 2:
		var pivot: Node3D = _arms[i]
		var hang := Basis.IDENTITY
		var idle_swing: float = sin(_time * 9.0 + PI * i) * 0.5 if _state == STATE_WALK else 0.0
		hang = Basis(Vector3.RIGHT, idle_swing)
		var goal: Basis = hang
		if weight > 0.0 and (not gesturing or GesturePose.uses_hand(_gesture, i == 1)):
			# Point the arm (-Y axis) from the shoulder to the hand target.
			var shoulder_world: Vector3 = _body.global_transform * _shoulders[i]
			var to_target: Vector3 = targets[i] - shoulder_world
			if to_target.length() > 0.001:
				var local_dir: Vector3 = (_body.global_transform.basis.inverse() * to_target).normalized()
				var reach := Basis(Quaternion(Vector3.DOWN, local_dir))
				goal = hang.slerp(reach, weight)
		pivot.basis = pivot.basis.slerp(goal, minf(delta * 12.0, 1.0)).orthonormalized()
