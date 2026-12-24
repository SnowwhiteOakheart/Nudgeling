class_name FingerPose
extends RefCounted
## Bends the fingers for a gesture. Works from the rest pose (T-pose, palms
## down, as VRM demands), so it does not depend on how a model's finger bones
## are rolled.

const FINGERS: Array[String] = ["Thumb", "Index", "Middle", "Ring", "Little"]
const JOINTS: Array[String] = ["Proximal", "Intermediate", "Distal"]
const THUMB_JOINTS: Array[String] = ["Metacarpal", "Proximal", "Distal"]
## Bend of each joint at a full curl (radians).
const FULL_CURL: Array[float] = [1.35, 1.6, 1.0]
const FULL_THUMB_CURL: Array[float] = [0.35, 0.6, 0.8]
## Curl per finger, thumb first: 0 = straight, 1 = fist.
const OPEN: Array[float] = [0.0, 0.03, 0.03, 0.05, 0.08]
const SOFT: Array[float] = [0.15, 0.2, 0.25, 0.3, 0.35]
const FIST: Array[float] = [0.9, 1.0, 1.0, 1.0, 1.0]
const POINTING: Array[float] = [0.5, 0.1, 0.85, 0.95, 1.0]
const SCISSORS: Array[float] = [0.9, 0.0, 0.0, 1.0, 1.0]
const CURVED: Array[float] = [0.1, 0.35, 0.35, 0.35, 0.35]
const GESTURES := {
	&"wave": OPEN,
	&"stretch": OPEN,
	&"cheer": FIST,
	&"flinch": OPEN,
	&"sulk": SOFT,
	&"yawn": SOFT,
	&"rub_eyes": FIST,
	&"bow": OPEN,
	&"heart": CURVED,
	&"think": POINTING,
	&"rock": FIST,
	&"paper": OPEN,
	&"scissors": SCISSORS,
	&"eat": SOFT,
	&"raise_right_arm": OPEN,
	&"raise_left_arm": OPEN,
	&"raise_arms": OPEN,
	&"point_left": POINTING,
	&"point_right": POINTING,
	&"clap": OPEN,
	&"shrug": OPEN,
	&"crouch": SOFT,
	&"jump": SOFT,
}


## Curls for a gesture at `t`; empty = the fingers stay as they are.
static func curls(gesture: StringName, t: float) -> Array[float]:
	if GesturePose.HAND_GAME.has(gesture) and not GesturePose.shows_hand(t):
		return FIST
	var none: Array[float] = []
	return GESTURES.get(gesture, none)


## Moves the fingers of one hand towards `curls`; `weight` 1 = completely.
static func apply(skel: Skeleton3D, is_left: bool, curls: Array[float], weight: float) -> void:
	var side: String = "Left" if is_left else "Right"
	var index: int = skel.find_bone(side + "IndexProximal")
	var little: int = skel.find_bone(side + "LittleProximal")
	if index < 0 or little < 0 or weight <= 0.001:
		return
	var across: Vector3 = (_rest_at(skel, little) - _rest_at(skel, index)).normalized()
	for finger: int in FINGERS.size():
		var is_thumb: bool = finger == 0
		var joints: Array[String] = THUMB_JOINTS if is_thumb else JOINTS
		var bends: Array[float] = FULL_THUMB_CURL if is_thumb else FULL_CURL
		# Fingers bend to the palm, the thumb also across it.
		var inwards: Vector3 = (Vector3.DOWN + across).normalized() if is_thumb else Vector3.DOWN
		for i: int in joints.size():
			var bone: int = skel.find_bone(side + FINGERS[finger] + joints[i])
			if bone < 0:
				continue
			var wanted: Quaternion = bent(skel, bone, inwards, bends[i] * curls[finger])
			var now: Quaternion = skel.get_bone_pose_rotation(bone)
			skel.set_bone_pose_rotation(bone, now.slerp(wanted, weight))


## Pose rotation of `bone`: its rest, bent by `angle` towards `inwards`.
static func bent(skel: Skeleton3D, bone: int, inwards: Vector3, angle: float) -> Quaternion:
	var rest: Quaternion = skel.get_bone_rest(bone).basis.get_rotation_quaternion()
	var axis: Vector3 = _direction(skel, bone).cross(inwards)
	if axis.length() < 0.01:
		return rest
	var global_rest: Basis = skel.get_bone_global_rest(bone).basis.orthonormalized()
	return rest * Quaternion((global_rest.inverse() * axis).normalized(), angle)


## Where the bone points at rest: to its child, or on from its parent.
static func _direction(skel: Skeleton3D, bone: int) -> Vector3:
	var children: PackedInt32Array = skel.get_bone_children(bone)
	var at: Vector3 = _rest_at(skel, bone)
	var to: Vector3 = Vector3.ZERO
	if not children.is_empty():
		to = _rest_at(skel, children[0]) - at
	if to.length() < 0.0001 and skel.get_bone_parent(bone) >= 0:
		to = at - _rest_at(skel, skel.get_bone_parent(bone))
	return to.normalized()


static func _rest_at(skel: Skeleton3D, bone: int) -> Vector3:
	return skel.get_bone_global_rest(bone).origin
