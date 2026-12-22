class_name CarryPhysics
extends RefCounted
## The avatar's body while the user carries or drops it: feet in desktop
## pixels, thrown with the speed of the mouse, falling onto the desktop floor.
## Based on OtakuSoul's `figure/body.gd` (without window edges as platforms).

const GRAVITY := 2600.0
const MAX_FALL := 2400.0
const MAX_THROW := 1800.0
const AIR_DRAG := 0.6
## The feet keep this distance from the screen's left and right border.
const SIDE_MARGIN := 40.0
## How quickly the throw speed follows the mouse (1/s).
const VELOCITY_FOLLOW := 18.0

var feet: Vector2 = Vector2.ZERO
var velocity: Vector2 = Vector2.ZERO
## Highest point since the last drop (desktop y).
var drop_from: float = 0.0


## Follows the mouse while held.
func hold(target: Vector2, area: Rect2, floor_y: float, delta: float) -> void:
	var before: Vector2 = feet
	feet = Vector2(_clamp_x(target.x, area), clampf(target.y, area.position.y, floor_y))
	if delta > 0.0:
		var speed: Vector2 = (feet - before) / delta
		velocity = velocity.lerp(speed, 1.0 - exp(-VELOCITY_FOLLOW * delta)).limit_length(MAX_THROW)
	drop_from = feet.y


## One step of free fall; true when the feet reach the floor.
func fall(area: Rect2, floor_y: float, delta: float) -> bool:
	velocity.y = minf(velocity.y + GRAVITY * delta, MAX_FALL)
	velocity.x *= pow(1.0 - AIR_DRAG, delta)
	feet += velocity * delta
	feet.x = _clamp_x(feet.x, area)
	drop_from = minf(drop_from, feet.y)
	if feet.y < floor_y:
		return false
	feet.y = floor_y
	velocity = Vector2.ZERO
	return true


## Height of the last fall in pixels.
func drop_height() -> float:
	return maxf(feet.y - drop_from, 0.0)


func _clamp_x(x: float, area: Rect2) -> float:
	return clampf(x, area.position.x + SIDE_MARGIN, area.end.x - SIDE_MARGIN)
