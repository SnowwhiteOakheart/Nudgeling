class_name HumanoidIkModifier
extends SkeletonModifier3D
## Analytic two-bone arm and leg IK, head/eye look-at, spine lean, breathing and gesture
## poses for skeletons that
## use Godot's SkeletonProfileHumanoid bone names (godot-vrm default).
## Runs after the AnimationTree as a SkeletonModifier3D (Godot 4.3+).

@export var model_forward: Vector3 = Vector3(0, 0, 1)
## Elbow pole hint relative to the shoulder (skeleton space): down & back.
@export var elbow_pole: Vector3 = Vector3(0, -1, -0.6)
@export var max_head_angle: float = deg_to_rad(55.0)
## The eyes turn this much further than the head at most.
@export var max_eye_angle: float = deg_to_rad(9.0)
## Share of the gaze the head turns; the eyes do the rest.
@export_range(0.0, 1.0) var head_share: float = 0.8
## Maximum forward/backward spine lean (radians) at spine_lean = ±1.
const MAX_LEAN := 0.5
## Chest pitch and shoulder lift at a full calm breath (radians).
const BREATH_CHEST := 0.018
const BREATH_SHOULDER := 0.022
## Elbow pole for gestures with the elbows out to the sides (left arm).
const ELBOW_POLE_OUT := Vector3(1.0, 0.0, -0.2)
## How far the lower legs swing while sitting (radians).
const DANGLE_SWING := 0.2
## How far the hips go down and back when it crouches (body heights).
const CROUCH := Vector2(0.21, 0.07)
const FOOT_BONES: Array[StringName] = [&"LeftFoot", &"RightFoot", &"LeftToes", &"RightToes"]

var left_hand_target: Vector3
var right_hand_target: Vector3
var hand_weight: float = 0.0
## Ankles (world space) and how far the legs reach for them.
var left_sole_target: Vector3
var right_sole_target: Vector3
var sole_weight: float = 0.0
## Bent knees: 1 = a usual crouch, up to 1.6 = squatting deeply.
var crouch: float = 0.0
var look_target: Vector3
var look_weight: float = 0.0
var spine_lean: float = 0.0
## Current breath, about -1 (out) .. 1 (in).
var breath: float = 0.0
## Running gesture (see `GesturePose`), empty = none.
var gesture: StringName = &""
var gesture_time: float = 0.0
## Posture of the current mood; null = none.
var posture: MoodPosture
## How far the legs dangle (1 = sitting) and the time for it.
var dangle: float = 0.0
var dangle_time: float = 0.0
## Physical body (world space) and how much it determines the pose.
var ragdoll: Ragdoll
var ragdoll_weight: float = 0.0
## How far the lower foot is held on the ground (1 = standing or walking).
var grounded: float = 0.0
## Points of the standing body for the ragdoll, and as posed this frame.
var rest_points := PackedVector3Array()
var points := PackedVector3Array()
## Body height in skeleton units (gesture distances scale with it).
var body_height: float = 1.6
## Box around all bones as posed this frame (skeleton space). Read
## these instead of the skeleton: Godot restores the bones after modifiers ran.
var outline: AABB
var head_position: Vector3


func _process_modification() -> void:
	var skel: Skeleton3D = get_skeleton()
	if skel == null:
		return
	var to_skel: Transform3D = skel.global_transform.affine_inverse()
	if ragdoll != null and ragdoll_weight > 0.001:
		RagdollPose.apply(skel, ragdoll, to_skel, rest_points, ragdoll_weight)
		_measure_outline(skel)
		return
	var bend: float = clampf(spine_lean, -1.0, 1.0) * MAX_LEAN + GesturePose.spine_bend(gesture, gesture_time)
	if absf(bend) > 0.0005:
		_rotate_bone(skel, &"Spine", _side_axis(), bend)
	if posture != null:
		_rotate_bone(skel, &"Spine", _side_axis(), posture.bend)
		_rotate_bone(skel, &"Spine", model_forward, posture.roll)
	if dangle > 0.001:
		_swing_legs(skel)
	if crouch > 0.001:
		_crouch(skel)
	if sole_weight > 0.001:
		_solve_leg(skel, true, to_skel * left_sole_target, sole_weight)
		_solve_leg(skel, false, to_skel * right_sole_target, sole_weight)
	_breathe(skel)
	_lift_shoulders(skel)
	if look_weight > 0.001:
		_look(skel, to_skel * look_target)
	_tilt_head(skel)
	# Window pushing owns the arms; gestures only play with free hands.
	if hand_weight > 0.001:
		_solve_arm(skel, true, to_skel * left_hand_target, hand_weight, elbow_pole)
		_solve_arm(skel, false, to_skel * right_hand_target, hand_weight, elbow_pole)
		# Flat hands against the window.
		FingerPose.apply(skel, true, FingerPose.OPEN, hand_weight)
		FingerPose.apply(skel, false, FingerPose.OPEN, hand_weight)
	else:
		if posture != null:
			_pose_idle_hands(skel)
		if gesture != &"":
			_pose_hands(skel)
	if grounded > 0.001:
		_stand_on_ground(skel)
	_measure_outline(skel)


