extends SceneTree
## Checks the pure behaviour modules (no model or window needed). Usage:
##   godot --headless --path stage --script res://tools/behaviour_test.gd
## Exits with code 1 if a check fails.

var _failed: int = 0
var _checks: int = 0


func _initialize() -> void:
	_test_strokes()
	_test_attention()
	_test_blinks()
	_test_breath()
	_test_gestures()
	_test_falling()
	_test_bubble_place()
	print("behaviour_test: %d checks, %d failed" % [_checks, _failed])
	quit(1 if _failed > 0 else 0)


func _check(ok: bool, what: String) -> void:
	_checks += 1
	if not ok:
		_failed += 1
		printerr("FAILED: ", what)


## Moves along `path` (one point every 40 ms); number of detected strokes.
func _strokes(detector: StrokeDetector, path: PackedVector2Array, start: float = 0.0) -> int:
	var hits: int = 0
	for i: int in path.size():
		if detector.move(path[i], start + i * 0.04):
			hits += 1
	return hits


func _wiggle(count: int, swing: float, axis: Vector2) -> PackedVector2Array:
	var path := PackedVector2Array()
	for i: int in count:
		path.append(Vector2(100, 100) + axis * swing * pingpong(i * 0.25, 1.0))
	return path


func _test_strokes() -> void:
	_check(_strokes(StrokeDetector.new(), _wiggle(24, 60.0, Vector2.RIGHT)) == 1, "sideways wiggle is one stroke")
	_check(_strokes(StrokeDetector.new(), _wiggle(24, 60.0, Vector2.DOWN)) == 1, "vertical wiggle is one stroke")
	_check(_strokes(StrokeDetector.new(), _wiggle(40, 20.0, Vector2.RIGHT)) == 0, "trembling is no stroke")
	var line := PackedVector2Array()
	for i: int in 40:
		line.append(Vector2(i * 10.0, 100.0))
	_check(_strokes(StrokeDetector.new(), line) == 0, "crossing the avatar is no stroke")
	var circle := PackedVector2Array()
	for i: int in 45:
		circle.append(Vector2.from_angle(i * 0.35) * 40.0)
	_check(_strokes(StrokeDetector.new(), circle) >= 1, "circling is a stroke")
	var detector := StrokeDetector.new()
	var total: int = _strokes(detector, _wiggle(24, 60.0, Vector2.RIGHT))
	total += _strokes(detector, _wiggle(24, 60.0, Vector2.RIGHT), 1.0)
	_check(total == 1, "cooldown after a stroke")


func _attention(seed_value: int) -> GazeAttention:
	var rng := RandomNumberGenerator.new()
	rng.seed = seed_value
	return GazeAttention.new(rng)


## Share of the time spent on `target` with the pointer resting far away.
func _share(target: GazeAttention.Target, talking: bool) -> float:
	var attention: GazeAttention = _attention(7)
	var hits: int = 0
	for i: int in 20000:
		attention.see(i * 0.05, Vector2(3, 0), Vector2(3, 0))
		if attention.update(i * 0.05, talking) == target:
			hits += 1
	return hits / 20000.0


func _test_attention() -> void:
	var attention: GazeAttention = _attention(1)
	attention.see(0.0, Vector2(0.3, 0), Vector2.ZERO)
	attention.see(0.1, Vector2(0.3, 0), Vector2(0.05, 0))
	_check(attention.update(0.1, false) == GazeAttention.Target.POINTER, "a near moving pointer catches the eye")
	attention = _attention(1)
	attention.see(0.0, Vector2(4, 0), Vector2.ZERO)
	attention.see(0.1, Vector2(4, 0), Vector2(0.05, 0))
	_check(attention.target != GazeAttention.Target.POINTER, "slow far movement does not")
	attention.see(0.2, Vector2(4, 0), Vector2(0.5, 0))
	_check(attention.target == GazeAttention.Target.POINTER, "brisk far movement does")
	_check(_share(GazeAttention.Target.POINTER, false) < 0.4, "does not stare at a resting pointer")
	_check(_share(GazeAttention.Target.USER, true) > 0.7, "looks at the user while talking")


func _test_blinks() -> void:
	var rng := RandomNumberGenerator.new()
	rng.seed = 3
	var blinker := Blinker.new(rng)
	var count: int = 0
	var closed: bool = false
	for i: int in 6000:
		var weight: float = blinker.update(i * 0.01)
		if weight > 0.5 and not closed:
			count += 1
		closed = weight > 0.5
	_check(count >= 12 and count <= 30, "12-30 blinks a minute, got %d" % count)
	blinker = Blinker.new(rng)
	blinker.soon(0.1)
	blinker.update(0.1)
	_check(blinker.update(0.17) > 0.9, "soon() blinks now")


func _test_breath() -> void:
	_check(_breaths(0.0) >= 16 and _breaths(0.0) <= 18, "calm: about 17 breaths a minute")
	_check(_breaths(1.0) > 25, "exertion quickens the breath")


func _breaths(effort: float) -> int:
	var breathing := Breathing.new()
	var count: int = 0
	var last: float = 0.0
	for i: int in 6000:
		var breath: float = breathing.update(0.01, effort, 0.0)
		if last <= 0.0 and breath > 0.0:
			count += 1
		last = breath
	return count


func _test_gestures() -> void:
	for kind: StringName in GesturePose.DURATIONS.keys():
		var total: float = GesturePose.duration(kind)
		_check(GesturePose.weight(kind, 0.0) == 0.0 and GesturePose.weight(kind, total) == 0.0, "%s starts and ends at rest" % kind)
		_check(GesturePose.weight(kind, total * 0.45) > 0.95, "%s is fully taken" % kind)
	_check(not GesturePose.uses_hand(&"wave", true) and GesturePose.uses_hand(&"wave", false), "waves with the right hand")
	_check(not GesturePose.is_known(&"nope"), "unknown gestures are rejected")


func _test_falling() -> void:
	var area := Rect2(0, 0, 1920, 1080)
	var body := CarryPhysics.new()
	body.feet = Vector2(900, 1000)
	for i: int in 30:
		body.hold(Vector2(900 + i * 10, 500), area, 1040.0, 1.0 / 60.0)
	_check(body.velocity.x > 400.0, "a drag gives it a throw speed")
	var steps: int = 0
	while not body.fall(area, 1040.0, 1.0 / 60.0) and steps < 600:
		steps += 1
	_check(steps < 120 and body.feet.y == 1040.0, "lands on the floor within two seconds")
	_check(body.feet.x > 1190.0 and body.feet.x <= 1880.0, "flies on, but stays on screen")
	_check(body.drop_height() >= 540.0, "measures the fall")
	body.hold(Vector2(-500, 3000), area, 1040.0, 1.0 / 60.0)
	_check(body.feet == Vector2(CarryPhysics.SIDE_MARGIN, 1040.0), "cannot be dragged off the screen")


func _test_bubble_place() -> void:
	var area := Rect2(0, 0, 1000, 800)
	var bubble := Vector2(200, 60)
	var above: Vector2 = SpeechBubble.place(bubble, Rect2(400, 400, 100, 300), area)
	_check(above == Vector2(350, 330), "bubble sits centred above the head")
	for avatar: Rect2 in [Rect2(-20, 400, 100, 300), Rect2(950, 400, 100, 300), Rect2(900, 10, 100, 300), Rect2(0, -50, 100, 300)]:
		var rect := Rect2(SpeechBubble.place(bubble, avatar, area), bubble)
		_check(area.encloses(rect), "bubble stays on the screen for %s" % avatar)
