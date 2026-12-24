class_name ClickThrough
extends Node
## Selective click-through: only the avatar's silhouette (plus any visible UI
## controls) receives mouse input; everything else passes through to the
## desktop below.
##
## Uses DisplayServer.window_set_mouse_passthrough(), which takes the region
## that ACCEPTS input. An empty polygon would make the WHOLE window
## clickable, so when nothing is clickable we pass a degenerate 1px region.
##
## On Windows the region also clips the picture, and every change of it makes
## the avatar vanish for a moment. There the daemon switches the whole window
## instead (`use_switch`): it takes clicks only while the pointer is on the
## avatar or its menu. Until the daemon can, the region is a bit larger than
## needed and only changes when the avatar reaches beyond it or needs far less
## for a while.
##
## Platform notes: works on Windows, X11 and macOS. On Wayland support
## depends on Godot version/compositor (input region); see ARCHITECTURE.md
## for the fallback (shrink the overlay window to the avatar bounds).

## The pointer came to the avatar or its menu, or left them. Repeated now and
## then, in case somebody else changed the window.
signal clicks_wanted(on: bool)

@export var update_hz: float = 20.0
## While it just stands or sits there.
@export var calm_hz: float = 6.0

## Additional room for movements that need no new region (cells of the mask).
const SLACK_CELLS := 2
## How often to check whether a smaller region would do (s).
const SHRINK_CHECK_S := 3.0
## The first check after a movement comes this soon (s).
const CALM_CHECK_S := 0.8
## It reached out twice within this time (s): then more is to come, and a lot
## more room costs less than another change. Taken back by the next check.
const RESTLESS_S := 3.0
const RESTLESS_SLACK_CELLS := 13
## While it moves the region is only taken back after this long (s).
const LIVELY_CHECK_S := 6.0
## Width of the strip that connects the avatar with a menu beside it: Windows
## takes only one polygon.
const BRIDGE_PX := 3.0
## So far it reaches into both of them.
const BRIDGE_INTO_PX := 8.0
## Panels may move or grow this much before the region changes.
const PANEL_SLACK_PX := 6.0
## Only shrink if the region is this much larger than needed.
const SHRINK_RATIO := 1.3
## The pointer counts as on the avatar this close to it (cells of the mask).
const REACH_CELLS := 1
## How often `clicks_wanted` is repeated (s).
const REPEAT_S := 1.0

var _avatar: AvatarController
var _space: StageSpace
var _extra_controls: Array[Control] = []

## Small things that move with the avatar.
var held: Array[Control] = []
var _accum: float = 0.0
## Region around the body, and all of it as the system knows it.
var _region: ClickMask
var _applied := PackedVector2Array()
## Everything the avatar covered since the last check.
var _used: ClickMask
var _used_time: float = 0.0
var _since_growth: float = INF
var _was_in_hand: bool = false
var _was_lively: bool = false
## Menus, bubbles and lists that are open.
var _panels: Array[Rect2] = []
## The daemon switches the window, there is no region.
var _is_switched: bool = false
## What the avatar covers, for the pointer.
var _reach: ClickMask
var _takes_clicks: bool = true
var _since_told: float = INF


func setup(avatar: AvatarController, space: StageSpace, extra_controls: Array[Control]) -> void:
	_avatar = avatar
	_space = space
	_extra_controls = extra_controls


func _process(delta: float) -> void:
	if _avatar == null:
		return
	_accum += delta
	var is_due: bool = _accum >= 1.0 / (update_hz if _avatar.is_lively() else calm_hz)
	if _is_switched:
		if is_due or _reach == null:
			_accum = 0.0
			_reach = _silhouette().grown(REACH_CELLS)
			_panels = _open_panels()
		_tell(catches(_space.to_local_px(StageSpace.mouse_px())), delta)
		return
	if not is_due:
		return
	_used_time += _accum
	_since_growth += _accum
	_accum = 0.0
	var panels: Array[Rect2] = _open_panels()
	if _avatar.is_in_hand():
		# One change for all poses to come instead of one with every swing.
		_region = null
		_was_in_hand = true
		_apply(_whole_window())
		return
	if _was_in_hand or not still_fit(_panels, panels):
		# Buttons beside it must be free again at once.
		_region = null
		_used = null
		_panels = panels
	_was_in_hand = false
	var needed: ClickMask = _silhouette()
	if _was_lively and not _avatar.is_lively():
		# Calm again: what the movement needed is soon given back.
		_used = needed.duplicate()
		_used_time = SHRINK_CHECK_S - CALM_CHECK_S
	_was_lively = _avatar.is_lively()
	_update(needed)


## From now on the daemon switches the window for clicks, or no longer.
func use_switch(on: bool) -> void:
	_since_told = INF
	if on == _is_switched:
		return
	_is_switched = on
	_region = null
	_used = null
	_reach = null
	if on:
		_apply(PackedVector2Array())


## Does a click at `at` (window pixels) belong to the avatar or its menu?
func catches(at: Vector2) -> bool:
	if _avatar.is_in_hand():
		return true
	# A slider keeps the pointer until the button is up again.
	if _takes_clicks and Input.get_mouse_button_mask() != 0:
		return true
	if _reach.has_point(at):
		return true
	for panel: Rect2 in _panels:
		if panel.grow(PANEL_SLACK_PX).has_point(at):
			return true
	return false


