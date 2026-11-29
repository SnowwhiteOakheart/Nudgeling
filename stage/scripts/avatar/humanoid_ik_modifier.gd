class_name HumanoidIkModifier
extends SkeletonModifier3D
## Analytic two-bone arm IK, head look-at and spine lean for skeletons that
## use Godot's SkeletonProfileHumanoid bone names (godot-vrm default).
## Runs after the AnimationTree as a SkeletonModifier3D (Godot 4.3+).

@export var model_forward: Vector3 = Vector3(0, 0, 1)
## Elbow pole hint relative to the shoulder (skeleton space): down & back.
@export var elbow_pole: Vector3 = Vector3(0, -1, -0.6)
@export var max_head_angle: float = deg_to_rad(55.0)
## Maximum forward/backward spine lean (radians) at spine_lean = ±1.
const MAX_LEAN := 0.5

var left_hand_target: Vector3
var right_hand_target: Vector3
var hand_weight: float = 0.0
var look_target: Vector3
var look_weight: float = 0.0
var spine_lean: float = 0.0


func _process_modification() -> void:
	var skel: Skeleton3D = get_skeleton()
	if skel == null:
		return
	var to_skel: Transform3D = skel.global_transform.affine_inverse()
	if absf(spine_lean) > 0.001:
		_lean_spine(skel)
	if hand_weight > 0.001:
		_solve_arm(skel, &"LeftUpperArm", &"LeftLowerArm", &"LeftHand", to_skel * left_hand_target)
		_solve_arm(skel, &"RightUpperArm", &"RightLowerArm", &"RightHand", to_skel * right_hand_target)
	if look_weight > 0.001:
		_look(skel, to_skel * look_target)


func _lean_spine(skel: Skeleton3D) -> void:
	var spine: int = skel.find_bone(&"Spine")
	if spine < 0:
		return
	var pose: Transform3D = skel.get_bone_global_pose(spine)
	var axis: Vector3 = Vector3.UP.cross(model_forward).normalized()
	var tilt := Basis(axis, clampf(spine_lean, -1.0, 1.0) * MAX_LEAN)
	skel.set_bone_global_pose(spine, Transform3D(tilt * pose.basis, pose.origin))


func _solve_arm(skel: Skeleton3D, upper_name: StringName, lower_name: StringName, hand_name: StringName, target: Vector3) -> void:
	var upper: int = skel.find_bone(upper_name)
	var lower: int = skel.find_bone(lower_name)
	var hand: int = skel.find_bone(hand_name)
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
	var pole: Vector3 = (elbow_pole - dir * elbow_pole.dot(dir)).normalized()
	if pole.is_zero_approx():
		pole = Vector3.DOWN
	var cos_a: float = clampf((l1 * l1 + d * d - l2 * l2) / (2.0 * l1 * d), -1.0, 1.0)
	var a: float = acos(cos_a)
	var elbow: Vector3 = p_up + dir * cos(a) * l1 + pole * sin(a) * l1

	# Upper arm: rotate current bone direction onto shoulder->elbow.
	var rot_up := Quaternion((p_low - p_up).normalized(), (elbow - p_up).normalized())
	var solved_up := Transform3D(Basis(rot_up) * up_pose.basis, p_up)
	skel.set_bone_global_pose(upper, up_pose.interpolate_with(solved_up, hand_weight))

	# Lower arm: re-read after parent change, rotate onto elbow->target.
	var low_pose: Transform3D = skel.get_bone_global_pose(lower)
	var cur_hand: Vector3 = skel.get_bone_global_pose(hand).origin
	var rot_low := Quaternion((cur_hand - low_pose.origin).normalized(), (target - low_pose.origin).normalized())
	var solved_low := Transform3D(Basis(rot_low) * low_pose.basis, low_pose.origin)
	skel.set_bone_global_pose(lower, low_pose.interpolate_with(solved_low, hand_weight))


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
	if angle > max_head_angle:
		want = fwd.slerp(want, max_head_angle / angle)
	var rot := Quaternion(fwd, want)
	var solved := Transform3D(Basis(rot) * pose.basis, pose.origin)
	skel.set_bone_global_pose(head, pose.interpolate_with(solved, look_weight))
