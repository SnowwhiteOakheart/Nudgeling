class_name GesturePose
extends RefCounted
## Timeline and geometry of the avatar's gestures: how long each takes, how far
## the hands are in the pose and where they go. Positions are in skeleton
## space (model faces +Z, its left side is +X), distances in body heights.
## Ported from OtakuSoul (`handTimeline.ts`, `VrmViewer.tsx`).

## Gesture (protocol name) -> duration in seconds.
const DURATIONS := {
	&"wave": 2.3,
	&"stretch": 2.8,
	&"cheer": 1.3,
	&"flinch": 0.9,
	&"sulk": 3.4,
	&"nuzzle": 3.0,
	&"yawn": 2.1,
	&"rub_eyes": 2.6,
	&"bow": 2.8,
	&"heart": 3.4,
	&"think": 2.8,
	&"sigh": 2.4,
	&"dance": 6.0,
	&"rock": 3.4,
	&"paper": 3.4,
	&"scissors": 3.4,
	&"eat": 3.4,
	&"raise_right_arm": 5.2,
	&"raise_left_arm": 5.2,
	&"raise_arms": 5.2,
	&"point_left": 3.2,
	&"point_right": 3.2,
	&"nod": 1.65,
	&"shake_head": 1.86,
	&"clap": 2.5,
	&"shrug": 2.2,
	&"crouch": 3.0,
	&"jump": 2.1,
	&"turn_around": 1.8,
}
## Eating (stage only): when the bites are taken.
const BITES_S: Array[float] = [0.75, 1.55, 2.35]
## The mouth opens this long before a bite and shuts this fast.
const MOUTH_OPENS_S := 0.22
const MOUTH_SHUTS_S := 0.08
const CHEWS_PER_S := 2.2
## Rock-paper-scissors: three beats with the fist, then the hand is shown.
const HAND_GAME: Array[StringName] = [&"rock", &"paper", &"scissors"]
const BEAT_S := 0.45
const RIGHT_HAND_ONLY: Array[StringName] = [&"wave", &"yawn", &"rub_eyes", &"bow", &"think", &"rock", &"paper", &"scissors", &"eat", &"raise_right_arm", &"point_left"]
## The avatar faces the user: its left hand is on the right of the screen.
const LEFT_HAND_ONLY: Array[StringName] = [&"raise_left_arm", &"point_right"]
const NO_HANDS: Array[StringName] = [&"nuzzle", &"sigh", &"dance", &"nod", &"shake_head", &"turn_around"]
## Poses with the elbows out to the sides instead of down and back.
const ELBOWS_OUT: Array[StringName] = [&"stretch", &"heart"]
const ARMS_UP: Array[StringName] = [&"raise_right_arm", &"raise_left_arm", &"raise_arms"]
## Need the floor below the feet; sitting it cheers instead.
const STANDING_ONLY: Array[StringName] = [&"dance", &"crouch", &"jump", &"turn_around"]
## Turns to the user first.
const FACES_USER: Array[StringName] = [
	&"raise_right_arm", &"raise_left_arm", &"raise_arms", &"point_left", &"point_right", &"nod", &"shake_head",
	&"clap", &"shrug", &"crouch", &"jump", &"turn_around",
]
## An arm swings sideways from hanging down to straight up or to the side
## (radians above the horizontal) within this long.
const ARM_DOWN := -1.3
const ARM_UP := 1.3
const ARM_SWING_S := 0.75
## Three times each, see their durations.
const NOD_S := 0.55
const SHAKE_S := 0.62
const CLAPS := 6
const CLAP_S := 0.3
const CLAPS_FROM_S := 0.35
## One hop: winds up, is in the air from x to y, lands softly.
const HOPS := 2
const HOP_S := 1.05
const HOP_AIR := Vector2(0.28, 0.78)
const HOP_HEIGHT := 0.28


static func is_known(kind: StringName) -> bool:
	return DURATIONS.has(kind)


