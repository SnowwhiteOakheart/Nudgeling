class_name Rope
extends RefCounted
## A rope in desktop pixels (y down): points that fall and pull on each other.
## It hangs from a peg on a window, over the corner and down its side.

const POINTS := 40
const GRAVITY := 2200.0
const DRAG := 0.985
## Somebody hangs on it: it swings less.
const DRAG_HELD := 0.95
const STEP_S := 1.0 / 60.0
const MOST_STEPS := 3
const PASSES := 20

var points := PackedVector2Array()
## The peg; INF once it is loose.
var top: Vector2
## Where hands hold it, INF = nowhere. While it is `coiled` the rest of it is
## a bundle in the hand.
var held := Vector2.INF
var coiled: bool = true
## Corner of the window, which side of it is free (-1, 1), and the floor.
var corner: Vector2
var side: float = 1.0
var floor_y: float = INF

var _last := PackedVector2Array()
var _link: float
var _time: float = 0.0


func _init(at: Vector2, length: float) -> void:
	top = at
	_link = length / (POINTS - 1)
	points.resize(POINTS)
	points.fill(at)
	_last = points.duplicate()


## The bundle leaves the hand; its end flies fastest.
func throw(velocity: Vector2) -> void:
	coiled = false
	held = Vector2.INF
	for i: int in POINTS:
		_last[i] = points[i] - velocity * STEP_S * (float(i) / POINTS)


func step(delta: float) -> void:
	_time = minf(_time + delta, STEP_S * MOST_STEPS)
	while _time >= STEP_S:
		_time -= STEP_S
		_step()
	if held.is_finite():
		_hold()


func _step() -> void:
	for i: int in POINTS:
		var at: Vector2 = points[i]
		points[i] = at + (at - _last[i]) * (DRAG_HELD if held.is_finite() else DRAG) + Vector2(0.0, GRAVITY * STEP_S * STEP_S)
		_last[i] = at
	var first: int = _hold() if held.is_finite() else 0
	for _pass: int in PASSES:
		if top.is_finite() and not held.is_finite():
			points[0] = top
		for i: int in range(first, POINTS - 1):
			var way: Vector2 = points[i + 1] - points[i]
			var length: float = way.length()
			if length <= _link:
				continue
			var pull: Vector2 = way * (1.0 - _link / length)
			if i == first and (top.is_finite() or held.is_finite()):
				points[i + 1] -= pull
			else:
				points[i] += pull * 0.5
				points[i + 1] -= pull * 0.5
	for i: int in range(first, POINTS):
		if i > first and (top.is_finite() or held.is_finite()):
			# Its own weight does not stretch it.
			points[i] = points[i - 1] + (points[i] - points[i - 1]).limit_length(_link)
		points[i] = _outside(points[i])


## Taut from the peg over the corner to the hands. Returns the point there.
func _hold() -> int:
	var over := Vector2(corner.x + side * 3.0, corner.y - 2.0)
	var is_over: bool = held.y > corner.y and top.is_finite()
	var first_way: float = top.distance_to(over) if is_over else 0.0
	var start: Vector2 = over if is_over else top
	var whole: float = first_way + start.distance_to(held)
	var hand: int = clampi(ceili(whole / _link), 1, POINTS - 1)
	for i: int in hand + 1:
		var way: float = whole * i / hand
		if way < first_way:
			points[i] = top.lerp(over, way / first_way)
		else:
			points[i] = start.lerp(held, (way - first_way) / maxf(whole - first_way, 0.001))
		_last[i] = points[i]
	if coiled:
		for i: int in range(hand + 1, POINTS):
			points[i] = held + Vector2.from_angle(i * 0.9) * Vector2(9.0, 15.0) + Vector2(0.0, 13.0)
			_last[i] = points[i]
	return hand


## Not through the window or the floor.
func _outside(at: Vector2) -> Vector2:
	if at.y > floor_y:
		at.y = floor_y
	if at.y > corner.y and (at.x - corner.x) * side < 2.0 and top.is_finite():
		if at.y - corner.y < 12.0:
			at.y = corner.y
		else:
			at.x = corner.x + side * 2.0
	return at
