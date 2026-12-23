class_name LedgeTrip
extends RefCounted
## What the avatar does on the upper edge of a window: gets up, walks to a
## corner, looks down and comes back, or gets down there. A pure timeline: the
## `AvatarController` puts the body where this says.
##
## Positions are desktop pixels from the seat (y down, 0 = the edge), so the
## avatar rides along when the window moves. Distances in body heights.

enum Step {
	STAND_UP, WALK_OUT, LOOK, WALK_BACK, SIT_DOWN,
	WIND_UP,
	## Over the corner until it hangs beside the window, then hand over hand.
	OVER, CLIMB,
	HAMMER, TIE, THROW, SWING, ABSEIL, TUG,
	## Over: sits again, jumps, lets go in the air, stands on the floor.
	SEATED, JUMPED, LET_GO, DOWN,
}

const STAND_UP_S := 0.9
const LOOK_S := 2.8
const WIND_UP_S := 0.35
const OVER_S := 1.4
const BLOW_S := 0.62
const BLOWS := 4
const HAMMER_S := BLOW_S * BLOWS + 0.3
const TIE_S := 1.8
const THROW_S := 1.1
## In the throw, when the rope leaves the hand.
const ROPE_FLIES_S := 0.45
const TUG_S := 2.4
const ROPE_FALLS_S := 0.7
## Walking (body heights/s), and the longest way takes this long (s).
const WALK_SPEED := 0.6
const WALK_S := 9.0
## From the corner to the feet while looking down and while hammering.
const LOOK_DISTANCE := 0.06
const WORK_DISTANCE := 0.27
const PEG_DISTANCE := 0.035
## The peg's height above the edge before and after the blows.
const PEG_OUT := 0.13
const PEG_IN := 0.055
const HAMMER_REACH := 0.16
## Knees bent this far to reach the edge with the hands.
const DEEP_CROUCH := 1.55
## From the window's side to the middle of the body.
const CLIMB_DISTANCE := 0.17
const ROPE_DISTANCE := 0.3
## Height of the corner above the feet when it hangs from it.
const HANG := 1.1
const CLIMB_SPEED := 0.5
const GRIP_STEP := 0.3
const ABSEIL_SPEED := 0.5
const KICK_S := 1.15
const ABSEIL_LEAN := 0.33

var step: Step = Step.STAND_UP
var time: float = 0.0
## Where the body is and what it does; see `AvatarRig`.
var feet: Vector2
var state: StringName = AvatarRig.STATE_SIT
var facing: float = 0.0
var lean: float = 0.0
var crouch: float = 0.0
var swing: float = 0.0
## Left and right hand and ankle; z = depth in body heights.
var hands: Array[Vector3] = [Vector3.ZERO, Vector3.ZERO]
var hand_weight: float = 0.0
var soles: Array[Vector3] = [Vector3.ZERO, Vector3.ZERO]
var sole_weight: float = 0.0
## Where it looks, INF = wherever it likes.
var look := Vector2.INF
var walk_speed: float = 0.0

## Corner of the window, and on which side the free air is (-1, 1).
var edge_x: float
var side: float
var height: float
## How it gets down: jump, climb, rope or empty = it stays.
var descent: StringName

var _sunk: float
var _depth: float
var _from: Vector2


## `start_x`: where it sits now; `sunk`: feet below the edge while sitting;
## `depth`: length of the window's side, 0 = down to the floor.
func _init(start_x: float, sunk: float, body_height: float, p_edge_x: float, depth: float, p_descent: StringName) -> void:
	feet = Vector2(start_x, sunk)
	_from = feet
	_sunk = sunk
	height = body_height
	edge_x = p_edge_x
	side = 1.0 if edge_x >= 0.0 else -1.0
	_depth = depth if depth > 0.0 else INF
	descent = p_descent


func is_over() -> bool:
	return step >= Step.SEATED


## Has it a peg and a rope with it?
func has_kit() -> bool:
	return step >= Step.HAMMER and step <= Step.TUG


func is_walking() -> bool:
	return step == Step.WALK_OUT or step == Step.WALK_BACK


## Rope and peg are no longer needed and fall down.
func is_rope_loose() -> bool:
	return step > Step.TUG or (step == Step.TUG and time >= ROPE_FALLS_S)


func peg_top() -> Vector2:
	var hit: float = 1.0
	if step == Step.HAMMER:
		# Goes in with every blow.
		var blows: float = clampf(time / BLOW_S, 0.0, BLOWS)
		hit = (floorf(blows) + smoothstep(0.62, 0.7, blows - floorf(blows))) / BLOWS if blows < BLOWS else 1.0
	return Vector2(edge_x - side * PEG_DISTANCE * height, -lerpf(PEG_OUT, PEG_IN, hit) * height)


