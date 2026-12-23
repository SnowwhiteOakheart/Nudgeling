class_name Ragdoll
extends RefCounted
## The body as points joined by sticks (Verlet integration, solved by
## relaxation; no physics engine needed). The trunk is rigid, the head nods
## within limits, hands and feet swing within reach; elbows and knees follow
## like hinges. One point can be held: then the rest of the body dangles from
## it. World units (meters) and seconds.
## Ported from OtakuSoul (`ragdoll.ts`), extended by holding.

enum Joint { HIPS, CHEST, NECK, HEAD_TOP, L_SHOULDER, R_SHOULDER, L_HIP, R_HIP, L_HAND, R_HAND, L_FOOT, R_FOOT }

const TRUNK: Array[Joint] = [Joint.HIPS, Joint.CHEST, Joint.NECK, Joint.L_SHOULDER, Joint.R_SHOULDER, Joint.L_HIP, Joint.R_HIP]
const LIMBS: Array[Joint] = [Joint.L_HAND, Joint.R_HAND, Joint.L_FOOT, Joint.R_FOOT]
const COUNT := 12
const NOBODY := -1

const GRAVITY := 9.81
const STEP := 1.0 / 120.0
const ROUNDS := 8
## Speed kept per step in the air, and while held (it comes to rest sooner).
const AIR := 0.998
const AIR_HELD := 0.986
const FLOOR_FRICTION := 0.82
const BOUNCE := 0.12
## Distance of the points from the floor (shares of the body height).
const RADIUS := 0.025
const HEAD_RADIUS := 0.07
const TRUNK_RADIUS := 0.06
## Stays this close to its depth, so it does not turn away from the camera.
const DEPTH := 0.22
## How fast the hand draws the grabbed point to itself (1/s).
const GRIP_FOLLOW := 14.0
## Struggling while held: pause between two kicks (s), strength (m/s).
const KICK_PAUSE := Vector2(0.9, 2.6)
const KICK_SPEED := 1.1

var pos := PackedVector3Array()
## Floor and side walls (world).
var floor_y: float = -INF
var walls := Vector2(-INF, INF)
## Point that is held and where the hand is.
var held: int = NOBODY
var hand := Vector3.ZERO

var _height: float
var _arm: Vector2
var _leg: Vector2
var _prev := PackedVector3Array()
## [a, b, shortest, longest]
var _sticks: Array[Vector4] = []
var _radius := PackedFloat32Array()
var _carry: float = 0.0
var _kick_in: float = 1.0
var _rng := RandomNumberGenerator.new()


## `rest`: the points of the standing body, `now`: where they are, both in
## world units. `arm`/`leg`: length of the upper and lower part.
func _init(rest: PackedVector3Array, now: PackedVector3Array, velocity: Vector3, height: float, arm: Vector2, leg: Vector2) -> void:
	_height = height
	_arm = arm
	_leg = leg
	pos = now.duplicate()
	_prev = now.duplicate()
	for i: int in COUNT:
		_prev[i] -= velocity * STEP
		_radius.append(TRUNK_RADIUS * height if i in TRUNK else RADIUS * height)
	_radius[Joint.HEAD_TOP] = HEAD_RADIUS * height
	_radius[Joint.NECK] = HEAD_RADIUS * height
	for i: int in TRUNK.size():
		for j: int in range(i + 1, TRUNK.size()):
			_fix(rest, TRUNK[i], TRUNK[j], 1.0, 1.0)
	_fix(rest, Joint.NECK, Joint.HEAD_TOP, 1.0, 1.0)
	_fix(rest, Joint.CHEST, Joint.HEAD_TOP, 0.82, 1.04)
	var arm_span: float = arm.x + arm.y
	var leg_span: float = leg.x + leg.y
	_sticks.append(Vector4(Joint.L_SHOULDER, Joint.L_HAND, arm_span * 0.4, arm_span * 0.995))
	_sticks.append(Vector4(Joint.R_SHOULDER, Joint.R_HAND, arm_span * 0.4, arm_span * 0.995))
	_sticks.append(Vector4(Joint.L_HIP, Joint.L_FOOT, leg_span * 0.5, leg_span * 0.995))
	_sticks.append(Vector4(Joint.R_HIP, Joint.R_FOOT, leg_span * 0.5, leg_span * 0.995))
	# Legs and arms do not pass through each other or the body.
	_sticks.append(Vector4(Joint.L_FOOT, Joint.R_FOOT, height * 0.09, INF))
	for hand_joint: Joint in [Joint.L_HAND, Joint.R_HAND]:
		_sticks.append(Vector4(hand_joint, Joint.HIPS, height * 0.12, INF))
		_sticks.append(Vector4(hand_joint, Joint.CHEST, height * 0.12, INF))


func _fix(rest: PackedVector3Array, a: Joint, b: Joint, shortest: float, longest: float) -> void:
	var d: float = rest[a].distance_to(rest[b])
	_sticks.append(Vector4(a, b, d * shortest, d * longest))


func grab(joint: Joint, at: Vector3) -> void:
	held = joint
	hand = at


func let_go() -> void:
	held = NOBODY


## Moves everything without giving it speed.
func shift(by: Vector3) -> void:
	for i: int in COUNT:
		pos[i] += by
		_prev[i] += by


func step(delta: float) -> void:
	_carry = minf(_carry + maxf(delta, 0.0), 0.1)
	while _carry >= STEP:
		_carry -= STEP
		_integrate()
		for _i: int in ROUNDS:
			_relax()
		if held != NOBODY:
			_struggle()


