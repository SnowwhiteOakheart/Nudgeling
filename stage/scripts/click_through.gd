class_name ClickThrough
extends Node
## Selective click-through: only the avatar's screen-space hull (plus any
## visible UI controls) receives mouse input; everything else passes
## through to the desktop below.
##
## Uses DisplayServer.window_set_mouse_passthrough(), which takes the region
## that ACCEPTS input. An empty polygon would make the WHOLE window
## clickable, so when nothing is clickable we pass a degenerate 1px region.
##
## Platform notes: works on Windows, X11 and macOS. On Wayland support
## depends on Godot version/compositor (input region); see ARCHITECTURE.md
## for the fallback (shrink the overlay window to the avatar bounds).

@export var update_hz: float = 30.0
@export var margin_px: float = 8.0

var _avatar: AvatarController
var _space: StageSpace
var _extra_controls: Array[Control] = []
var _accum: float = 0.0
var _last_polygon := PackedVector2Array()


func setup(avatar: AvatarController, space: StageSpace, extra_controls: Array[Control]) -> void:
	_avatar = avatar
	_space = space
	_extra_controls = extra_controls


func _process(delta: float) -> void:
	if _avatar == null:
		return
	_accum += delta
	if _accum < 1.0 / update_hz:
		return
	_accum = 0.0
	_apply(_compute_polygon())


func _compute_polygon() -> PackedVector2Array:
	var points := PackedVector2Array()
	var aabb: AABB = _avatar.rig.get_visible_aabb()
	for i: int in 8:
		points.append(_space.camera.unproject_position(aabb.get_endpoint(i)))
	for control: Control in _extra_controls:
		if control.is_visible_in_tree():
			var r: Rect2 = control.get_global_rect()
			points.append_array([r.position, Vector2(r.end.x, r.position.y), r.end, Vector2(r.position.x, r.end.y)])
	var hull: PackedVector2Array = Geometry2D.convex_hull(points)
	if hull.size() < 3:
		return hull
	# Grow the hull a little so edges are easy to hit.
	var grown: Array[PackedVector2Array] = Geometry2D.offset_polygon(hull, margin_px)
	return grown[0] if not grown.is_empty() else hull


func _apply(polygon: PackedVector2Array) -> void:
	if polygon.size() < 3:
		# Nothing clickable: tiny region in the corner keeps passthrough on.
		polygon = PackedVector2Array([Vector2(0, 0), Vector2(1, 0), Vector2(0, 1)])
	if _nearly_equal(polygon, _last_polygon):
		return
	_last_polygon = polygon
	DisplayServer.window_set_mouse_passthrough(polygon)


func _nearly_equal(a: PackedVector2Array, b: PackedVector2Array) -> bool:
	if a.size() != b.size():
		return false
	for i: int in a.size():
		if a[i].distance_squared_to(b[i]) > 1.0:
			return false
	return true
