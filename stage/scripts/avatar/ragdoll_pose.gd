class_name RagdollPose
extends RefCounted
## Connects a `Ragdoll` with a humanoid skeleton: reads its points from the
## bones and turns the bones so that they follow the points. Everything here
## is in skeleton space.

const JOINT_BONES: Array[StringName] = [
	&"Hips", &"Chest", &"Neck", &"Head", &"LeftUpperArm", &"RightUpperArm",
	&"LeftUpperLeg", &"RightUpperLeg", &"LeftHand", &"RightHand", &"LeftFoot", &"RightFoot",
]
## Bones between the points that keep their rest pose.
const STIFF_BONES: Array[StringName] = [
	&"Spine", &"Chest", &"UpperChest", &"Neck", &"Head", &"LeftShoulder", &"RightShoulder",
	&"LeftUpperArm", &"RightUpperArm", &"LeftLowerArm", &"RightLowerArm", &"LeftHand", &"RightHand",
	&"LeftUpperLeg", &"RightUpperLeg", &"LeftLowerLeg", &"RightLowerLeg", &"LeftFoot", &"RightFoot",
	&"LeftToes", &"RightToes",
]
## Top of the head above the head bone (share of the body height).
const HEAD_TOP := 0.09


static func is_supported(skel: Skeleton3D) -> bool:
	for bone: StringName in JOINT_BONES:
		if skel.find_bone(bone) < 0:
			return false
	return true


## Points of the body; `rest` = standing in its rest pose, otherwise as posed.
static func points(skel: Skeleton3D, rest: bool, height: float) -> PackedVector3Array:
	var out := PackedVector3Array()
	for bone_name: StringName in JOINT_BONES:
		var bone: int = skel.find_bone(bone_name)
		out.append((skel.get_bone_global_rest(bone) if rest else skel.get_bone_global_pose(bone)).origin)
	var up: Vector3 = (out[Ragdoll.Joint.HEAD_TOP] - out[Ragdoll.Joint.NECK]).normalized()
	out[Ragdoll.Joint.HEAD_TOP] += up * HEAD_TOP * height
	return out


## Rest length of upper and lower part of an arm or leg.
static func lengths(skel: Skeleton3D, upper: StringName, lower: StringName, end: StringName) -> Vector2:
	var a: Vector3 = skel.get_bone_global_rest(skel.find_bone(upper)).origin
	var b: Vector3 = skel.get_bone_global_rest(skel.find_bone(lower)).origin
	var c: Vector3 = skel.get_bone_global_rest(skel.find_bone(end)).origin
	return Vector2(a.distance_to(b), b.distance_to(c))


## Blends the skeleton from its current pose to that of `doll` by `weight`.
static func apply(skel: Skeleton3D, doll: Ragdoll, to_skel: Transform3D, rest: PackedVector3Array, weight: float) -> void:
	var hips: int = skel.find_bone(&"Hips")
	var hips_before: Transform3D = skel.get_bone_pose(hips)
	var before: Dictionary = {}
	for bone_name: StringName in STIFF_BONES:
		var bone: int = skel.find_bone(bone_name)
		if bone >= 0:
			before[bone] = skel.get_bone_pose_rotation(bone)
			skel.set_bone_pose_rotation(bone, skel.get_bone_rest(bone).basis.get_rotation_quaternion())

	var at := PackedVector3Array()
	for p: Vector3 in doll.pos:
		at.append(to_skel * p)
	var turn: Basis = Ragdoll.frame_of(at) * Ragdoll.frame_of(rest).inverse()
	skel.set_bone_global_pose(hips, Transform3D(turn * skel.get_bone_global_rest(hips).basis, at[Ragdoll.Joint.HIPS]))
	var head: int = skel.find_bone(&"Head")
	var upright: Vector3 = turn * (rest[Ragdoll.Joint.HEAD_TOP] - skel.get_bone_global_rest(head).origin)
	_turn(skel, head, upright, at[Ragdoll.Joint.HEAD_TOP] - skel.get_bone_global_pose(head).origin)
	for is_left: bool in [true, false]:
		var side: String = "Left" if is_left else "Right"
		_limb(skel, side + "UpperArm", side + "LowerArm", side + "Hand",
			to_skel * doll.elbow(is_left), at[Ragdoll.Joint.L_HAND if is_left else Ragdoll.Joint.R_HAND])
		_limb(skel, side + "UpperLeg", side + "LowerLeg", side + "Foot",
			to_skel * doll.knee(is_left), at[Ragdoll.Joint.L_FOOT if is_left else Ragdoll.Joint.R_FOOT])

	if weight >= 1.0:
		return
	for bone: int in before.keys():
		skel.set_bone_pose_rotation(bone, (before[bone] as Quaternion).slerp(skel.get_bone_pose_rotation(bone), weight))
	var hips_after: Transform3D = skel.get_bone_pose(hips)
	skel.set_bone_pose_position(hips, hips_before.origin.lerp(hips_after.origin, weight))
	skel.set_bone_pose_rotation(hips, hips_before.basis.get_rotation_quaternion().slerp(hips_after.basis.get_rotation_quaternion(), weight))


static func _limb(skel: Skeleton3D, upper: StringName, lower: StringName, end: StringName, middle: Vector3, tip: Vector3) -> void:
	var a: int = skel.find_bone(upper)
	var b: int = skel.find_bone(lower)
	var c: int = skel.find_bone(end)
	if a < 0 or b < 0 or c < 0:
		return
	_aim(skel, a, b, middle)
	_aim(skel, b, c, tip)


static func _aim(skel: Skeleton3D, bone: int, child: int, target: Vector3) -> void:
	var from: Vector3 = skel.get_bone_global_pose(bone).origin
	_turn(skel, bone, skel.get_bone_global_pose(child).origin - from, target - from)


static func _turn(skel: Skeleton3D, bone: int, from: Vector3, to: Vector3) -> void:
	if from.length() < 0.000001 or to.length() < 0.000001:
		return
	from = from.normalized()
	to = to.normalized()
	var rotation := Quaternion(Vector3.BACK, PI) if from.dot(to) < -0.99999 else Quaternion(from, to)
	var pose: Transform3D = skel.get_bone_global_pose(bone)
	skel.set_bone_global_pose(bone, Transform3D(Basis(rotation) * pose.basis, pose.origin))
