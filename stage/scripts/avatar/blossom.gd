class_name Blossom
extends MeshInstance3D
## A blossom for the hair, made of a few triangles. `wear` finds out where the
## hair (or a hat) of a model is and puts it on there.

## Radius compared to the avatar's height.
const RADIUS_SHARE := 0.019
const PETALS := 5
## Steps along a petal's rim.
const STEPS := 8
## Petals at the root and at the tip.
const COLORS := {
	"pink": [Color(1.0, 0.62, 0.76), Color(1.0, 0.86, 0.92)],
	"white": [Color(0.86, 0.88, 0.94), Color(1.0, 1.0, 1.0)],
	"yellow": [Color(1.0, 0.72, 0.25), Color(1.0, 0.92, 0.55)],
	"blue": [Color(0.42, 0.55, 0.98), Color(0.78, 0.87, 1.0)],
}
const CENTER_COLOR := Color(1.0, 0.82, 0.3)
## From the head bone to the middle of the head, compared to the height.
const HEAD_MIDDLE := 0.05


## The blossom on `skel`'s head, or null without a head bone. `forward` is where
## the model looks in skeleton space, `color` a key of `COLORS`.
static func wear(skel: Skeleton3D, meshes: Array[MeshInstance3D], forward: Vector3, height: float, color: String) -> BoneAttachment3D:
	var head: int = skel.find_bone("Head")
	if head < 0:
		return null
	var rest: Transform3D = skel.get_bone_global_rest(head)
	var middle: Vector3 = rest.origin + Vector3.UP * height * HEAD_MIDDLE
	# Above the left temple, visible from the front.
	var outward: Vector3 = (Vector3.UP.cross(forward) * 0.8 + Vector3.UP * 0.75 + forward * 0.6).normalized()
	var at: Vector3 = _surface(skel, meshes, middle, outward, height)
	var blossom := Blossom.new()
	blossom.mesh = _build(COLORS.get(color, COLORS["pink"]))
	blossom.scale = Vector3.ONE * height * RADIUS_SHARE
	var holder := BoneAttachment3D.new()
	holder.bone_name = "Head"
	# The mesh looks along +Z.
	var facing := Basis.looking_at(-outward, Vector3.UP)
	var place := Transform3D(facing, at + outward * height * 0.002)
	blossom.transform = rest.affine_inverse() * place * Transform3D(Basis.IDENTITY.scaled(blossom.scale), Vector3.ZERO)
	holder.add_child(blossom)
	skel.add_child(holder)
	return holder


## Outermost point of the model from `middle` along `outward`.
static func _surface(skel: Skeleton3D, meshes: Array[MeshInstance3D], middle: Vector3, outward: Vector3, height: float) -> Vector3:
	var reach: float = height * 0.25
	var best: float = height * 0.06
	for instance: MeshInstance3D in meshes:
		if instance.mesh == null or not instance.visible:
			continue
		var triangles: TriangleMesh = instance.mesh.generate_triangle_mesh()
		if triangles == null:
			continue
		var to_mesh: Transform3D = instance.global_transform.affine_inverse() * skel.global_transform
		var hit: Dictionary = triangles.intersect_segment(to_mesh * (middle + outward * reach), to_mesh * middle)
		if not hit.is_empty():
			var point: Vector3 = to_mesh.affine_inverse() * Vector3(hit["position"])
			best = maxf(best, (point - middle).dot(outward))
	return middle + outward * best


## Five petals and a center, radius 1, open along +Z.
static func _build(petals: Array) -> ArrayMesh:
	var tool := SurfaceTool.new()
	tool.begin(Mesh.PRIMITIVE_TRIANGLES)
	for petal: int in PETALS:
		var turn := Basis(Vector3.BACK, TAU * petal / PETALS)
		var root: Vector3 = turn * Vector3(0.0, 0.08, 0.05)
		for step: int in STEPS:
			_corner(tool, root, petals[0])
			_corner(tool, turn * _rim(step), petals[1])
			_corner(tool, turn * _rim(step + 1), petals[1])
	for step: int in 12:
		_corner(tool, Vector3(0.0, 0.0, 0.3), CENTER_COLOR)
		for angle: float in [TAU * step / 12.0, TAU * (step + 1) / 12.0]:
			_corner(tool, Vector3(cos(angle) * 0.22, sin(angle) * 0.22, 0.14), CENTER_COLOR.darkened(0.15))
	var mesh_out: ArrayMesh = tool.commit()
	var material := StandardMaterial3D.new()
	material.shading_mode = BaseMaterial3D.SHADING_MODE_UNSHADED
	material.vertex_color_use_as_albedo = true
	material.vertex_color_is_srgb = true
	material.cull_mode = BaseMaterial3D.CULL_DISABLED
	mesh_out.surface_set_material(0, material)
	return mesh_out


static func _corner(tool: SurfaceTool, at: Vector3, color: Color) -> void:
	tool.set_color(color)
	tool.add_vertex(at)


## Rim of the petal that points up: narrow at the root, bent forward at the tip.
static func _rim(step: int) -> Vector3:
	var angle: float = lerpf(-PI * 0.9, PI * 0.9, float(step) / STEPS)
	var y: float = 0.6 + 0.4 * cos(angle)
	return Vector3(sin(angle) * 0.38, y, 0.05 + 0.2 * y * y)