## Clips come from bodies with other proportions: lifts or lowers the hips so
## that the lower foot touches the ground.
func _stand_on_ground(skel: Skeleton3D) -> void:
	var gap: float = foot_height(skel)
	var hips: int = skel.find_bone(&"Hips")
	if hips < 0 or not is_finite(gap):
		return
	var pose: Transform3D = skel.get_bone_global_pose(hips)
	pose.origin.y -= gap * grounded
	skel.set_bone_global_pose(hips, pose)


## Height of the lower foot (ankle or toes) above its place while standing.
static func foot_height(skel: Skeleton3D) -> float:
	var lowest: float = INF
	for bone_name: StringName in FOOT_BONES:
		var bone: int = skel.find_bone(bone_name)
		if bone >= 0:
			lowest = minf(lowest, skel.get_bone_global_pose(bone).origin.y - skel.get_bone_global_rest(bone).origin.y)
	return lowest


func _measure_outline(skel: Skeleton3D) -> void:
	var head: int = skel.find_bone(&"Head")
	if head < 0:
		return
	head_position = skel.get_bone_global_pose(head).origin
	outline = AABB(head_position, Vector3.ZERO)
	if not rest_points.is_empty():
		points = RagdollPose.points(skel, false, body_height)
	# All bones: hair, tails or a backpack may reach further than the limbs.
	for bone: int in skel.get_bone_count():
		outline = outline.expand(skel.get_bone_global_pose(bone).origin)


## Axis for nodding/leaning forward (positive angle = forward).
func _side_axis() -> Vector3:
	return Vector3.UP.cross(model_forward).normalized()


## Rotates a bone around an axis given in skeleton space.
func _rotate_bone(skel: Skeleton3D, bone_name: StringName, axis: Vector3, angle: float) -> void:
	var bone: int = skel.find_bone(bone_name)
	if bone < 0:
		return
	var pose: Transform3D = skel.get_bone_global_pose(bone)
	skel.set_bone_global_pose(bone, Transform3D(Basis(axis, angle) * pose.basis, pose.origin))


func _breathe(skel: Skeleton3D) -> void:
	if absf(breath) < 0.001:
		return
	var chest: StringName = &"UpperChest" if skel.find_bone(&"UpperChest") >= 0 else &"Chest"
	_rotate_bone(skel, chest, _side_axis(), -BREATH_CHEST * breath)
	# The head stays level, only the chest rises.
	_rotate_bone(skel, &"Neck", _side_axis(), BREATH_CHEST * breath)
	_rotate_bone(skel, &"LeftShoulder", model_forward, BREATH_SHOULDER * breath)
	_rotate_bone(skel, &"RightShoulder", model_forward, -BREATH_SHOULDER * breath)


func _lift_shoulders(skel: Skeleton3D) -> void:
	var lift: float = GesturePose.shoulder_lift(gesture, gesture_time)
	if lift < 0.001:
		return
	if GesturePose.uses_hand(gesture, true):
		_rotate_bone(skel, &"LeftShoulder", model_forward, lift)
	if GesturePose.uses_hand(gesture, false):
		_rotate_bone(skel, &"RightShoulder", model_forward, -lift)


func _tilt_head(skel: Skeleton3D) -> void:
	var tilt: Vector3 = GesturePose.head_tilt(gesture, gesture_time)
	if posture != null:
		tilt += posture.head
	if tilt.is_zero_approx():
		return
	_rotate_bone(skel, &"Head", Vector3.UP, tilt.y)
	_rotate_bone(skel, &"Head", _side_axis(), tilt.x)
	_rotate_bone(skel, &"Head", model_forward, tilt.z)


func _swing_legs(skel: Skeleton3D) -> void:
	for is_left: bool in [true, false]:
		var angle: float = sin(dangle_time * 2.1 + (0.0 if is_left else 2.4)) * DANGLE_SWING * dangle
		_rotate_bone(skel, &"LeftLowerLeg" if is_left else &"RightLowerLeg", _side_axis(), -angle)


