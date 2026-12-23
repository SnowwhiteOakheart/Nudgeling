class_name Hearts
extends Control
## Small hearts that rise from where the avatar is petted. Pure decoration:
## never clickable, limited in number, no work while none is visible.

const LIFE_S := 1.3
const MAX_HEARTS := 12
const RISE_PX := 85.0
const SIZE_PX := 11.0
const COLOR := Color(1.0, 0.42, 0.56)

## Each: at (Vector2), age, sway phase, scale.
var _hearts: Array[Dictionary] = []


func _init() -> void:
	mouse_filter = Control.MOUSE_FILTER_IGNORE


func _ready() -> void:
	# Before that Godot turns it on again.
	set_process(count() > 0)


## A few hearts around `at` (pixels in the window).
func burst(at: Vector2, amount: int = 3) -> void:
	for i: int in amount:
		if _hearts.size() >= MAX_HEARTS:
			break
		_hearts.append({
			"at": at + Vector2(randf_range(-28.0, 28.0), randf_range(-12.0, 8.0)),
			# Not all at once.
			"age": -0.12 * i,
			"phase": randf() * TAU,
			"scale": randf_range(0.7, 1.2),
		})
	set_process(true)


func count() -> int:
	return _hearts.size()


func _process(delta: float) -> void:
	for heart: Dictionary in _hearts:
		heart["age"] = float(heart["age"]) + delta
	_hearts = _hearts.filter(func(heart: Dictionary) -> bool: return float(heart["age"]) < LIFE_S)
	queue_redraw()
	if _hearts.is_empty():
		set_process(false)


func _draw() -> void:
	for heart: Dictionary in _hearts:
		var t: float = float(heart["age"]) / LIFE_S
		if t < 0.0:
			continue
		var at: Vector2 = heart["at"]
		at += Vector2(sin(float(heart["phase"]) + t * 5.0) * 7.0, -RISE_PX * t)
		# Pops up quickly, fades at the end.
		var size_px: float = SIZE_PX * float(heart["scale"]) * minf(t * 6.0, 1.0)
		var points: PackedVector2Array = shape(at, size_px)
		if points.is_empty():
			continue
		var color := Color(COLOR, clampf((1.0 - t) * 2.5, 0.0, 1.0))
		draw_colored_polygon(points, color)
		points.append(points[0])
		draw_polyline(points, Color(1.0, 1.0, 1.0, color.a * 0.9), 1.5, true)


## Outline of a heart around `at`; empty if it would be too small to draw.
static func shape(at: Vector2, half_width: float) -> PackedVector2Array:
	var points := PackedVector2Array()
	if half_width < 0.5:
		return points
	var steps: int = 24
	for i: int in steps:
		var a: float = TAU * i / steps
		var x: float = 16.0 * pow(sin(a), 3.0)
		var y: float = 13.0 * cos(a) - 5.0 * cos(2.0 * a) - 2.0 * cos(3.0 * a) - cos(4.0 * a)
		points.append(at + Vector2(x, -y) * half_width / 16.0)
	return points