## How far the hammer is raised, 1 = highest.
func hammer_raised() -> float:
	if time >= BLOW_S * BLOWS:
		return 0.5
	var beat: float = fmod(time, BLOW_S) / BLOW_S
	if beat < 0.5:
		return smoothstep(0.0, 0.5, beat)
	return maxf(1.0 - pow((beat - 0.5) / 0.16, 2.0), 0.0)


## Where it stands to work on the peg and where it hangs from the rope.
func work_x() -> float:
	return edge_x - side * WORK_DISTANCE * height


func rope_x() -> float:
	return edge_x + side * ROPE_DISTANCE * height


## One step; `floor_y` = the floor below the corner, from the seat.
func update(delta: float, floor_y: float) -> void:
	time += delta
	hand_weight = 0.0
	sole_weight = 0.0
	lean = 0.0
	crouch = 0.0
	swing = 0.0
	look = Vector2.INF
	match step:
		Step.STAND_UP:
			_rise(time / STAND_UP_S)
			if time >= STAND_UP_S:
				_go(Step.WALK_OUT)
		Step.WALK_OUT:
			if _walk(work_x() if descent == &"rope" else edge_x - side * LOOK_DISTANCE * height, delta):
				_go(Step.LOOK)
		Step.LOOK:
			_look_down()
			if time >= LOOK_S:
				match descent:
					&"jump":
						_go(Step.WIND_UP)
					&"climb":
						_go(Step.OVER)
					&"rope":
						_go(Step.HAMMER)
					_:
						_go(Step.WALK_BACK)
		Step.WALK_BACK:
			if _walk(0.0, delta):
				_go(Step.SIT_DOWN)
		Step.SIT_DOWN:
			_rise(1.0 - time / STAND_UP_S)
			if time >= STAND_UP_S:
				_go(Step.SEATED)
		Step.WIND_UP:
			facing = side
			crouch = smoothstep(0.0, 1.0, time / WIND_UP_S)
			lean = 0.4 * crouch
			if time >= WIND_UP_S:
				_go(Step.JUMPED)
		Step.OVER:
			_climb_over(floor_y)
		Step.CLIMB:
			_climb(floor_y)
		Step.HAMMER:
			_hammer()
			if time >= HAMMER_S:
				_go(Step.TIE)
		Step.TIE:
			_tie()
			if time >= TIE_S:
				_go(Step.THROW)
		Step.THROW:
			_throw()
			if time >= THROW_S:
				_go(Step.SWING)
		Step.SWING:
			_swing_over(floor_y)
		Step.ABSEIL:
			_abseil(delta, floor_y)
		Step.TUG:
			_tug(floor_y)
			if time >= TUG_S:
				_go(Step.DOWN)


func _go(next: Step) -> void:
	step = next
	time = 0.0
	_from = feet


## Between sitting (0) and standing on the edge (1).
func _rise(share: float) -> void:
	var up: float = smoothstep(0.0, 1.0, share)
	feet.y = lerpf(_sunk, 0.0, up)
	state = AvatarRig.STATE_IDLE if share > 0.25 else AvatarRig.STATE_SIT
	facing = 0.0
	# Pushes itself up with the hands beside it.
	hand_weight = smoothstep(0.0, 0.2, share) * (1.0 - smoothstep(0.35, 0.7, share))
	hands[0] = Vector3(feet.x + 0.11 * height, 0.0, 0.0)
	hands[1] = Vector3(feet.x - 0.11 * height, 0.0, 0.0)


## True when it is there.
func _walk(to: float, delta: float) -> bool:
	if walk_speed <= 0.0:
		walk_speed = maxf(WALK_SPEED * height, absf(to - feet.x) / WALK_S)
	if not is_equal_approx(to, feet.x):
		facing = signf(to - feet.x)
	state = AvatarRig.STATE_WALK
	feet.x = move_toward(feet.x, to, walk_speed * delta)
	if absf(feet.x - to) > 0.01:
		return false
	state = AvatarRig.STATE_IDLE
	walk_speed = 0.0
	return true


func _look_down() -> void:
	var bent: float = smoothstep(0.2, 0.9, time) * (1.0 - smoothstep(LOOK_S - 0.5, LOOK_S, time))
	facing = side * 0.8
	lean = 0.75 * bent
	crouch = 0.3 * bent
	look = Vector2(edge_x + side * (0.4 + 0.15 * sin(time * 2.2)) * height, 1.2 * height)


