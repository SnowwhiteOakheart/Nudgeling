class_name AvatarRig
extends Node3D
## Abstract avatar interface. All model-specific logic (VRM, PBR glTF,
## placeholder) lives in subclasses; controllers only use these methods.
##
## Conventions:
## * Root origin = between the feet. +Y up. Model faces +Z at rotation 0;
##   `set_facing()` turns it towards screen left/right.
## * Expression names = protocol names (neutral, happy, angry, sad, relaxed,
##   surprised, strain, focused, blink). Visemes: sil, aa, ih, ou, ee, oh.

## Locomotion / body states.
const STATE_IDLE := &"idle"
const STATE_WALK := &"walk"
const STATE_FLOAT := &"float"
const STATE_STRAIN := &"strain"
## Carried by the user, falling after being let go, just landed.
const STATE_HELD := &"held"
const STATE_FALL := &"fall"
const STATE_LAND := &"land"
## Jumping up to a seat and sitting on it.
const STATE_JUMP := &"jump"
const STATE_SIT := &"sit"
## Hangs from its hands; hands and feet are placed by the controller.
const STATE_CLIMB := &"climb"

## Smoothed facing (radians) and the turn of a gesture on top of it.
var _yaw: float = 0.0
var _turn: float = 0.0


## Standing height in meters.
func get_height() -> float:
	return 1.6


## Height of the hands above the root when arms reach forward (meters).
func get_hand_height() -> float:
	return get_height() * 0.62


## Horizontal distance root -> hands when arms reach forward (meters).
func get_reach() -> float:
	return get_height() * 0.28


## Height of the seat above the root while sitting (meters).
func get_seat_height() -> float:
	return get_height() * 0.28


## Bounding box in world space (click hitbox, IPC bounds).
func get_world_aabb() -> AABB:
	var h: float = get_height()
	return AABB(global_position + Vector3(-h * 0.2, 0.0, -h * 0.1), Vector3(h * 0.4, h, h * 0.2))


## World-space box around everything drawn, raised or stretched hands included.
## The OS clips the overlay to the input region on Windows, so the region must
## never be smaller than the avatar.
func get_visible_aabb() -> AABB:
	return get_world_aabb()


## Convex pieces (points in world space) that together cover everything drawn.
## Tighter than the box: wings leave the space below them free.
func get_shape() -> Array[PackedVector3Array]:
	var box: AABB = get_visible_aabb()
	var corners := PackedVector3Array()
	for i: int in 8:
		corners.append(box.get_endpoint(i))
	return [corners]


## Eye position in world space.
func get_eye_position() -> Vector3:
	return global_position + Vector3(0.0, get_height() * 0.9, 0.0)


## -1 = face screen-left, +1 = face screen-right, 0 = face the user.
func set_facing(_direction: float) -> void:
	pass


## Blend an expression weight 0..1 (already faded by the controller).
func set_expression_weight(_expression: StringName, _weight: float) -> void:
	pass


## Set one viseme weight 0..1 (controller resets the others).
func set_viseme(_viseme: StringName, _weight: float) -> void:
	pass


## Head/eye target in world space, weight 0..1.
func set_look_target(_world_target: Vector3, _weight: float) -> void:
	pass


## Hand IK targets in world space (origin = palm contact point), weight 0..1.
func set_hand_targets(_left: Transform3D, _right: Transform3D, _weight: float) -> void:
	pass


## Ankles in world space, weight 0..1.
func set_sole_targets(_left: Vector3, _right: Vector3, _weight: float) -> void:
	pass


## Bends the knees with the feet where they are: 0 standing, 1 crouching,
## 1.6 squatting deeply.
func set_crouch(_amount: float) -> void:
	pass


## Body lean -1..1 (positive = lean into the facing direction) and strain 0..1.
func set_effort_pose(_lean: float, _strain: float) -> void:
	pass


## Switch the locomotion/body state (one of the STATE_* names).
func set_body_state(_state: StringName) -> void:
	pass


## How fast it walks (m/s), so that the steps match the way.
func set_walk_speed(_meters_per_s: float) -> void:
	pass


## Current breath, about -1 (out) .. 1 (in).
func set_breath(_breath: float) -> void:
	pass


## Puts a blossom of this color (`Blossom.COLORS`) into the hair, or takes it
## out if `_color` is empty.
func set_blossom(_color: String) -> void:
	pass


## More dances: full paths of VRM Animation files outside the project.
func add_dances(_files: PackedStringArray) -> void:
	pass


## Chooses the clip for the next dance. Returns its length in seconds, 0 if
## there is only the usual one.
func choose_dance() -> float:
	return 0.0


## Running gesture (see `GesturePose`) and its time in seconds; empty = none.
func set_gesture(_gesture: StringName, _time: float) -> void:
	pass


## The body as a ragdoll in its current pose, moving with `velocity` (m/s).
## Null if the model has none. The caller moves it, the rig follows it.
func make_ragdoll(_velocity: Vector3) -> Ragdoll:
	return null


## Lets the body follow `doll` by `weight` 0..1 (null = not at all).
func set_ragdoll(_doll: Ragdoll, _weight: float) -> void:
	pass


## Height of the hips above the root while standing (meters).
func get_hips_height() -> float:
	return get_height() * 0.53


## Pendulum angle in radians while carried (positive = feet to screen-right).
func set_swing(_angle: float) -> void:
	pass


## True while lip-sync frames are playing (talk gestures).
func set_talking(_talking: bool) -> void:
	pass


## Mood label from the daemon (cheerful, playful, sleepy, ...) to pick
## idle animation variants.
func set_mood_style(_label: StringName, _energy: float) -> void:
	pass


## Rotation around the vertical axis for this frame. `turn` is applied as it
## is, as a full turn is no way at all for `lerp_angle`.
func _step_yaw(facing: float, turn: float, delta: float) -> float:
	if turn == 0.0 and _turn != 0.0:
		# Over, or broken off: from there back the short way.
		_yaw = wrapf(_yaw + _turn, -PI, PI)
	_turn = turn
	_yaw = lerp_angle(_yaw, facing * PI * 0.5, minf(delta * 8.0, 1.0))
	return _yaw + _turn