## Hands behind the back, on the hip or crossed, depending on the mood.
func _pose_idle_hands(skel: Skeleton3D) -> void:
	var hips: int = skel.find_bone(&"Hips")
	if posture.hand_weight <= 0.001 or hips < 0:
		return
	var hips_at: Vector3 = skel.get_bone_global_pose(hips).origin
	var weight: float = smoothstep(0.0, 1.0, posture.hand_weight)
	for is_left: bool in [true, false]:
		if MoodPosture.uses_hand(posture.hands, is_left):
			_solve_arm(skel, is_left, MoodPosture.hand_target(posture.hands, is_left, hips_at, body_height),
				weight, MoodPosture.elbow_pole(posture.hands, is_left))


func _pose_hands(skel: Skeleton3D) -> void:
	var weight: float = GesturePose.weight(gesture, gesture_time)
	var head: int = skel.find_bone(&"Head")
	var hips: int = skel.find_bone(&"Hips")
	if weight <= 0.001 or head < 0 or hips < 0:
		return
	var head_at: Vector3 = skel.get_bone_global_pose(head).origin
	var hips_at: Vector3 = skel.get_bone_global_pose(hips).origin
	for is_left: bool in [true, false]:
		if not GesturePose.uses_hand(gesture, is_left):
			continue
		var pole: Vector3 = elbow_pole
		if GesturePose.ELBOWS_OUT.has(gesture):
			pole = ELBOW_POLE_OUT * Vector3(1.0 if is_left else -1.0, 1.0, 1.0)
		var target: Vector3 = GesturePose.hand_target(gesture, is_left, gesture_time, head_at, hips_at, body_height)
		_solve_arm(skel, is_left, target, weight, pole)
		var aim: Array[Vector3] = GesturePose.hand_aim(gesture, is_left, gesture_time)
		if not aim.is_empty():
			_aim_hand(skel, is_left, aim[0].normalized(), aim[1], weight)
		var curls: Array[float] = FingerPose.curls(gesture, gesture_time)
		if not curls.is_empty():
			FingerPose.apply(skel, is_left, curls, weight)


## Turns the hand from its rest (T-pose, palm down) to where fingers and palm
## should point. The forearm takes half of the twist, as a real one does.
func _aim_hand(skel: Skeleton3D, is_left: bool, fingers: Vector3, palm: Vector3, weight: float) -> void:
	var hand: int = skel.find_bone(&"LeftHand" if is_left else &"RightHand")
	var lower: int = skel.find_bone(&"LeftLowerArm" if is_left else &"RightLowerArm")
	if hand < 0 or lower < 0:
		return
	var out: Vector3 = Vector3.RIGHT if is_left else Vector3.LEFT
	var back: Vector3 = -(palm - fingers * palm.dot(fingers)).normalized()
	var turned: Basis = Basis(fingers, back, fingers.cross(back)) * Basis(out, Vector3.UP, out.cross(Vector3.UP)).inverse()
	var wanted: Quaternion = (turned * skel.get_bone_global_rest(hand).basis.orthonormalized()).get_rotation_quaternion()
	var pose: Transform3D = skel.get_bone_global_pose(hand)
	var forearm: Transform3D = skel.get_bone_global_pose(lower)
	var along: Vector3 = (pose.origin - forearm.origin).normalized()
	var change: Quaternion = wanted * pose.basis.get_rotation_quaternion().inverse()
	var twist: float = wrapf(2.0 * atan2(Vector3(change.x, change.y, change.z).dot(along), change.w), -PI, PI)
	skel.set_bone_global_pose(lower, Transform3D(Basis(along, twist * 0.5 * weight) * forearm.basis, forearm.origin))
	pose = skel.get_bone_global_pose(hand)
	skel.set_bone_global_pose(hand, Transform3D(Basis(pose.basis.get_rotation_quaternion().slerp(wanted, weight)), pose.origin))


## Hips down, feet stay.
func _crouch(skel: Skeleton3D) -> void:
	var hips: int = skel.find_bone(&"Hips")
	var feet: Array[int] = [skel.find_bone(&"LeftFoot"), skel.find_bone(&"RightFoot")]
	if hips < 0 or feet[0] < 0 or feet[1] < 0:
		return
	var at: Array[Vector3] = [skel.get_bone_global_pose(feet[0]).origin, skel.get_bone_global_pose(feet[1]).origin]
	var pose: Transform3D = skel.get_bone_global_pose(hips)
	pose.origin -= (Vector3.UP * CROUCH.x + model_forward * CROUCH.y) * body_height * crouch
	skel.set_bone_global_pose(hips, pose)
	_solve_leg(skel, true, at[0], 1.0)
	_solve_leg(skel, false, at[1], 1.0)


