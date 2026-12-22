class_name Blinker
extends RefCounted
## Natural blinking: the lid drops fast and lifts slowly, gaps are uneven and a
## blink now and then comes twice. Ported from OtakuSoul (`avatarStage.ts`).

const DURATION := 0.2
## Share of the blink the lid takes to close.
const CLOSE_SHARE := 0.35
const DOUBLE_SHARE := 0.1
const DOUBLE_GAP := 0.12
## `soon()` is ignored this long after the last blink (seconds).
const RECENT := 0.8

var _rng: RandomNumberGenerator
var _next: float = 2.0
var _start: float = -1.0
var _last: float = -10.0


func _init(rng: RandomNumberGenerator = null) -> void:
	_rng = rng if rng != null else RandomNumberGenerator.new()


## Eyelid weight 0..1 at time `now` (seconds).
func update(now: float) -> float:
	if _start < 0.0 and now >= _next:
		_start = now
	if _start < 0.0:
		return 0.0
	var progress: float = (now - _start) / DURATION
	if progress < CLOSE_SHARE:
		return sin(progress / CLOSE_SHARE * PI * 0.5)
	if progress < 1.0:
		return cos((progress - CLOSE_SHARE) / (1.0 - CLOSE_SHARE) * PI * 0.5)
	_start = -1.0
	_last = now
	var r: float = _rng.randf()
	_next = now + (DOUBLE_GAP if r < DOUBLE_SHARE else 1.8 + 4.5 * r * r)
	return 0.0


## Asks for a blink now (people blink with a large shift of gaze).
func soon(now: float) -> void:
	if _start < 0.0 and now - _last > RECENT:
		_next = minf(_next, now)
