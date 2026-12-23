class_name AbseilKit
extends Node3D
## Peg, hammer and rope for getting down from a window. Only shows what a
## `LedgeTrip` is doing.

const PEG_COLOR := Color(0.72, 0.5, 0.3)
const HANDLE_COLOR := Color(0.6, 0.4, 0.22)
const IRON_COLOR := Color(0.42, 0.45, 0.5)
const ROPE_COLOR := Color(0.93, 0.78, 0.48)
## Sizes in body heights.
const ROPE_WIDTH := 0.011
const PEG_WIDTH := 0.032
const ROPE_SPARE := 0.22
const PEG_TILT := 0.22
## Loose rope and peg are gone after this long (s).
const FADE_S := Vector2(0.9, 1.5)

var rope: Rope

var _space: StageSpace
var _peg := MeshInstance3D.new()
var _hammer := Node3D.new()
var _loop := MeshInstance3D.new()
var _strands := MultiMeshInstance3D.new()
var _materials: Array[StandardMaterial3D] = []
## Meters per body height.
var _size: float = 1.6
var _loose_time: float = 0.0


func setup(space: StageSpace) -> void:
	_space = space
	top_level = true
	var peg := CylinderMesh.new()
	peg.top_radius = 1.0
	peg.bottom_radius = 0.65
	peg.height = 1.0
	peg.material = _material(PEG_COLOR)
	_peg.mesh = peg
	add_child(_peg)
	var handle := CylinderMesh.new()
	handle.top_radius = 0.011
	handle.bottom_radius = 0.013
	handle.height = LedgeTrip.HAMMER_REACH + 0.03
	handle.material = _material(HANDLE_COLOR)
	_add_part(handle, Vector3(0.0, LedgeTrip.HAMMER_REACH * 0.5, 0.0))
	var head := BoxMesh.new()
	head.size = Vector3(0.085, 0.045, 0.045)
	head.material = _material(IRON_COLOR)
	_add_part(head, Vector3(0.0, LedgeTrip.HAMMER_REACH, 0.0))
	add_child(_hammer)
	var loop := TorusMesh.new()
	loop.inner_radius = PEG_WIDTH * 0.45
	loop.outer_radius = PEG_WIDTH * 0.45 + ROPE_WIDTH * 1.6
	loop.material = _material(ROPE_COLOR)
	_loop.mesh = loop
	add_child(_loop)
	var strand := CylinderMesh.new()
	strand.top_radius = 0.5
	strand.bottom_radius = 0.5
	strand.height = 1.0
	strand.radial_segments = 8
	strand.rings = 1
	strand.material = _material(ROPE_COLOR)
	_strands.multimesh = MultiMesh.new()
	_strands.multimesh.transform_format = MultiMesh.TRANSFORM_3D
	_strands.multimesh.mesh = strand
	_strands.multimesh.instance_count = Rope.POINTS - 1
	add_child(_strands)
	visible = false


func _add_part(mesh: Mesh, at: Vector3) -> void:
	var part := MeshInstance3D.new()
	part.mesh = mesh
	part.position = at
	_hammer.add_child(part)


func _material(color: Color) -> StandardMaterial3D:
	var material := StandardMaterial3D.new()
	material.albedo_color = color
	material.roughness = 0.85
	_materials.append(material)
	return material


func put_away() -> void:
	rope = null
	visible = false


## Follows `trip` on the window whose seat is at `seat` (desktop pixels).
## `hand`: where its right hand is.
func follow(trip: LedgeTrip, seat: Vector2, floor_y: float, hand: Vector2, delta: float) -> void:
	if not trip.has_kit():
		if visible:
			put_away()
		return
	if not visible:
		visible = true
		_loose_time = 0.0
		_fade(1.0)
	_size = trip.height / _space.pixels_per_meter()
	var peg: Vector2 = seat + trip.peg_top()
	_show_peg(trip, seat, peg)
	_hammer.visible = trip.step == LedgeTrip.Step.HAMMER and trip.hand_weight > 0.6
	if _hammer.visible:
		_show_hammer(trip, hand, peg)
	_loop.visible = not trip.is_rope_loose() and trip.step > LedgeTrip.Step.TIE or (trip.step == LedgeTrip.Step.TIE and trip.time > 0.6)
	_loop.scale = Vector3.ONE * _size
	_loop.position = _space.screen_to_world(peg + Vector2(0.0, 0.022 * trip.height))
	_move_rope(trip, seat, floor_y, hand, peg, delta)
	if trip.is_rope_loose():
		_loose_time += delta
		_fade(1.0 - smoothstep(FADE_S.x, FADE_S.y, _loose_time))