## The knee points forward and the foot keeps its direction.
func _solve_leg(skel: Skeleton3D, is_left: bool, target: Vector3, weight: float) -> void:
	var foot: int = skel.find_bone(&"LeftFoot" if is_left else &"RightFoot")
	if foot < 0:
		return
	var before: Basis = skel.get_bone_global_pose(foot).basis
	_solve_limb(skel, &"LeftUpperLeg" if is_left else &"RightUpperLeg",
		&"LeftLowerLeg" if is_left else &"RightLowerLeg", foot, target, weight, model_forward + Vector3.UP * 0.2)
	skel.set_bone_global_pose(foot, Transform3D(before, skel.get_bone_global_pose(foot).origin))


func _solve_arm(skel: Skeleton3D, is_left: bool, target: Vector3, weight: float, pole_hint: Vector3) -> void:
	_solve_limb(skel, &"LeftUpperArm" if is_left else &"RightUpperArm", &"LeftLowerArm" if is_left else &"RightLowerArm",
		skel.find_bone(&"LeftHand" if is_left else &"RightHand"), target, weight, pole_hint)


func _solve_limb(skel: Skeleton3D, upper_name: StringName, lower_name: StringName, hand: int, target: Vector3, weight: float, pole_hint: Vector3) -> void:
	var upper: int = skel.find_bone(upper_name)
	var lower: int = skel.find_bone(lower_name)
	if upper < 0 or lower < 0 or hand < 0:
		return
	var up_pose: Transform3D = skel.get_bone_global_pose(upper)
	var p_up: Vector3 = up_pose.origin
	var p_low: Vector3 = skel.get_bone_global_pose(lower).origin
	var p_hand: Vector3 = skel.get_bone_global_pose(hand).origin
	var l1: float = p_up.distance_to(p_low)
	var l2: float = p_low.distance_to(p_hand)
	if l1 < 0.0001 or l2 < 0.0001:
		return

	var to_target: Vector3 = target - p_up
	var d: float = clampf(to_target.length(), 0.01, (l1 + l2) * 0.999)
	var dir: Vector3 = to_target.normalized()
	var pole: Vector3 = (pole_hint - dir * pole_hint.dot(dir)).normalized()
	if pole.is_zero_approx():
		pole = Vector3.DOWN
	var cos_a: float = clampf((l1 * l1 + d * d - l2 * l2) / (2.0 * l1 * d), -1.0, 1.0)
	var a: float = acos(cos_a)
	var elbow: Vector3 = p_up + dir * cos(a) * l1 + pole * sin(a) * l1

	# Upper arm: rotate current bone direction onto shoulder->elbow.
	var rot_up := Quaternion((p_low - p_up).normalized(), (elbow - p_up).normalized())
	var solved_up := Transform3D(Basis(rot_up) * up_pose.basis, p_up)
	skel.set_bone_global_pose(upper, up_pose.interpolate_with(solved_up, weight))

	# Lower arm: re-read after parent change, rotate onto elbow->target.
	var low_pose: Transform3D = skel.get_bone_global_pose(lower)
	var cur_hand: Vector3 = skel.get_bone_global_pose(hand).origin
	var rot_low := Quaternion((cur_hand - low_pose.origin).normalized(), (target - low_pose.origin).normalized())
	var solved_low := Transform3D(Basis(rot_low) * low_pose.basis, low_pose.origin)
	skel.set_bone_global_pose(lower, low_pose.interpolate_with(solved_low, weight))


func _look(skel: Skeleton3D, target: Vector3) -> void:
	var head: int = skel.find_bone(&"Head")
	if head < 0:
		return
	var pose: Transform3D = skel.get_bone_global_pose(head)
	var want: Vector3 = (target - pose.origin).normalized()
	var fwd: Vector3 = model_forward.normalized()
	var angle: float = fwd.angle_to(want)
	if angle < 0.0001:
		return
	var axis: Vector3 = fwd.cross(want)
	if axis.is_zero_approx():
		return  # exactly behind: no meaningful turn
	axis = axis.normalized()
	var head_angle: float = minf(angle * head_share, max_head_angle) * look_weight
	_rotate_bone(skel, &"Head", axis, head_angle)
	var eye_angle: float = minf(angle * look_weight - head_angle, max_eye_angle)
	_rotate_bone(skel, &"LeftEye", axis, eye_angle)
	_rotate_bone(skel, &"RightEye", axis, eye_angle)