## Two hands or feet at `at`, one this far above and one below it. The one
## that is nearer to the viewer depends on where it faces.
func _pair(at: Vector2, apart: float, depth: float) -> Array[Vector3]:
	var near: float = -signf(facing) * depth
	return [Vector3(at.x, at.y - apart * height, near), Vector3(at.x, at.y + apart * height, -near)]


func _climb_over(floor_y: float) -> void:
	var share: float = time / OVER_S
	state = AvatarRig.STATE_CLIMB
	# Turns its back to the depth.
	facing = lerpf(side * 0.8, -side, smoothstep(0.0, 0.35, share))
	var to := Vector2(edge_x + side * CLIMB_DISTANCE * height, minf(HANG * height, floor_y))
	feet.x = lerpf(_from.x, to.x, smoothstep(0.1, 0.65, share))
	feet.y = lerpf(_from.y, to.y, smoothstep(0.3, 1.0, share))
	crouch = smoothstep(0.0, 0.3, share) * (1.0 - smoothstep(0.35, 0.7, share))
	lean = 0.8 * crouch
	hand_weight = smoothstep(0.15, 0.4, share)
	hands = _pair(Vector2(edge_x, 0.02 * height), 0.0, 0.05)
	sole_weight = smoothstep(0.75, 1.0, share)
	soles = _climbing_soles(0.0)
	if share >= 1.0:
		_go(Step.CLIMB if feet.y < floor_y - 1.0 else Step.DOWN)


## Hand over hand down the side of the window.
func _climb(floor_y: float) -> void:
	state = AvatarRig.STATE_CLIMB
	facing = -side
	feet.y = minf(_from.y + time * CLIMB_SPEED * height, floor_y)
	var way: float = feet.y - _from.y
	hand_weight = 1.0
	hands = _pair(Vector2(edge_x, 0.0), 0.0, 0.05)
	var lowest: float = 0.0
	for i: int in 2:
		hands[i].y = _grip(way, 0.5 * i) + 0.02 * height + (0.0 if way > 0.0 else 0.001)
		lowest = maxf(lowest, hands[i].y)
	sole_weight = 1.0
	soles = _climbing_soles(way)
	if soles[0].y > _depth or soles[1].y > _depth:
		# The window ends: the legs hang free.
		sole_weight = 0.0
	if feet.y >= floor_y:
		_go(Step.DOWN)
	elif lowest > _depth - 0.05 * height:
		_go(Step.LET_GO)


## A hand or foot holds on, then quickly goes on by one step.
func _grip(way: float, phase: float) -> float:
	var steps: float = way / (GRIP_STEP * height) + phase
	var moved: float = floorf(steps) + smoothstep(0.55, 1.0, steps - floorf(steps))
	return maxf(moved - phase, 0.0) * GRIP_STEP * height


func _climbing_soles(way: float) -> Array[Vector3]:
	var at: Array[Vector3] = _pair(Vector2(edge_x + side * 0.05 * height, 0.0), 0.0, 0.05)
	for i: int in 2:
		at[i].y = _from_hang() + _grip(way, 0.5 - 0.5 * i) - (0.1 + 0.12 * i) * height
	return at


func _from_hang() -> float:
	return _from.y if step == Step.CLIMB else HANG * height


func _hammer() -> void:
	var down: float = smoothstep(0.0, 0.25, time)
	state = AvatarRig.STATE_IDLE
	facing = side
	crouch = DEEP_CROUCH * down
	lean = down
	hand_weight = down
	var peg: Vector2 = peg_top()
	look = peg
	var hit: Vector2 = peg + Vector2(-side * 0.11, -0.12) * height
	var raised: Vector2 = peg + Vector2(-side * 0.1, -0.3) * height
	var right: Vector2 = hit.lerp(raised, hammer_raised())
	hands[1] = Vector3(right.x, right.y, 0.03)
	# The left hand holds the peg until it stands by itself.
	var holds: float = 1.0 - smoothstep(BLOW_S * 1.9, BLOW_S * 2.4, time)
	var free := Vector2(feet.x + side * 0.1 * height, -0.24 * height)
	var left: Vector2 = free.lerp(peg + Vector2(-side * 0.03, 0.05) * height, holds)
	hands[0] = Vector3(left.x, left.y, -0.04)


## Winds the rope around the peg.
func _tie() -> void:
	var up: float = smoothstep(TIE_S - 0.4, TIE_S, time)
	facing = side
	crouch = lerpf(DEEP_CROUCH, 0.5, up)
	lean = 1.0 - 0.4 * up
	hand_weight = 1.0
	var peg: Vector2 = peg_top()
	look = peg
	var turn: float = time * TAU * 1.6
	var ring := Vector2(cos(turn) * 0.05, sin(turn) * 0.02 - 0.03) * height
	hands[0] = Vector3(peg.x - side * 0.05 * height, peg.y - 0.02 * height, -0.05)
	hands[1] = Vector3(peg.x + ring.x - side * 0.03 * height, peg.y + ring.y, 0.05 + 0.03 * sin(turn))


