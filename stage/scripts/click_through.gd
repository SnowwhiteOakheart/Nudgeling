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
@export var margin_px: float = 4.0
## Additional room for movements that need no new region.
@export var slack_px: float = 14.0

## How often to check whether a smaller region would do (s).
const SHRINK_CHECK_S := 3.0
## It reached out twice within this time (s): then more is to come, and a lot
## more room costs less than another change. Taken back by the next check.
const RESTLESS_S := 1.5
const RESTLESS_SLACK_PX := 70.0
## Width of the strip that connects the avatar with a menu beside it: Windows
## takes only one polygon.
const BRIDGE_PX := 3.0
## Panels may move or grow this much before the region changes.
const PANEL_SLACK_PX := 6.0
## Only shrink if the region is this much larger than needed.
const SHRINK_RATIO := 1.3

var _avatar: AvatarController
var _space: StageSpace
var _extra_controls: Array[Control] = []
## Lists inside the stage window that may reach beyond their control.
var popups: Array[Window] = []
var _accum: float = 0.0
## Region around the body, and all of it as the system knows it.
var _region := PackedVector2Array()
var _applied := PackedVector2Array()
## Everything the avatar covered since the last check.
var _used := PackedVector2Array()
var _used_time: float = 0.0
var _since_growth: float = INF
var _was_in_hand: bool = false
## Menus, bubbles and lists that are open.
var _panels: Array[Rect2] = []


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
	_since_growth += _accum
	_accum = 0.0
	var needed: PackedVector2Array = _body_polygon()
	var panels: Array[Rect2] = _open_panels()
	if _avatar.is_in_hand():
		# One change for all poses to come instead of one with every swing.
		needed = _whole_window()
	elif _was_in_hand or not still_fit(_panels, panels):
		# Buttons beside it must be free again at once.
		_region.clear()
		_used.clear()
	if not still_fit(_panels, panels):
		_panels = panels
	_was_in_hand = _avatar.is_in_hand()
	_update(needed)


func _whole_window() -> PackedVector2Array:
	var end: Vector2 = _space.window_rect.size
	return PackedVector2Array([Vector2.ZERO, Vector2(end.x, 0.0), end, Vector2(0.0, end.y)])


## Are the panels `now` where the region expects them, without much waste?
static func still_fit(expected: Array[Rect2], now: Array[Rect2]) -> bool:
	if expected.size() != now.size():
		return false
	for i: int in now.size():
		if not expected[i].grow(PANEL_SLACK_PX).encloses(now[i]) or expected[i].get_area() > now[i].get_area() * SHRINK_RATIO:
			return false
	return true


func _open_panels() -> Array[Rect2]:
	var panels: Array[Rect2] = _avatar.prop_rects()
	for control: Control in _extra_controls:
		if control.is_visible_in_tree():
			panels.append(control.get_global_rect())
	for popup: Window in popups:
		if popup.visible:
			panels.append(Rect2(popup.position, popup.size))
	return panels


func _body_polygon() -> PackedVector2Array:
	var points := PackedVector2Array()
	var aabb: AABB = _avatar.rig.get_visible_aabb()
	for i: int in 8:
		points.append(_space.world_to_local(aabb.get_endpoint(i)))
	var hull: PackedVector2Array = Geometry2D.convex_hull(points)
	if hull.size() < 3:
		return hull
	# Grow the hull a little so edges are easy to hit.
	var grown: Array[PackedVector2Array] = Geometry2D.offset_polygon(hull, margin_px)
	return grown[0] if not grown.is_empty() else hull


func _update(needed: PackedVector2Array) -> void:
	if needed.size() < 3:
		# Nothing clickable: tiny region in the corner keeps passthrough on.
		_region = PackedVector2Array([Vector2(0, 0), Vector2(1, 0), Vector2(0, 1)])
		_apply(_region)
		return
	_used = _hull_of(_used, needed)
	if not covers(_region, needed):
		_region = _grow(_used, slack_px if _since_growth > RESTLESS_S else RESTLESS_SLACK_PX)
		_since_growth = 0.0
		_apply(with_panels(_region, _panels))
	elif _used_time >= SHRINK_CHECK_S:
		var smaller: PackedVector2Array = _grow(_used, slack_px)
		if area(_region) > area(smaller) * SHRINK_RATIO:
			_region = smaller
			_apply(with_panels(_region, _panels))
		_used = needed
		_used_time = 0.0


func _apply(polygon: PackedVector2Array) -> void:
	if polygon == _applied:
		return
	_applied = polygon
	DisplayServer.window_set_mouse_passthrough(polygon)


## One outline around `body` and `panels` without the empty space between them.
static func with_panels(body: PackedVector2Array, panels: Array[Rect2]) -> PackedVector2Array:
	var whole: PackedVector2Array = body
	for panel: Rect2 in panels:
		var r: Rect2 = panel.grow(PANEL_SLACK_PX)
		var corners := PackedVector2Array([r.position, Vector2(r.end.x, r.position.y), r.end, Vector2(r.position.x, r.end.y)])
		var from: Vector2 = _middle(body)
		var to: Vector2 = r.get_center()
		var side: Vector2 = (to - from).orthogonal().normalized() * BRIDGE_PX * 0.5
		if not side.is_zero_approx():
			whole = _union(whole, PackedVector2Array([from + side, from - side, to - side, to + side]))
		whole = _union(whole, corners)
	return whole


static func _middle(polygon: PackedVector2Array) -> Vector2:
	var sum := Vector2.ZERO
	for p: Vector2 in polygon:
		sum += p
	return sum / maxi(polygon.size(), 1)


## Outer outline of two polygons that touch.
static func _union(a: PackedVector2Array, b: PackedVector2Array) -> PackedVector2Array:
	var best := PackedVector2Array()
	for part: PackedVector2Array in Geometry2D.merge_polygons(a, b):
		if not Geometry2D.is_polygon_clockwise(part) and area(part) > area(best):
			best = part
	return best if not best.is_empty() else a


func _grow(hull: PackedVector2Array, slack: float) -> PackedVector2Array:
	var grown: Array[PackedVector2Array] = Geometry2D.offset_polygon(hull, slack)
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
