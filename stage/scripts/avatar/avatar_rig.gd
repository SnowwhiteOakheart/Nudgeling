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


## Standing height in meters.
func get_height() -> float:
	return 1.6


## Height of the hands above the root when arms reach forward (meters).
func get_hand_height() -> float:
	return get_height() * 0.62


## Horizontal distance root -> hands when arms reach forward (meters).
func get_reach() -> float:
	return get_height() * 0.28


## Bounding box in world space (click hitbox, IPC bounds).
func get_world_aabb() -> AABB:
	var h: float = get_height()
	return AABB(global_position + Vector3(-h * 0.2, 0.0, -h * 0.1), Vector3(h * 0.4, h, h * 0.2))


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


## Body lean -1..1 (positive = lean into the facing direction) and strain 0..1.
func set_effort_pose(_lean: float, _strain: float) -> void:
	pass


## Switch the locomotion/body state (idle, walk, float, strain).
func set_body_state(_state: StringName) -> void:
	pass


## True while lip-sync frames are playing (talk gestures).
func set_talking(_talking: bool) -> void:
	pass


## Mood label from the daemon (cheerful, playful, sleepy, ...) to pick
## idle animation variants.
func set_mood_style(_label: StringName, _energy: float) -> void:
	pass