static func duration(kind: StringName) -> float:
	return float(DURATIONS.get(kind, 0.0))


static func uses_hand(kind: StringName, is_left: bool) -> bool:
	if NO_HANDS.has(kind) or not is_known(kind):
		return false
	return not (RIGHT_HAND_ONLY if is_left else LEFT_HAND_ONLY).has(kind)


## How far the pose is taken at `t` (0 resting, 1 there): eased in and out.
static func weight(kind: StringName, t: float) -> float:
	var total: float = duration(kind)
	if t <= 0.0 or t >= total:
		return 0.0
	var rise: float = 0.4
	var fall: float = 0.4
	match kind:
		&"flinch":
			rise = 0.1
			fall = 0.5
		&"cheer":
			rise = 0.1
		&"stretch", &"nuzzle":
			rise = 0.7
			fall = 0.6
		&"rub_eyes":
			rise = 0.7
		&"yawn", &"clap":
			rise = 0.3
		&"raise_right_arm", &"raise_left_arm", &"raise_arms", &"point_left", &"point_right":
			rise = 0.25
			fall = 0.25
		&"nod", &"shake_head", &"jump", &"turn_around":
			rise = 0.15
			fall = 0.2
	return minf(smoothstep(0.0, rise, t), smoothstep(0.0, fall, total - t))


## Bow: down, held a moment, up again (0..1).
static func bow_bend(t: float) -> float:
	return smoothstep(0.25, 0.95, t) * (1.0 - smoothstep(1.75, 2.5, t))


## Sigh: the chest rises breathing in (to 1), sinks breathing out (to -1).
static func sigh_lift(t: float) -> float:
	return smoothstep(0.0, 0.9, t) - 2.0 * smoothstep(1.0, 1.8, t) + smoothstep(1.9, 2.4, t)


## Whether the counting is over and the hand is out.
static func shows_hand(t: float) -> bool:
	return t >= 3.0 * BEAT_S


## Share of the food that is left while eating.
static func food_left(t: float) -> float:
	var left: float = 1.0
	for bite: float in BITES_S:
		left -= 0.33 * smoothstep(bite, bite + MOUTH_SHUTS_S, t)
	return maxf(left, 0.0)


## How far the mouth is open while eating: wide before a bite, then chewing.
static func eating_mouth(t: float) -> float:
	var last: float = -1.0
	for bite: float in BITES_S:
		if t >= bite - MOUTH_OPENS_S and t < bite:
			return 0.75 * smoothstep(bite - MOUTH_OPENS_S, bite, t)
		if t >= bite:
			last = bite
	if last < 0.0:
		return 0.0
	var chewing: float = 0.08 + 0.2 * absf(sin(PI * CHEWS_PER_S * (t - last)))
	var shut: float = lerpf(0.75, chewing, smoothstep(0.0, MOUTH_SHUTS_S, t - last))
	return shut * (1.0 - smoothstep(2.9, 3.1, t))


## Height of the feet above the floor in body heights.
static func hop(kind: StringName, t: float) -> float:
	if kind != &"jump" or t <= 0.0 or t >= HOPS * HOP_S:
		return 0.0
	var share: float = clampf(inverse_lerp(HOP_AIR.x, HOP_AIR.y, fmod(t, HOP_S)), 0.0, 1.0)
	return HOP_HEIGHT * 4.0 * share * (1.0 - share)


## How far the knees are bent, see `AvatarRig.set_crouch()`.
static func squat(kind: StringName, t: float) -> float:
	if t <= 0.0 or t >= duration(kind):
		return 0.0
	match kind:
		&"crouch":
			return 1.45 * smoothstep(0.1, 0.9, t) * (1.0 - smoothstep(2.0, 2.9, t))
		&"jump":
			var now: float = fmod(t, HOP_S)
			var winds_up: float = 0.8 * smoothstep(0.0, 0.2, now) * (1.0 - smoothstep(0.2, HOP_AIR.x + 0.04, now))
			var lands: float = 0.6 * smoothstep(HOP_AIR.y - 0.04, HOP_AIR.y + 0.07, now) * (1.0 - smoothstep(HOP_AIR.y + 0.08, HOP_S, now))
			# The legs are drawn up a little in the air.
			return maxf(maxf(winds_up, lands), 0.35 * hop(kind, t) / HOP_HEIGHT)
	return 0.0