func _integrate() -> void:
	var keep: float = AIR if held == NOBODY else AIR_HELD
	var fall := Vector3(0.0, -GRAVITY * STEP * STEP, 0.0)
	for i: int in COUNT:
		var p: Vector3 = pos[i]
		pos[i] = p + (p - _prev[i]) * keep + fall
		_prev[i] = p
	if held != NOBODY:
		pos[held] = _prev[held].lerp(hand, 1.0 - exp(-GRIP_FOLLOW * STEP))
	# Turns back to the camera: left and right side at the same depth.
	for pair: Array in [[Joint.L_SHOULDER, Joint.R_SHOULDER], [Joint.L_HIP, Joint.R_HIP]]:
		var a: int = pair[0]
		var b: int = pair[1]
		var turn: float = (pos[a].z - pos[b].z) * 0.012
		pos[a].z -= turn
		pos[b].z += turn


func _relax() -> void:
	var grip: Vector3 = pos[held] if held != NOBODY else Vector3.ZERO
	for stick: Vector4 in _sticks:
		var a: int = int(stick.x)
		var b: int = int(stick.y)
		var span: Vector3 = pos[b] - pos[a]
		var d: float = span.length()
		var goal: float = clampf(d, stick.z, stick.w)
		if goal == d or d < 0.000001:
			continue
		var fix: Vector3 = span * ((d - goal) / d)
		if a == held:
			pos[b] -= fix
		elif b == held:
			pos[a] += fix
		else:
			pos[a] += fix * 0.5
			pos[b] -= fix * 0.5
	for i: int in COUNT:
		_keep_inside(i)
	if held != NOBODY:
		pos[held] = grip


func _keep_inside(i: int) -> void:
	var p: Vector3 = pos[i]
	var q: Vector3 = _prev[i]
	var lowest: float = floor_y + _radius[i]
	if p.y < lowest:
		var down: float = p.y - q.y
		p.y = lowest
		q.y = p.y + down * BOUNCE
		q.x = p.x - (p.x - q.x) * FLOOR_FRICTION
		q.z = p.z - (p.z - q.z) * FLOOR_FRICTION
	if p.x < walls.x or p.x > walls.y:
		p.x = clampf(p.x, walls.x, walls.y)
		q.x = p.x
	p.z = clampf(p.z, -DEPTH * _height, DEPTH * _height)
	pos[i] = p
	_prev[i] = q


## A free arm or leg kicks now and then, so it does not hang there lifeless.
func _struggle() -> void:
	_kick_in -= STEP
	if _kick_in > 0.0:
		return
	_kick_in = _rng.randf_range(KICK_PAUSE.x, KICK_PAUSE.y)
	var limb: int = LIMBS[_rng.randi_range(0, LIMBS.size() - 1)]
	if limb != held:
		_prev[limb] -= Vector3(_rng.randf_range(-1.0, 1.0), _rng.randf_range(0.0, 0.6), _rng.randf_range(0.0, 0.7)) * KICK_SPEED * STEP


## Speed of the whole body.
func velocity() -> Vector3:
	return (pos[Joint.HIPS] - _prev[Joint.HIPS]) / STEP


## Fastest point.
func speed() -> float:
	var fastest: float = 0.0
	for i: int in COUNT:
		fastest = maxf(fastest, pos[i].distance_to(_prev[i]) / STEP)
	return fastest


## x = left, y = up (hips to neck), z = front of the trunk.
func frame() -> Basis:
	return frame_of(pos)


static func frame_of(points: PackedVector3Array) -> Basis:
	var up: Vector3 = (points[Joint.NECK] - points[Joint.HIPS]).normalized()
	var left: Vector3 = points[Joint.L_HIP] - points[Joint.R_HIP]
	left = (left - up * left.dot(up)).normalized()
	return Basis(left, up, left.cross(up).normalized())


func knee(is_left: bool) -> Vector3:
	var from: Vector3 = pos[Joint.L_HIP if is_left else Joint.R_HIP]
	var to: Vector3 = pos[Joint.L_FOOT if is_left else Joint.R_FOOT]
	return _above_floor(hinge(from, to, _leg.x, _leg.y, frame().z))


func elbow(is_left: bool) -> Vector3:
	var body: Basis = frame()
	var from: Vector3 = pos[Joint.L_SHOULDER if is_left else Joint.R_SHOULDER]
	var to: Vector3 = pos[Joint.L_HAND if is_left else Joint.R_HAND]
	return _above_floor(hinge(from, to, _arm.x, _arm.y, body.x * (0.4 if is_left else -0.4) - body.z))


func _above_floor(p: Vector3) -> Vector3:
	return Vector3(p.x, maxf(p.y, floor_y + RADIUS * _height), p.z)


## Middle joint between `from` and `to` of two bones with lengths `a` and `b`,
## bent towards `hint`.
static func hinge(from: Vector3, to: Vector3, a: float, b: float, hint: Vector3) -> Vector3:
	var span: Vector3 = to - from
	var d: float = clampf(span.length(), absf(a - b) + 0.000001, a + b - 0.000001)
	var dir: Vector3 = span.normalized() if span.length() > 0.000001 else Vector3.DOWN
	var along: float = (a * a - b * b + d * d) / (2.0 * d)
	var side: Vector3 = hint - dir * hint.dot(dir)
	side = side.normalized() if side.length() > 0.000001 else Vector3.BACK
	return from + dir * along + side * sqrt(maxf(a * a - along * along, 0.0))
