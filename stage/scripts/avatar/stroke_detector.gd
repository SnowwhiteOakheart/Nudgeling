class_name StrokeDetector
extends RefCounted
## Detects petting: the pointer wiggles back and forth (or circles) over the
## avatar without a button pressed. Pure logic, time in seconds, positions in
## pixels. Ported from OtakuSoul (`petStroke.ts`).

const TURNS_NEEDED := 3
const WINDOW := 1.6
const COOLDOWN := 2.5
const IDLE_RESET := 0.5

## Smallest swing in pixels that counts as one stroke direction.
var min_swing: float = 36.0

var _last_time: float = -INF
var _cool_until: float = -INF
var _dir: Vector2i = Vector2i.ZERO
## Extreme point of the current swing per axis.
var _extreme: Vector2 = Vector2.ZERO
var _low: Vector2 = Vector2.INF
var _high: Vector2 = -Vector2.INF
var _turns: Array[PackedFloat64Array] = [PackedFloat64Array(), PackedFloat64Array()]


func _init(p_min_swing: float = 36.0) -> void:
	min_swing = p_min_swing


## Forgets the running stroke (pointer left the avatar).
func reset() -> void:
	_dir = Vector2i.ZERO
	_low = Vector2.INF
	_high = -Vector2.INF
	_turns = [PackedFloat64Array(), PackedFloat64Array()]


## Pointer moved to `at`; true when this movement completes a stroke.
func move(at: Vector2, now: float) -> bool:
	if now - _last_time > IDLE_RESET:
		reset()
	_last_time = now
	if now < _cool_until:
		reset()
		return false
	for axis: int in 2:
		_track(axis, at[axis], now)
	var x: int = _turns[0].size()
	var y: int = _turns[1].size()
	# Wiggling needs all turns on one axis; a circle gives a few on each.
	if maxi(x, y) < TURNS_NEEDED and x + y < TURNS_NEEDED + 2:
		return false
	_cool_until = now + COOLDOWN
	reset()
	return true


func _track(axis: int, value: float, now: float) -> void:
	var recent := PackedFloat64Array()
	for t: float in _turns[axis]:
		if now - t <= WINDOW:
			recent.append(t)
	if _dir[axis] == 0:
		_low[axis] = minf(_low[axis], value)
		_high[axis] = maxf(_high[axis], value)
		if _high[axis] - _low[axis] >= min_swing:
			_dir[axis] = 1 if value == _high[axis] else -1
			_extreme[axis] = value
	elif (value - _extreme[axis]) * _dir[axis] >= 0.0:
		_extreme[axis] = value
	elif absf(value - _extreme[axis]) >= min_swing:
		_dir[axis] = -_dir[axis]
		_extreme[axis] = value
		recent.append(now)
	_turns[axis] = recent