## Turn around its own axis on top of the facing, radians; ends at a full turn.
static func turn(kind: StringName, t: float) -> float:
	return TAU * smoothstep(0.1, 1.7, t) if kind == &"turn_around" else 0.0


## Side of the screen it points at: -1 left, 1 right, 0 = it does not point.
static func pointing_side(kind: StringName) -> float:
	match kind:
		&"point_left":
			return -1.0
		&"point_right":
			return 1.0
	return 0.0


## How far the shoulders are raised, radians.
static func shoulder_lift(kind: StringName, t: float) -> float:
	if kind == &"shrug":
		return 0.24 * weight(kind, t)
	return 0.3 * arm_swing(kind, t) if ARMS_UP.has(kind) else 0.0


## An arm on its way from hanging (0) to where it is held (1) and back.
static func arm_swing(kind: StringName, t: float) -> float:
	return smoothstep(0.0, ARM_SWING_S, t) * smoothstep(0.0, ARM_SWING_S, duration(kind) - t)


## Distance between the clapping hands, 1 = widest.
static func clap_gap(t: float) -> float:
	var claps: float = clampf((t - CLAPS_FROM_S) / CLAP_S, 0.0, CLAPS)
	return 0.5 + 0.5 * cos(claps * TAU)


## Where the fingers and the palm point (skeleton space); empty = the hand
## stays as the arm holds it.
static func hand_aim(kind: StringName, is_left: bool, t: float) -> Array[Vector3]:
	var out: float = 1.0 if is_left else -1.0
	match kind:
		&"raise_right_arm", &"raise_left_arm", &"raise_arms":
			var angle: float = lerpf(ARM_DOWN, ARM_UP, arm_swing(kind, t))
			return [Vector3(out * cos(angle), sin(angle), 0.0), Vector3(-out * 0.2, -0.2, 1.0)]
		&"point_left", &"point_right":
			var angle: float = lerpf(ARM_DOWN, 0.0, arm_swing(kind, t))
			return [Vector3(out * cos(angle), sin(angle), 0.0), Vector3(-out * 0.2, -1.0, 0.4)]
		&"clap":
			return [Vector3(-out * 0.1, 0.75, 0.65), Vector3(-out, 0.0, 0.0)]
		&"shrug":
			return [Vector3(out, -0.1, 0.5), Vector3(0.0, 0.9, 0.5)]
	return []


