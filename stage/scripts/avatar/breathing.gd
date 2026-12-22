class_name Breathing
extends RefCounted
## Breath that follows what the body does: walking and being flung about make
## it faster and deeper (calming down takes a while), sleepiness slows it. The
## phase is integrated, so a change of pace never jumps.
## Ported from OtakuSoul (`proceduralBody.ts`).

## Calm breathing in rad/s: about 17 breaths a minute.
const RATE := 1.8
const EXERTION_RISE := 3.0
const EXERTION_FALL := 25.0

var _phase: float = 0.0
var _exertion: float = 0.0


## `effort` 0..1 (walking 0.45, flung about 1), `sleep` 0..1. Returns the
## breath: about -1 (out) .. 1 (in), beyond that when out of breath.
func update(delta: float, effort: float, sleep: float) -> float:
	var tau: float = EXERTION_RISE if effort > _exertion else EXERTION_FALL
	_exertion += (effort - _exertion) * minf(delta / tau, 1.0)
	_phase = fposmod(_phase + delta * RATE * (1.0 + 0.7 * _exertion) * (1.0 - 0.3 * sleep), TAU)
	return sin(_phase) * (1.0 + 0.9 * _exertion) * (1.0 + 0.3 * sleep)
