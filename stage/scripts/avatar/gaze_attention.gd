class_name GazeAttention
extends RefCounted
## Decides where a relaxed avatar looks. A living figure does not stare at the
## pointer: a moving or nearby pointer catches its eye, it follows for a moment,
## loses interest when the pointer rests, looks at the user, glances elsewhere
## or back at the pointer now and then. While talking it mostly looks at the
## user. Pure logic: time and randomness are passed in.
##
## Ported from OtakuSoul (`petAttention.ts`), relicensed by its author.

enum Target { POINTER, USER, AWAY }

## Pointer speed (body heights per second) that counts as catching the eye.
const MOVE_NOTICED := 0.35
## Within this distance from the eyes (body heights) the pointer is "near".
const NEAR := 0.6
## A near pointer needs only this share of MOVE_NOTICED.
const NEAR_SHARE := 0.3
## A far pointer must be this many times brisker.
const FAR_SHARE := 3.0
## Seconds far movements are ignored after interest was lost.
const BORED_TIME := 4.0
const HOLD := Vector2(1.2, 3.2)
const GLANCE := Vector2(0.5, 2.6)
const USER_TIME := Vector2(0.8, 2.8)
const USER_TIME_TALKING := Vector2(1.5, 4.0)
## Shortest time step used to derive a speed (seconds).
const MIN_STEP := 0.016

var target: Target = Target.USER
## Direction of an AWAY glance: x = -1..1 sideways, y = up (mostly below 0).
var away: Vector2 = Vector2.ZERO

var _rng: RandomNumberGenerator
var _until: float = 0.0
var _interest_until: float = 0.0
var _bored_until: float = 0.0
var _last_pointer: Vector2
var _last_time: float = -1.0


func _init(rng: RandomNumberGenerator = null) -> void:
	_rng = rng if rng != null else RandomNumberGenerator.new()


## Feeds the pointer: `offset` is its position relative to the eyes, `pointer`
## its absolute position (both in body heights). Speed comes from the latter, so a moving
## avatar does not make a resting pointer interesting.
func see(now: float, offset: Vector2, pointer: Vector2) -> void:
	if _last_time < 0.0:
		_last_time = now
		_last_pointer = pointer
		return
	var speed: float = pointer.distance_to(_last_pointer) / maxf(now - _last_time, MIN_STEP)
	_last_time = now
	_last_pointer = pointer
	var noticed: bool
	if offset.length() < NEAR:
		noticed = speed > MOVE_NOTICED * NEAR_SHARE
	else:
		noticed = speed > MOVE_NOTICED * FAR_SHARE and now >= _bored_until
	if noticed:
		_interest_until = now + _span(HOLD)
		if target != Target.POINTER:
			target = Target.POINTER
			_until = _interest_until


## Where to look at time `now` (seconds).
func update(now: float, talking: bool) -> Target:
	if now >= _until:
		_next(now, talking)
	return target


## Skewed towards short: most fixations are brief, some linger.
func _span(limits: Vector2) -> float:
	var r: float = _rng.randf()
	return lerpf(limits.x, limits.y, r * r)


func _next(now: float, talking: bool) -> void:
	if now < _interest_until:
		target = Target.POINTER
		_until = _interest_until
		return
	if target == Target.POINTER:
		_bored_until = now + BORED_TIME
	var r: float = _rng.randf()
	if r < (0.8 if talking else 0.4):
		target = Target.USER
		_until = now + _span(USER_TIME_TALKING if talking else USER_TIME)
	elif r < (0.9 if talking else 0.62):
		target = Target.POINTER
		_until = now + _span(GLANCE)
	else:
		var side: float = -1.0 if _rng.randf() < 0.5 else 1.0
		away = Vector2(side * _rng.randf_range(0.25, 0.8), _rng.randf_range(-0.25, 0.1))
		target = Target.AWAY
		_until = now + _span(GLANCE)