func _tell(takes_clicks: bool, delta: float) -> void:
	_since_told += delta
	if takes_clicks == _takes_clicks and _since_told < REPEAT_S:
		return
	_takes_clicks = takes_clicks
	_since_told = 0.0
	clicks_wanted.emit(takes_clicks)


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

	return panels


## What the avatar and the things it holds cover right now.
func _silhouette() -> ClickMask:
	var mask := ClickMask.new(_space.window_rect.size)
	for piece: PackedVector3Array in _avatar.rig.get_shape():
		var local: PackedVector3Array = _space.to_local_near(piece[0].z) * piece
		var flat := PackedVector2Array()
		for p: Vector3 in local:
			flat.append(Vector2(p.x, p.y))
		mask.add_hull(flat)
	for control: Control in held:
		if control.is_visible_in_tree():
			mask.add_rect(control.get_global_rect())
	return mask


func _update(needed: ClickMask) -> void:
	if needed.is_empty():
		# Nothing clickable: tiny region in the corner keeps passthrough on.
		_region = null
		_apply(PackedVector2Array([Vector2(0, 0), Vector2(1, 0), Vector2(0, 1)]))
		return
	if needed.fits(_used):
		_used.add(needed)
	else:
		# The window has another size now.
		_used = needed.duplicate()
		_region = null
	if _region == null or not _region.covers(needed):
		_region = _used.grown(SLACK_CELLS if _since_growth > RESTLESS_S else RESTLESS_SLACK_CELLS)
		_since_growth = 0.0
		_apply(outline_of(_region, _panels))
	elif _used_time >= (LIVELY_CHECK_S if _was_lively else SHRINK_CHECK_S):
		var smaller: ClickMask = _used.grown(SLACK_CELLS)
		var outline: PackedVector2Array = outline_of(smaller, _panels)
		if area(_applied) > area(outline) * SHRINK_RATIO:
			_region = smaller
			_apply(outline)
		_used = needed.duplicate()
		_used_time = 0.0


## One outline around the avatar and what is open beside it. Windows takes only
## one polygon: separate parts are connected by thin strips.
static func outline_of(body: ClickMask, panels: Array[Rect2]) -> PackedVector2Array:
	var parts: Array[PackedVector2Array] = body.outlines()
	parts.sort_custom(func(a: PackedVector2Array, b: PackedVector2Array) -> bool: return area(a) > area(b))
	for panel: Rect2 in panels:
		var r: Rect2 = panel.grow(PANEL_SLACK_PX)
		parts.append(PackedVector2Array([r.position, Vector2(r.end.x, r.position.y), r.end, Vector2(r.position.x, r.end.y)]))
	var whole := PackedVector2Array()
	for part: PackedVector2Array in parts:
		whole = _join(whole, part) if not whole.is_empty() else part
	return whole


static func _join(a: PackedVector2Array, b: PackedVector2Array) -> PackedVector2Array:
	if Geometry2D.intersect_polygons(a, b).is_empty():
		var near: PackedVector2Array = _nearest(a, b)
		var way: Vector2 = (near[1] - near[0]).normalized() if near[0] != near[1] else Vector2.RIGHT
		var side: Vector2 = way.orthogonal() * BRIDGE_PX * 0.5
		var from: Vector2 = near[0] - way * BRIDGE_INTO_PX
		var to: Vector2 = near[1] + way * BRIDGE_INTO_PX
		a = _union(a, PackedVector2Array([from + side, from - side, to - side, to + side]))
	return _union(a, b)


## The closest points of the outlines `a` and `b`.
static func _nearest(a: PackedVector2Array, b: PackedVector2Array) -> PackedVector2Array:
	var best := PackedVector2Array([a[0], b[0]])
	var least: float = INF
	for swapped: bool in [false, true]:
		var edges: PackedVector2Array = b if swapped else a
		for p: Vector2 in (a if swapped else b):
			for i: int in edges.size():
				var q: Vector2 = Geometry2D.get_closest_point_to_segment(p, edges[i], edges[(i + 1) % edges.size()])
				if p.distance_squared_to(q) < least:
					least = p.distance_squared_to(q)
					best = PackedVector2Array([p, q] if swapped else [q, p])
	return best


func _apply(polygon: PackedVector2Array) -> void:
	if polygon == _applied:
		return
	_applied = polygon
	DisplayServer.window_set_mouse_passthrough(polygon)


## Outer outline of two polygons that touch.
static func _union(a: PackedVector2Array, b: PackedVector2Array) -> PackedVector2Array:
	var best := PackedVector2Array()
	for part: PackedVector2Array in Geometry2D.merge_polygons(a, b):
		if not Geometry2D.is_polygon_clockwise(part) and area(part) > area(best):
			best = part
	return best if not best.is_empty() else a


static func area(polygon: PackedVector2Array) -> float:
	var sum: float = 0.0
	for i: int in polygon.size():
		sum += polygon[i].cross(polygon[(i + 1) % polygon.size()])
	return absf(sum) * 0.5
