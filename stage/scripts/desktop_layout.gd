class_name DesktopLayout
extends RefCounted
## The monitors the avatar can use: where they are, where their floor is and
## which ones it can walk between. Pure geometry in desktop pixels.
##
## Two monitors are neighbours if they touch side by side. Their floors may
## differ: the step between them is a short ramp on the monitor with the
## deeper floor, because only there the avatar stays visible on the way.

## Monitors this close (px) count as touching.
const TOUCH_PX := 8
## Shortest and longest ramp between two floors.
const RAMP_MIN := 60.0
const RAMP_MAX := 320.0

var screens: Array[Rect2i] = []
## Floor line (top edge of the taskbar) of each monitor, desktop y.
var floors := PackedFloat32Array()


func add_screen(rect: Rect2i, floor_y: float) -> void:
	screens.append(rect)
	floors.append(floor_y)


## Smallest rect around all monitors.
func bounds() -> Rect2i:
	if screens.is_empty():
		return Rect2i()
	var all: Rect2i = screens[0]
	for rect: Rect2i in screens:
		all = all.merge(rect)
	return all


func equals(other: DesktopLayout) -> bool:
	return other != null and screens == other.screens and floors == other.floors


## Monitor that shows `p`, or the closest one.
func index_at(p: Vector2) -> int:
	var best: int = 0
	var best_distance: float = INF
	for i: int in screens.size():
		var rect := Rect2(screens[i])
		if rect.has_point(p):
			return i
		var distance: float = p.distance_squared_to(p.clamp(rect.position, rect.end))
		if distance < best_distance:
			best_distance = distance
			best = i
	return best


func screen_at(p: Vector2) -> Rect2:
	return Rect2(screens[index_at(p)])


func floor_at(p: Vector2) -> float:
	return floors[index_at(p)]


## Neighbour on the right (`side` = 1) or left (-1); -1 if there is none.
func neighbour(index: int, side: int) -> int:
	var own: Rect2i = screens[index]
	var best: int = -1
	var best_overlap: int = 0
	for i: int in screens.size():
		var other: Rect2i = screens[i]
		var gap: int = other.position.x - own.end.x if side > 0 else own.position.x - other.end.x
		if i == index or absi(gap) > TOUCH_PX:
			continue
		var overlap: int = mini(own.end.y, other.end.y) - maxi(own.position.y, other.position.y)
		if overlap > best_overlap:
			best_overlap = overlap
			best = i
	return best


## Monitors one can walk between from `index`, left to right.
func walkway(index: int) -> Array[int]:
	var chain: Array[int] = [index]
	for side: int in [-1, 1]:
		var next: int = neighbour(index, side)
		while next >= 0 and next not in chain:
			if side < 0:
				chain.push_front(next)
			else:
				chain.append(next)
			next = neighbour(next, side)
	return chain


## Can one walk from `from` to `to`?
func can_walk(from: Vector2, to: Vector2) -> bool:
	return index_at(to) in walkway(index_at(from))


## Closest x to `x` one can walk to from `from`, `margin` away from the ends.
func walkable_x(from: Vector2, x: float, margin: float) -> float:
	var chain: Array[int] = walkway(index_at(from))
	var left: float = screens[chain[0]].position.x + margin
	var right: float = screens[chain[-1]].end.x - margin
	return clampf(x, left, maxf(left, right))


## Height of the feet at `x` while walking on the walkway of monitor `index`:
## the floor of the monitor at `x`, with ramps where two floors meet.
func walk_height(index: int, x: float) -> float:
	var chain: Array[int] = walkway(index)
	var at: int = chain[-1]
	for i: int in chain:
		if x < screens[i].end.x:
			at = i
			break
	var own: float = floors[at]
	var height: float = own
	for side: int in [-1, 1]:
		var next: int = neighbour(at, side)
		if next < 0 or floors[next] >= own:
			continue
		var edge: float = screens[at].end.x if side > 0 else screens[at].position.x
		var ramp: float = clampf((own - floors[next]) * 0.6, RAMP_MIN, RAMP_MAX)
		var share: float = clampf(1.0 - absf(edge - x) / ramp, 0.0, 1.0)
		height = minf(height, lerpf(own, floors[next], smoothstep(0.0, 1.0, share)))
	return height


## Area in which something at `p` can move sideways: its monitor, widened over
## neighbours that are visible at that height too.
func free_area(p: Vector2) -> Rect2:
	var index: int = index_at(p)
	var area := Rect2(screens[index])
	var y: float = clampf(p.y, area.position.y, area.end.y)
	for side: int in [-1, 1]:
		var at: int = index
		for _i: int in screens.size():
			at = neighbour(at, side)
			if at < 0 or y < screens[at].position.y or y > screens[at].end.y:
				break
			var left: float = minf(area.position.x, screens[at].position.x)
			var right: float = maxf(area.end.x, screens[at].end.x)
			area = Rect2(left, area.position.y, right - left, area.size.y)
	return area
