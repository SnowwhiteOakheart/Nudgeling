class_name MoodPosture
extends RefCounted
## How the mood shows in the idle posture: bent or upright, swaying, a tilted
## or nodding head and what the hands do. Added on top of the idle clip, so
## every humanoid model gets the variants without further animations.
##
## Moods fade into each other; angles in radians, hand positions like in
## `GesturePose` (skeleton space, distances in body heights).

enum Hands { FREE, BEHIND, ON_HIP, CROSSED }

## Seconds for the way from one mood to the next.
const FADE_TIME := 1.6
## Rest: [slump, sway, sway frequency, head nod, head tilt, clip speed, hands].
const MOODS := {
	&"cheerful": [-0.03, 0.022, 0.32, -0.02, 0.05, 1.0, Hands.FREE],
	&"playful": [-0.02, 0.06, 0.55, -0.02, 0.09, 1.2, Hands.BEHIND],
	&"excited": [-0.05, 0.045, 0.95, -0.05, 0.04, 1.5, Hands.FREE],
	&"calm": [0.0, 0.012, 0.18, 0.0, 0.03, 0.9, Hands.FREE],
	&"sleepy": [0.15, 0.03, 0.12, 0.14, 0.05, 0.55, Hands.FREE],
	&"bored": [0.08, 0.02, 0.14, 0.05, 0.13, 0.7, Hands.ON_HIP],
	&"grumpy": [0.03, 0.008, 0.2, 0.08, -0.03, 0.8, Hands.CROSSED],
}
## The sleepy head sinks for this long, then jerks up again.
const NOD_PERIOD := 7.5
const NOD_DEPTH := 0.24

## Forward bend of the spine and tilt to the side.
var bend: float = 0.0
var roll: float = 0.0
## Extra head rotation (x = nod down, z = tilt).
var head := Vector3.ZERO
## Speed of the idle clip.
var clip_speed: float = 1.0
## Pose of the hands and how far they are in it.
var hands: Hands = Hands.FREE
var hand_weight: float = 0.0

var _mood: StringName = &"calm"
var _values := PackedFloat32Array([0.0, 0.012, 0.18, 0.0, 0.03, 0.9])
var _sleepiness: float = 0.0
var _time: float = 0.0
var _phase: float = 0.0


func set_mood(label: StringName) -> void:
	_mood = label if MOODS.has(label) else &"calm"


## `hands_free`: nothing else uses the arms right now.
func update(delta: float, hands_free: bool) -> void:
	_time += delta
	var goal: Array = MOODS[_mood]
	var share: float = 1.0 - exp(-3.0 * delta / FADE_TIME)
	for i: int in _values.size():
		_values[i] = lerpf(_values[i], float(goal[i]), share)
	_sleepiness = lerpf(_sleepiness, 1.0 if _mood == &"sleepy" else 0.0, share)
	# The phase is summed up: a new frequency must not make the body jump.
	_phase = fposmod(_phase + delta * _values[2] * TAU, TAU)
	var swing: float = sin(_phase)
	bend = _values[0]
	roll = _values[1] * swing
	# The head stays upright against the sway and leans to one side for a while.
	var side: float = sin(_time * 0.21) + 0.4 * sin(_time * 0.53)
	head = Vector3(
		_values[3] + NOD_DEPTH * _sleepiness * nod(fposmod(_time, NOD_PERIOD) / NOD_PERIOD),
		0.0,
		_values[4] * clampf(side, -1.0, 1.0) - roll * 0.6)
	clip_speed = _values[5]
	_update_hands(delta, int(goal[6]) as Hands if hands_free else Hands.FREE)


## Lets go of one pose before taking the next.
func _update_hands(delta: float, wanted: Hands) -> void:
	if wanted == hands and hands != Hands.FREE:
		hand_weight = minf(hand_weight + delta / 0.8, 1.0)
		return
	hand_weight = maxf(hand_weight - delta / 0.4, 0.0)
	if hand_weight <= 0.0:
		hands = wanted


## Falling asleep on its feet: sinks slowly, jerks up, stays up a while.
static func nod(share: float) -> float:
	return smoothstep(0.3, 0.86, share) * (1.0 - smoothstep(0.86, 0.91, share))


## Is this hand part of the pose?
static func uses_hand(pose: Hands, is_left: bool) -> bool:
	return pose == Hands.BEHIND or pose == Hands.CROSSED or (pose == Hands.ON_HIP and not is_left)


static func hand_target(pose: Hands, is_left: bool, hips: Vector3, height: float) -> Vector3:
	var out: float = 1.0 if is_left else -1.0
	match pose:
		Hands.BEHIND:
			return hips + Vector3(out * 0.025, 0.03, -0.1) * height
		Hands.ON_HIP:
			return hips + Vector3(out * 0.105, 0.045, 0.02) * height
		Hands.CROSSED:
			return hips + Vector3(-out * 0.04, 0.15 if is_left else 0.14, 0.1 if is_left else 0.125) * height
	return hips


static func elbow_pole(pose: Hands, is_left: bool) -> Vector3:
	var out: float = 1.0 if is_left else -1.0
	match pose:
		Hands.ON_HIP:
			return Vector3(out, 0.0, -0.35)
		Hands.BEHIND:
			return Vector3(out * 0.8, 0.0, -0.6)
	return Vector3(out * 0.4, -1.0, -0.4)