func _throw() -> void:
	facing = side
	state = AvatarRig.STATE_IDLE
	var out: float = smoothstep(0.25, ROPE_FLIES_S + 0.1, time)
	crouch = 0.5 * (1.0 - smoothstep(0.0, 0.4, time))
	lean = lerpf(0.6, 0.25, out)
	hand_weight = 1.0 - smoothstep(0.7, THROW_S, time)
	# Swings back, then throws.
	var back := Vector2(feet.x - side * 0.02 * height, -0.4 * height)
	var front := Vector2(feet.x + side * 0.36 * height, -0.78 * height)
	var hand: Vector2 = back.lerp(front, out)
	hands[1] = Vector3(hand.x, hand.y, 0.05)
	hands[0] = Vector3(feet.x + side * 0.12 * height, -0.5 * height, -0.08)
	look = Vector2(edge_x + side * 0.3 * height, 1.2 * height)


func _on_rope(at: Vector2) -> Array[Vector3]:
	return [Vector3(at.x, at.y - 0.1 * height, -signf(facing) * 0.02), Vector3(at.x, at.y + 0.08 * height, signf(facing) * 0.02)]


## The hands' place on the rope.
func hold_point() -> Vector2:
	return Vector2(edge_x + side * 0.14 * height, maxf(feet.y - 0.88 * height, 0.06 * height))


func _swing_over(floor_y: float) -> void:
	var share: float = time / OVER_S
	state = AvatarRig.STATE_CLIMB
	facing = lerpf(side, -side, smoothstep(0.0, 0.4, share))
	feet.x = lerpf(_from.x, rope_x(), smoothstep(0.1, 0.7, share))
	feet.y = lerpf(_from.y, minf(HANG * height, floor_y), smoothstep(0.35, 1.0, share))
	crouch = smoothstep(0.0, 0.3, share) * (1.0 - smoothstep(0.35, 0.7, share))
	lean = 0.7 * crouch
	hand_weight = smoothstep(0.1, 0.4, share)
	hands = _on_rope(hold_point())
	swing = -side * ABSEIL_LEAN * smoothstep(0.6, 1.0, share)
	sole_weight = smoothstep(0.8, 1.0, share)
	soles = _wall_soles()
	if share >= 1.0:
		_go(Step.ABSEIL)


func _wall_soles() -> Array[Vector3]:
	return _pair(Vector2(edge_x + side * 0.06 * height, feet.y - 0.2 * height), 0.05, 0.05)


## Kicks off the window's side and slides down a bit, again and again.
func _abseil(delta: float, floor_y: float) -> void:
	state = AvatarRig.STATE_CLIMB
	facing = -side
	var beat: float = fmod(time, KICK_S) / KICK_S
	var kick: float = sin(PI * clampf((beat - 0.35) / 0.5, 0.0, 1.0))
	feet.y = minf(feet.y + ABSEIL_SPEED * height * (0.45 + 2.2 * kick) * delta, floor_y)
	hand_weight = 1.0
	hands = _on_rope(hold_point())
	swing = -side * ABSEIL_LEAN * (1.0 - 0.8 * kick)
	soles = _wall_soles()
	# No wall to stand on below the window.
	sole_weight = (1.0 - kick) * (1.0 - smoothstep(-0.1, 0.05, (soles[1].y - _depth) / height)) if is_finite(_depth) else 1.0 - kick
	look = Vector2(feet.x + side * 0.2 * height, feet.y)
	if feet.y >= floor_y:
		_go(Step.TUG)


## Pulls the rope down from the floor.
func _tug(floor_y: float) -> void:
	state = AvatarRig.STATE_IDLE
	facing = -side * (1.0 - smoothstep(1.4, 1.9, time))
	feet.y = floor_y
	swing = -side * ABSEIL_LEAN * (1.0 - smoothstep(0.0, 0.3, time))
	var pull: float = smoothstep(0.35, ROPE_FALLS_S, time)
	crouch = 0.35 * pull * (1.0 - smoothstep(0.9, 1.3, time))
	hand_weight = 1.0 - smoothstep(0.75, 1.1, time)
	hands = _on_rope(hold_point() + Vector2(0.0, 0.25 * pull * height))
	look = Vector2(edge_x, 0.0)
