class_name BodyShape
extends RefCounted
## The outer form of a model as a few points around every bone: what hangs on
## the bone (a feather, a strand of hair, a piece of the skirt) is roughly the
## convex hull of its points. Cheap enough to follow every pose.

## Extreme points are looked for along these directions, both ways.
const DIRECTIONS: Array[Vector3] = [
	Vector3(1, 0, 0), Vector3(0, 1, 0), Vector3(0, 0, 1), Vector3(1, 1, 0), Vector3(1, -1, 0),
	Vector3(1, 0, 1), Vector3(1, 0, -1), Vector3(0, 1, 1), Vector3(0, 1, -1),
]
## Every how manieth corner of the meshes counts.
const STRIDE := 2
## What hangs on these bones and below counts as one piece.
const WHOLE: Array[StringName] = [&"LeftHand", &"RightHand", &"LeftFoot", &"RightFoot"]

var _skeleton: Skeleton3D
## Bone -> points in its space.
var _points: Dictionary[int, PackedVector3Array] = {}
## Bone -> as last posed.
var _poses: Dictionary[int, Transform3D] = {}


func _init(skeleton: Skeleton3D, meshes: Array[MeshInstance3D]) -> void:
	_skeleton = skeleton
	var pieces_of: PackedInt32Array = _find_pieces()
	var found: Dictionary[int, PackedVector3Array] = {}
	for mesh: MeshInstance3D in meshes:
		if mesh.skin != null and mesh.mesh != null:
			_read(mesh, pieces_of, found)
	for bone: int in found:
		_points[bone] = _extremes(found[bone])
	# Godot takes back what modifiers did to the bones: this is the moment to look.
	skeleton.skeleton_updated.connect(_on_posed)


## As last posed, moved by `to` from skeleton space; empty until the skeleton
## was posed once.
func pieces(to: Transform3D) -> Array[PackedVector3Array]:
	var out: Array[PackedVector3Array] = []
	for bone: int in _poses:
		out.append(to * _poses[bone] * _points[bone])
	return out


func point_count() -> int:
	var count: int = 0
	for bone: int in _points:
		count += _points[bone].size()
	return count


func _find_pieces() -> PackedInt32Array:
	var of := PackedInt32Array()
	for bone: int in _skeleton.get_bone_count():
		of.append(bone)
		var at: int = bone
		while at >= 0:
			if WHOLE.has(StringName(_skeleton.get_bone_name(at))):
				of[bone] = at
			at = _skeleton.get_bone_parent(at)
	return of


## Adds the corners of `mesh` to the bone that moves them most.
func _read(mesh: MeshInstance3D, pieces_of: PackedInt32Array, found: Dictionary[int, PackedVector3Array]) -> void:
	var bones := PackedInt32Array()
	var into: Array[Transform3D] = []
	for bind: int in mesh.skin.get_bind_count():
		var bone: int = mesh.skin.get_bind_bone(bind)
		if mesh.skin.get_bind_name(bind) != &"":
			bone = _skeleton.find_bone(mesh.skin.get_bind_name(bind))
		var pose: Transform3D = mesh.skin.get_bind_pose(bind)
		if bone >= 0 and pieces_of[bone] != bone:
			pose = _skeleton.get_bone_global_rest(pieces_of[bone]).affine_inverse() * _skeleton.get_bone_global_rest(bone) * pose
			bone = pieces_of[bone]
		bones.append(bone)
		into.append(pose)
	for surface: int in mesh.mesh.get_surface_count():
		var arrays: Array = mesh.mesh.surface_get_arrays(surface)
		if arrays[Mesh.ARRAY_BONES] == null or arrays[Mesh.ARRAY_WEIGHTS] == null:
			continue
		var corners: PackedVector3Array = arrays[Mesh.ARRAY_VERTEX]
		var indices: PackedInt32Array = arrays[Mesh.ARRAY_BONES]
		var weights: PackedFloat32Array = arrays[Mesh.ARRAY_WEIGHTS]
		var per_corner: int = indices.size() / maxi(corners.size(), 1)
		for i: int in range(0, corners.size(), STRIDE):
			var most: int = i * per_corner
			for k: int in range(most + 1, (i + 1) * per_corner):
				if weights[k] > weights[most]:
					most = k
			var bind: int = indices[most]
			if bind >= bones.size() or bones[bind] < 0:
				continue
			if not found.has(bones[bind]):
				found[bones[bind]] = PackedVector3Array()
			found[bones[bind]].append(into[bind] * corners[i])


static func _extremes(points: PackedVector3Array) -> PackedVector3Array:
	var kept: Dictionary[int, bool] = {}
	for direction: Vector3 in DIRECTIONS:
		var least: int = 0
		var most: int = 0
		var low: float = INF
		var high: float = -INF
		for i: int in points.size():
			var along: float = points[i].dot(direction)
			if along < low:
				low = along
				least = i
			if along > high:
				high = along
				most = i
		kept[least] = true
		kept[most] = true
	var out := PackedVector3Array()
	for i: int in kept:
		out.append(points[i])
	return out


func _on_posed() -> void:
	for bone: int in _points:
		_poses[bone] = _skeleton.get_bone_global_pose(bone)