func _show_peg(trip: LedgeTrip, seat: Vector2, peg: Vector2) -> void:
	# Only what sticks out of the window frame.
	var out: float = (seat.y - peg.y) / _space.pixels_per_meter()
	_peg.basis = Basis(Vector3.BACK, trip.side * PEG_TILT).scaled_local(Vector3(PEG_WIDTH * 0.5 * _size, out, PEG_WIDTH * 0.5 * _size))
	_peg.position = _space.screen_to_world(peg) - Vector3(0.0, out * 0.5, 0.0)


func _show_hammer(trip: LedgeTrip, hand: Vector2, peg: Vector2) -> void:
	_hammer.scale = Vector3.ONE * _size
	_hammer.position = _space.screen_to_world(hand, 0.04)
	# The head meets the peg, whatever the arms can reach.
	var way: Vector2 = peg - Vector2(trip.side * 0.01, 0.025) * trip.height - hand
	var hits: float = atan2(way.x * trip.side, -way.y)
	_hammer.rotation.z = -trip.side * lerpf(hits, 0.1, trip.hammer_raised())


func _move_rope(trip: LedgeTrip, seat: Vector2, floor_y: float, hand: Vector2, peg: Vector2, delta: float) -> void:
	_strands.visible = trip.step >= LedgeTrip.Step.TIE
	if not _strands.visible:
		return
	var knot: Vector2 = peg + Vector2(0.0, 0.022 * trip.height)
	if rope == null:
		rope = Rope.new(knot, floor_y - seat.y + ROPE_SPARE * trip.height)
	rope.corner = seat + Vector2(trip.edge_x, 0.0)
	rope.side = trip.side
	rope.floor_y = floor_y
	rope.top = Vector2.INF if trip.is_rope_loose() else knot
	var flies: bool = trip.step > LedgeTrip.Step.THROW or (trip.step == LedgeTrip.Step.THROW and trip.time >= LedgeTrip.ROPE_FLIES_S)
	if not flies:
		rope.held = hand
	elif rope.coiled:
		rope.throw(Vector2(trip.side * 420.0, -420.0))
	else:
		var grips: bool = trip.hand_weight > 0.9 and trip.step >= LedgeTrip.Step.SWING and not trip.is_rope_loose()
		rope.held = seat + trip.hold_point() if grips else Vector2.INF
	rope.step(delta)
	_draw_rope()


func _draw_rope() -> void:
	var width: float = ROPE_WIDTH * _size
	var from: Vector3 = _space.screen_to_world(rope.points[0], 0.02)
	for i: int in Rope.POINTS - 1:
		var to: Vector3 = _space.screen_to_world(rope.points[i + 1], 0.02)
		var way: Vector3 = to - from
		var length: float = maxf(way.length(), 0.0001)
		var up: Vector3 = way / length
		var right: Vector3 = up.cross(Vector3.BACK)
		# A little longer, so that bends have no gaps.
		_strands.multimesh.set_instance_transform(i, Transform3D(
			Basis(right * width, up * (length + width * 0.4), Vector3.BACK * width), (from + to) * 0.5))
		from = to


func _fade(alpha: float) -> void:
	for material: StandardMaterial3D in _materials:
		material.transparency = BaseMaterial3D.TRANSPARENCY_ALPHA if alpha < 1.0 else BaseMaterial3D.TRANSPARENCY_DISABLED
		material.albedo_color.a = alpha