## Hand target in skeleton space; `height` = body height in skeleton units.
static func hand_target(kind: StringName, is_left: bool, t: float, head: Vector3, hips: Vector3, height: float) -> Vector3:
	var out: float = 1.0 if is_left else -1.0
	match kind:
		&"wave":
			return head + Vector3(out * (0.2 + 0.04 * sin(t * TAU * 2.2)), 0.09, 0.06) * height
		&"stretch":
			return head + Vector3(out * 0.06, 0.24, 0.0) * height
		&"heart":
			return head + Vector3(out * 0.035, 0.17, 0.03) * height
		&"cheer":
			return hips + Vector3(out * 0.09, 0.27, 0.11) * height
		&"flinch":
			return hips + Vector3(out * 0.05, 0.19, 0.11) * height
		&"sulk":
			return hips + Vector3(-out * 0.04, 0.15 if is_left else 0.14, 0.1 if is_left else 0.125) * height
		&"yawn":
			return head + Vector3(0.0, -0.012, 0.08) * height
		&"rock", &"paper", &"scissors":
			# Down on every beat, then held out to the user.
			var up: float = 0.0 if shows_hand(t) else 0.07 * absf(cos(t / BEAT_S * PI))
			return hips + Vector3(out * 0.07, 0.2 + up, 0.17) * height
		&"eat":
			return head + Vector3(out * 0.03, -0.1, 0.1) * height
		&"think":
			return head + Vector3(out * 0.01, -0.065, 0.07) * height
		&"rub_eyes":
			var circle: float = t * 13.0
			return head + Vector3(out * 0.035 + 0.007 * cos(circle), 0.022 + 0.006 * sin(circle), 0.075) * height
		&"bow":
			var bent: float = bow_bend(t)
			return hips + Vector3(0.02, 0.21 - 0.05 * bent, 0.09 + 0.08 * bent) * height
		&"raise_right_arm", &"raise_left_arm", &"raise_arms":
			return _swung(out, lerpf(ARM_DOWN, ARM_UP, arm_swing(kind, t)), head, height)
		&"point_left", &"point_right":
			return _swung(out, lerpf(ARM_DOWN, 0.02, arm_swing(kind, t)), head, height)
		&"clap":
			return hips + Vector3(out * (0.016 + 0.085 * clap_gap(t)), 0.16, 0.17) * height
		&"shrug":
			return hips + Vector3(out * 0.22, 0.17, 0.09) * height
		&"crouch":
			# On its knees.
			return hips + Vector3(out * 0.075, 0.03, 0.17) * height
		&"jump":
			# The arms swing up with the hop.
			var up: float = hop(kind, t) / HOP_HEIGHT
			return hips + Vector3(out * (0.15 + 0.09 * up), 0.02 + 0.22 * up, 0.04 + 0.03 * up) * height
	return hips


## Hand of a straight arm at `angle` above the horizontal, out of reach so
## that the elbow stays straight.
static func _swung(out: float, angle: float, head: Vector3, height: float) -> Vector3:
	return head + Vector3(out * (0.09 + 0.5 * cos(angle)), -0.07 + 0.5 * sin(angle), 0.05) * height


## Extra head rotation (x = nod down, y = turn, z = tilt), radians.
static func head_tilt(kind: StringName, t: float) -> Vector3:
	var w: float = weight(kind, t)
	match kind:
		&"nuzzle":
			return Vector3(-0.08, 0.0, 0.26) * w
		&"yawn", &"rub_eyes":
			return Vector3(0.14, 0.0, 0.0) * w
		&"think":
			return Vector3(0.1, 0.0, -0.08) * w
		&"eat":
			return Vector3(0.1, 0.0, 0.0) * w
		&"heart":
			return Vector3(-0.04, 0.0, 0.12) * w
		&"sulk":
			return Vector3(-0.06, 0.0, 0.06) * w
		&"bow":
			return Vector3(0.3 * bow_bend(t) * w, 0.0, 0.0)
		&"sigh":
			var lift: float = sigh_lift(t)
			return Vector3((-0.06 if lift > 0.0 else -0.16) * lift * w, 0.0, 0.0)
		&"nod":
			return Vector3(0.34 * (0.5 - 0.5 * cos(t / NOD_S * TAU)) * w, 0.0, 0.0)
		&"shake_head":
			return Vector3(0.0, 0.45 * sin(t / SHAKE_S * TAU) * w, 0.0)
		&"shrug":
			return Vector3(-0.04, 0.0, 0.2) * w
	return Vector3.ZERO


## Forward bend of the spine in radians (negative = leaning back).
static func spine_bend(kind: StringName, t: float) -> float:
	var w: float = weight(kind, t)
	match kind:
		&"stretch":
			return -0.18 * w * smoothstep(0.5, 1.3, t)
		&"flinch":
			return -0.12 * w
		&"sulk":
			return -0.05 * w
		&"bow":
			return 0.55 * bow_bend(t) * w
		&"sigh":
			return -0.06 * sigh_lift(t) * w
		&"crouch", &"jump":
			return 0.22 * squat(kind, t)
	return 0.0
