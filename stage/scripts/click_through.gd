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
## On Windows the region also clips the picture, and every change of it makes
## the avatar vanish for a moment. So it is a bit larger than needed and only
## changes when the avatar reaches beyond it or needs far less for a while.
##
## Platform notes: works on Windows, X11 and macOS. On Wayland support
## depends on Godot version/compositor (input region); see ARCHITECTURE.md
## for the fallback (shrink the overlay window to the avatar bounds).

@export var update_hz: float = 30.0
@export var margin_px: float = 8.0
## Additional room for movements that need no new region.
@export var slack_px: float = 26.0

## How often to check whether a smaller region would do (s).
const SHRINK_CHECK_S := 8.0
## Back to a tight region this long after it was carried (s).
const AFTER_CARRY_S := 3.0
## Only shrink if the region is this much larger than needed.
const SHRINK_RATIO := 1.5

var _avatar: AvatarController
var _space: StageSpace
var _extra_controls: Array[Control] = []
## Lists inside the stage window that may reach beyond their control.
var popups: Array[Window] = []
var _accum: float = 0.0
var _region := PackedVector2Array()
## Everything the avatar covered since the last check.
var _used := PackedVector2Array()
var _used_time: float = 0.0
var _was_in_hand: bool = false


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
	_used_time += _accum
	_accum = 0.0
	var needed: PackedVector2Array = _compute_polygon()
	if _avatar.is_in_hand():
		# One change for all poses to come instead of one with every swing.
		needed = _whole_window()
	elif _was_in_hand:
		_used = needed
		_used_time = SHRINK_CHECK_S - AFTER_CARRY_S
	_was_in_hand = _avatar.is_in_hand()
	_update(needed)


func _whole_window() -> PackedVector2Array:
	var end: Vector2 = _space.window_rect.size
	return PackedVector2Array([Vector2.ZERO, Vector2(end.x, 0.0), end, Vector2(0.0, end.y)])


func _compute_polygon() -> PackedVector2Array:
	var points := PackedVector2Array()
	var aabb: AABB = _avatar.rig.get_visible_aabb()
	for i: int in 8:
		points.append(_space.world_to_local(aabb.get_endpoint(i)))
	for control: Control in _extra_controls:
		if control.is_visible_in_tree():
			var r: Rect2 = control.get_global_rect()
			points.append_array([r.position, Vector2(r.end.x, r.position.y), r.end, Vector2(r.position.x, r.end.y)])
	for popup: Window in popups:
		if popup.visible:
			var p := Rect2(popup.position, popup.size)
			points.append_array([p.position, Vector2(p.end.x, p.position.y), p.end, Vector2(p.position.x, p.end.y)])
	var hull: PackedVector2Array = Geometry2D.convex_hull(points)
	if hull.size() < 3:
		return hull
	# Grow the hull a little so edges are easy to hit.
	var grown: Array[PackedVector2Array] = Geometry2D.offset_polygon(hull, margin_px)
	return grown[0] if not grown.is_empty() else hull


func _update(needed: PackedVector2Array) -> void:
	if needed.size() < 3:
		# Nothing clickable: tiny region in the corner keeps passthrough on.
		_apply(PackedVector2Array([Vector2(0, 0), Vector2(1, 0), Vector2(0, 1)]))
		return
	_used = _hull_of(_used, needed)
	if not covers(_region, needed):
		_apply(_grow(_used))
	elif _used_time >= SHRINK_CHECK_S:
		var smaller: PackedVector2Array = _grow(_used)
		if area(_region) > area(smaller) * SHRINK_RATIO:
			_apply(smaller)
		_used = needed
		_used_time = 0.0


func _apply(polygon: PackedVector2Array) -> void:
	if polygon == _region:
		return
	_region = polygon
	DisplayServer.window_set_mouse_passthrough(polygon)


func _grow(hull: PackedVector2Array) -> PackedVector2Array:
	var grown: Array[PackedVector2Array] = Geometry2D.offset_polygon(hull, slack_px)
	return grown[0] if not grown.is_empty() else hull


static func _hull_of(a: PackedVector2Array, b: PackedVector2Array) -> PackedVector2Array:
	var hull: PackedVector2Array = Geometry2D.convex_hull(a + b)
	# Godot repeats the first point at the end.
	if hull.size() > 1 and hull[0] == hull[-1]:
		hull.remove_at(hull.size() - 1)
	return hull


## Does the convex `region` contain all of `needed`?
static func covers(region: PackedVector2Array, needed: PackedVector2Array) -> bool:
	if region.size() < 3:
		return false
	for p: Vector2 in needed:
		if not Geometry2D.is_point_in_polygon(p, region):
			return false
	return true


static func area(polygon: PackedVector2Array) -> float:
	var sum: float = 0.0
	for i: int in polygon.size():
		sum += polygon[i].cross(polygon[(i + 1) % polygon.size()])
	return absf(sum) * 0.5
