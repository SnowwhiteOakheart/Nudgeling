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
	_test_body_gestures()
	_test_falling()
	_test_bubble_place()
	_test_bubble_question()
	_test_layout()
	_test_space()
	_test_region()
	_test_posture()
	_test_ragdoll()
	_test_rope()
	# Nodes are only inside the tree once the main loop runs.
	await process_frame
	_test_fingers()
	_test_menu()
	_test_languages()
	_test_tic_tac_toe()
	_test_arkit()
	_test_hearts()
	_test_eating()
	_test_dance_length()
	_test_figures()
	_test_hide_and_seek()
	_test_avatar_on_two_screens()
	_test_sitting()
	_test_gestures_on_avatar()
	_test_window_trips()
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


## Arms, head, hops and turns on request.
func _test_body_gestures() -> void:
	var head := Vector3(0.0, 1.4, 0.0)
	var hips := Vector3(0.0, 0.85, 0.0)
	# Gesture -> [left hand, right hand].
	var hands: Dictionary[StringName, Array] = {
		&"raise_right_arm": [false, true], &"raise_left_arm": [true, false], &"raise_arms": [true, true],
		&"point_left": [false, true], &"point_right": [true, false], &"nod": [false, false], &"shake_head": [false, false],
		&"clap": [true, true], &"shrug": [true, true], &"crouch": [true, true], &"jump": [true, true], &"turn_around": [false, false],
	}
	for kind: StringName in hands:
		_check(GesturePose.is_known(kind) and GesturePose.duration(kind) >= 1.5, "%s is known" % kind)
		_check(GesturePose.uses_hand(kind, true) == hands[kind][0] and GesturePose.uses_hand(kind, false) == hands[kind][1], "%s uses the right hands" % kind)
		_check(FingerPose.curls(kind, 1.0).is_empty() != (hands[kind][0] or hands[kind][1]), "%s has fingers for its hands" % kind)
		var total: float = GesturePose.duration(kind)
		for t: float in [0.0, total]:
			_check(GesturePose.hop(kind, t) == 0.0 and GesturePose.squat(kind, t) == 0.0 and GesturePose.head_tilt(kind, t).is_zero_approx()
				and GesturePose.spine_bend(kind, t) == 0.0 and GesturePose.shoulder_lift(kind, t) == 0.0, "%s is at rest at %.1f" % [kind, t])
	var middle: float = GesturePose.duration(&"raise_arms") * 0.5
	for is_left: bool in [true, false]:
		var out: float = 1.0 if is_left else -1.0
		var up: Vector3 = GesturePose.hand_target(&"raise_arms", is_left, middle, head, hips, 1.6)
		_check(up.y > head.y + 0.3 and up.x * out > 0.12, "a raised hand is beside and above the head: %s" % up)
		var low: Vector3 = GesturePose.hand_target(&"raise_arms", is_left, 0.05, head, hips, 1.6)
		_check(low.y < hips.y and low.x * out > 0.12, "it starts hanging: %s" % low)
		_check(GesturePose.hand_aim(&"raise_arms", is_left, middle)[1].z > 0.9, "shows its palm")
		var beside: Vector3 = GesturePose.hand_target(&"shrug", is_left, 1.1, head, hips, 1.6)
		_check(beside.x * out > 0.3 and GesturePose.hand_aim(&"shrug", is_left, 1.1)[1].y > 0.5, "shrugs with the palms up")
	# The left of the screen is the avatar's right, -X.
	for kind: StringName in [&"point_left", &"point_right"] as Array[StringName]:
		var side: float = -1.0 if kind == &"point_left" else 1.0
		var at: Vector3 = GesturePose.hand_target(kind, side > 0.0, 1.6, head, hips, 1.6)
		_check(at.x * side > 0.8 and absf(at.y - head.y) < 0.2, "%s to the side: %s" % [kind, at])
		_check(GesturePose.pointing_side(kind) == side, "%s: looks there too" % kind)
		_check(GesturePose.hand_aim(kind, side > 0.0, 1.6)[0].x * side > 0.99, "%s with the finger" % kind)
	_check(GesturePose.pointing_side(&"wave") == 0.0, "waving is not pointing")
	var nods: int = _peaks(&"nod", func(t: float) -> float: return GesturePose.head_tilt(&"nod", t).x)
	_check(nods == 3, "nods three times, not %d" % nods)
	var shakes: int = _peaks(&"shake_head", func(t: float) -> float: return GesturePose.head_tilt(&"shake_head", t).y)
	_check(shakes == 3 and GesturePose.head_tilt(&"shake_head", 0.8).y * GesturePose.head_tilt(&"shake_head", 1.1).y < 0.0, "shakes its head to both sides, %d times" % shakes)
	var claps: int = _peaks(&"clap", func(t: float) -> float: return -GesturePose.hand_target(&"clap", true, t, head, hips, 1.6).x)
	_check(claps == 6, "claps six times, not %d" % claps)
	for i: int in 50:
		_check(GesturePose.hand_target(&"clap", true, i * 0.05, head, hips, 1.6).x > 0.02, "the hands do not cross")
	var hops: int = _peaks(&"jump", func(t: float) -> float: return GesturePose.hop(&"jump", t))
	_check(hops == 2, "hops twice, not %d times" % hops)
	for i: int in 2:
		var from: float = i * GesturePose.HOP_S
		var high: float = GesturePose.hop(&"jump", from + (GesturePose.HOP_AIR.x + GesturePose.HOP_AIR.y) * 0.5)
		_check(is_equal_approx(high, GesturePose.HOP_HEIGHT) and high >= 0.25 and high <= 0.3, "highest in the middle")
		_check(GesturePose.hop(&"jump", from + GesturePose.HOP_AIR.x) == 0.0 and GesturePose.hop(&"jump", from + GesturePose.HOP_AIR.y + 0.001) == 0.0, "back on the floor")
		_check(GesturePose.squat(&"jump", from + 0.2) > 0.6 and GesturePose.squat(&"jump", from + GesturePose.HOP_AIR.y + 0.07) > 0.4, "winds up and lands softly")
	_check(GesturePose.squat(&"crouch", 1.5) > 1.2 and GesturePose.hop(&"crouch", 1.5) == 0.0, "squats down")
	var last: float = 0.0
	for i: int in 37:
		var angle: float = GesturePose.turn(&"turn_around", i * 0.05)
		_check(angle >= last and angle - last < 0.4, "turns on evenly")
		last = angle
	_check(GesturePose.turn(&"turn_around", 0.0) == 0.0 and is_equal_approx(last, TAU), "one full turn")


## How often `value` of the time is highest for a moment.
func _peaks(kind: StringName, value: Callable) -> int:
	var count: int = 0
	var step: float = 0.01
	for i: int in range(1, int(GesturePose.duration(kind) / step)):
		var now: float = value.call(i * step)
		if now > float(value.call((i - 1) * step)) + 0.00001 and now >= float(value.call((i + 1) * step)) and now > float(value.call(0.0)) + 0.02:
			count += 1
	return count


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


func _test_bubble_question() -> void:
	var bubble := SpeechBubble.new()
	bubble._ready()
	var answers: Array = []
	bubble.answered.connect(func(id: int, accepted: bool) -> void: answers.append([id, accepted]))
	bubble.ask(3, "Darf ich?", 10_000)
	bubble.show_text("etwas anderes", 1000)
	_check(bubble._label.text == "Darf ich?", "other texts do not replace a question")
	bubble._answer(true)
	_check(answers.is_empty() and bubble.is_asking(), "a click right after popping up does not count")
	bubble._process(1.0)
	bubble._answer(true)
	bubble._answer(true)
	_check(answers == [[3, true]], "one answer per question")
	bubble.ask(4, "Und das?", 10_000)
	bubble.close_question(3)
	_check(bubble.is_asking(), "only its own question is closed")
	bubble.close_question(4)
	bubble._process(1.0)
	bubble._answer(true)
	_check(not bubble.visible and answers.size() == 1, "a closed question cannot be answered")
	bubble.ask(5, "Noch da?", 1000)
	bubble._process(1.5)
	_check(not bubble.is_asking() and answers.size() == 1, "no answer in time is no yes")
	bubble.free()


## A left hand along +X with bones rolled at random: a fist must bring every
## finger tip below the hand, an open hand leaves them straight.
func _test_fingers() -> void:
	var skel := Skeleton3D.new()
	root.add_child(skel)
	var hand: int = skel.add_bone("LeftHand")
	skel.set_bone_rest(hand, Transform3D(Basis.IDENTITY, Vector3(0.6, 1.4, 0.0)))
	var tips: Array[int] = []
	for finger: int in 5:
		var parent: int = hand
		var joints: Array[String] = FingerPose.THUMB_JOINTS if finger == 0 else FingerPose.JOINTS
		var at := Vector3(0.02 if finger == 0 else 0.09, 0.0, 0.05 - 0.02 * finger)
		for i: int in 4:
			var bone_name: String = "tip%d" % finger if i == 3 else "Left" + FingerPose.FINGERS[finger] + joints[i]
			var bone: int = skel.add_bone(bone_name)
			skel.set_bone_parent(bone, parent)
			var roll := Basis(Vector3(1.0, 2.0, finger - 1.5).normalized(), 0.7 * (i + 1))
			var global_rest := Transform3D(roll, skel.get_bone_global_rest(hand).origin + at)
			skel.set_bone_rest(bone, skel.get_bone_global_rest(parent).affine_inverse() * global_rest)
			at += Vector3(0.03, 0.0, 0.0)
			parent = bone
		tips.append(parent)
	skel.reset_bone_poses()
	FingerPose.apply(skel, true, FingerPose.FIST, 1.0)
	for finger: int in range(1, 5):
		var tip: Vector3 = skel.get_bone_global_pose(tips[finger]).origin
		var rest: Vector3 = skel.get_bone_global_rest(tips[finger]).origin
		_check(tip.y < rest.y - 0.01 and tip.x < rest.x - 0.05, "finger %d closes to the palm: %s" % [finger, tip - rest])
		_check(absf(tip.z - rest.z) < 0.001, "finger %d does not twist: %s" % [finger, tip - rest])
	FingerPose.apply(skel, true, FingerPose.OPEN, 1.0)
	var open_tip: Vector3 = skel.get_bone_global_pose(tips[1]).origin
	_check(open_tip.distance_to(skel.get_bone_global_rest(tips[1]).origin) < 0.012, "an open hand is straight: %s" % (open_tip - skel.get_bone_global_rest(tips[1]).origin))
	_check(FingerPose.curls(&"scissors", 0.5) == FingerPose.FIST and FingerPose.curls(&"scissors", 2.0) == FingerPose.SCISSORS, "counts with the fist first")
	_check(FingerPose.curls(&"dance", 1.0).is_empty(), "dancing leaves the fingers alone")
	_check(FingerPose.GESTURES.keys().all(GesturePose.is_known), "only known gestures")
	skel.free()


func _test_hearts() -> void:
	var hearts := Hearts.new()
	root.add_child(hearts)
	_check(not hearts.is_processing(), "no work without hearts")
	for i: int in 10:
		hearts.burst(Vector2(100.0, 100.0))
	_check(hearts.count() == Hearts.MAX_HEARTS, "limited number of hearts")
	_check(hearts.mouse_filter == Control.MOUSE_FILTER_IGNORE, "hearts are not clickable")
	for i: int in 60:
		hearts._process(0.05)
	_check(hearts.count() == 0 and not hearts.is_processing(), "hearts go away")
	_check(Hearts.shape(Vector2.ZERO, 0.1).is_empty(), "nothing to draw at the start")
	_check(Geometry2D.triangulate_polygon(Hearts.shape(Vector2.ZERO, 12.0)).size() > 0, "a drawable heart")
	hearts.free()


func _test_eating() -> void:
	var total: float = GesturePose.duration(&"eat")
	_check(GesturePose.food_left(0.0) == 1.0 and GesturePose.food_left(total) < 0.05, "the snack is eaten up")
	var before: float = 1.0
	for i: int in 69:
		var t: float = i * 0.05
		var left: float = GesturePose.food_left(t)
		var mouth: float = GesturePose.eating_mouth(t)
		_check(left <= before and mouth >= 0.0 and mouth <= 0.75, "eating at %.2f s" % t)
		before = left
	_check(GesturePose.eating_mouth(0.74) > 0.7, "opens its mouth for a bite")
	_check(GesturePose.eating_mouth(total) == 0.0, "shuts its mouth at the end")
	var meal := Meal.new()
	_check(not meal.visible and meal.mouse_filter == Control.MOUSE_FILTER_IGNORE, "a snack is not clickable")
	var eaten: Array[String] = []
	meal.eaten.connect(func(food: String) -> void: eaten.append(food))
	meal._food = "cake"
	meal._on_meal_over(false)
	_check(eaten.is_empty(), "an interrupted meal does not count")
	meal._food = "cake"
	meal._on_meal_over(true)
	meal._on_meal_over(true)
	_check(eaten == ["cake"], "a finished meal counts once")
	meal.free()


func _test_hide_and_seek() -> void:
	var layout: DesktopLayout = _two_screens()
	var places: Array[Vector2i] = HideAndSeek.places(layout)
	_check(places.size() == 2, "hides only where no monitor follows")
	for place: Vector2i in places:
		var at: Vector2 = HideAndSeek.spot(layout, place, 50.0)
		var hidden: float = (at.x - layout.bounds().end.x) if place.y > 0 else (layout.bounds().position.x - at.x)
		_check(is_equal_approx(hidden, 20.0), "peeks out at %s" % place)
	var camera := Camera3D.new()
	var space := StageSpace.new(camera, 190.0, 30.0)
	space.set_layout(layout, Rect2i(-2400, 0, 4960, 1599))
	var avatar := AvatarController.new()
	root.add_child(camera)
	root.add_child(avatar)
	avatar.setup(space)
	var game := HideAndSeek.new()
	game.setup(avatar, space)
	var told: Array[String] = []
	game.announced.connect(func(state: String) -> void: told.append(state))
	game.start()
	game.find()
	_check(told == ["counting"], "cannot be found before it hides")
	game._process(HideAndSeek.COUNT_S)
	_check(not avatar.visible, "gone")
	game._process(HideAndSeek.VANISH_S)
	_check(avatar.visible and game.is_hidden(), "hidden")
	var bounds := Rect2(avatar.screen_bounds())
	var seen: float = bounds.intersection(Rect2(layout.bounds())).size.x / bounds.size.x
	_check(seen > 0.15 and seen < 0.45, "only a slice shows: %.2f" % seen)
	game.find()
	for i: int in 200:
		avatar._update_locomotion(0.02)
	_check(told == ["counting", "found"] and Rect2(layout.bounds()).encloses(Rect2(avatar.screen_bounds())), "comes out")
	game.start()
	game._process(HideAndSeek.COUNT_S)
	game.cancel()
	_check(avatar.visible and not game.is_playing(), "never stays invisible")
	avatar.busy = true
	game.start()
	game._process(0.1)
	_check(not game.is_playing(), "finishes first what it does")
	avatar.busy = false
	game._process(0.1)
	_check(game.is_playing(), "then it plays")
	game.free()
	avatar.free()
	camera.free()


func _test_figures() -> void:
	_check(Figures.title("mira_falk.vrm") == "Mira Falk", "readable names")
	for bad: String in ["", "../x.vrm", "a/b.vrm", "C:\\x.vrm", "nobody.vrm"]:
		_check(Figures.find(bad) == "", "no figure called '%s'" % bad)
	var own: String = OS.get_temp_dir().path_join("nudgeling-figures-%d" % OS.get_process_id())
	DirAccess.make_dir_recursive_absolute(own)
	FileAccess.open(own.path_join("zz_mine.VRM"), FileAccess.WRITE).store_string("not a model")
	_check("zz_mine.VRM" in Figures.available(own), "finds own figures")
	_check(Figures.open(own.path_join("zz_mine.VRM")) == null, "refuses what is no model")
	DirAccess.remove_absolute(own.path_join("zz_mine.VRM"))
	DirAccess.remove_absolute(own)
	own = OS.get_cache_dir().path_join("nudgeling_bundled")
	_check(Figures.bundled(own) == "", "no bundled figure without the folder")
	DirAccess.make_dir_recursive_absolute(own)
	FileAccess.open(own.path_join("came_along.vrm"), FileAccess.WRITE).close()
	_check(Figures.bundled(own) == "came_along.vrm", "starts as the bundled figure")
	DirAccess.remove_absolute(own.path_join("came_along.vrm"))
	DirAccess.remove_absolute(own)
	var menu := StageMenu.new()
	root.add_child(menu)
	var chosen: Array[String] = []
	menu.figure_chosen.connect(func(file: String) -> void: chosen.append(file))
	menu._list_figures(["a.vrm", "b.vrm"], "b.vrm")
	var listed: Array[Node] = menu._pages[StageMenu.FIGURES].get_children()
	_check(listed[1].button_pressed and listed[1].text == "B" and not listed[0].button_pressed, "shows the current figure")
	listed[0].pressed.emit()
	_check(chosen == ["a.vrm"], "chooses another figure")
	menu.free()


## Every text has a translation, and the menu fits in both languages.
func _test_languages() -> void:
	var texts: Array = StageMenu.TABS.values() + StageMenu.MOODS.values()
	for entry: Array in StageMenu.LISTS.values() + StageMenu.RESULTS.values() + Meal.FOODS.values():
		texts.append(entry[1])
	var pattern := RegEx.create_from_string("UiText\\.of\\(\"([^\"]*)\"\\)")
	for path: String in ["res://scripts/ui/stage_menu.gd", "res://scripts/ui/speech_bubble.gd"]:
		for found: RegExMatch in pattern.search_all(FileAccess.get_file_as_string(path)):
			texts.append(found.get_string(1))
	_check(texts.size() > 60, "finds the texts")
	for text: String in texts:
		_check(UiText.ENGLISH.has(text), "“%s” has a translation" % text)
	for text: String in UiText.ENGLISH:
		_check(texts.has(text), "“%s” is still used" % text)
		_check(text.count("%") == UiText.ENGLISH[text].count("%"), "“%s” keeps its places" % text)
	var menu := StageMenu.new()
	root.add_child(menu)
	var changes: Array = []
	menu.settings_changed.connect(func(c: Dictionary) -> void: changes.append(c))
	menu.show_settings({"ui_language": "de", "figure_language": "de"})
	menu.toggle()
	menu._go("system")
	_check(menu._title.text == "Einstellungen", "German at first")
	menu._on_ui_language("en")
	_check(changes.pop_back() == {"ui_language": "en"}, "asks for an English menu")
	_check(menu._title.text == "Settings" and menu._page == "system" and menu.visible, "is English at once, on the same page")
	_check(menu._figure_language.text == "Deutsch", "the figure keeps its language")
	menu._go(StageMenu.LANGUAGES)
	menu._languages["ja"].pressed.emit()
	_check(changes.pop_back() == {"figure_language": "ja"}, "the figure gets its own language")
	_check(menu._figure_language.text == "日本語" and menu._languages["ja"].button_pressed and not menu._languages["de"].button_pressed, "shows it")
	menu.show_settings({"ui_language": "en", "figure_language": "ja", "quiet_hours": {"from": 1320, "to": 480}})
	_check(menu._title.text == "Language of the figure" and menu._hours["from"].text == "22:00", "stays English")
	menu.show_bond({"title": "best friends", "days": 3, "progress": 0.25})
	_check(menu._bond_text.text == "♥  Best friends · 3 days together", "the bond in English")
	for page: String in menu._pages:
		menu._go(page)
		_check(menu.get_combined_minimum_size().x <= StageMenu.WIDTH + 40.0, "English page %s is not too wide: %s" % [page, menu.get_combined_minimum_size()])
	var bubble := SpeechBubble.new()
	bubble._ready()
	bubble.ask(1, "May I?", 10_000)
	_check((bubble._buttons.get_child(1) as Button).text == "Yes", "asks in English")
	bubble.free()
	menu.show_settings({"ui_language": "de"})
	_check(menu._title.text != "Language of the figure" and UiText.language == "de", "and back to German")
	menu.free()


func _test_dance_length() -> void:
	for path: String in VrmAvatar.DEFAULT_MOTION_CLIPS.values():
		_check(FileAccess.file_exists(path) and VrmaClip.read_humanoid_mapping(path).size() > 15, "motion clip %s" % path)
	_check(is_equal_approx(AvatarController.dance_length(2.5), 7.5), "short dances go round")
	_check(is_equal_approx(AvatarController.dance_length(7.8), 7.8), "a long one is danced once")
	_check(AvatarController.dance_length(90.0) == AvatarController.DANCE_S.y, "no dance goes on forever")


func _test_menu() -> void:
	var menu := StageMenu.new()
	root.add_child(menu)
	var changes: Array = []
	menu.settings_changed.connect(func(c: Dictionary) -> void: changes.append(c))
	_check(not menu._online_parts[0].visible, "no settings without a daemon")
	_check(menu._describe_voice()[0] == "Keine Verbindung", "says that the daemon is missing")
	var reported := {"microphone": true, "nudges_windows": false, "volume": 40, "quiet_hours": {"from": 1320, "to": 480}}
	menu.show_settings(reported.duplicate(true))
	_check(menu._online_parts[0].visible and menu._switches["microphone"].button_pressed, "shows what the daemon reports")
	_check(menu._sliders["volume"].value == 40.0 and menu._hours["from"].text == "22 Uhr", "shows volume and quiet hours")
	_check(changes.is_empty(), "showing is not changing")
	_check(not menu._rows["blossom"].visible, "no blossom before the friendship")
	reported["blossom"] = false
	menu.show_settings(reported.duplicate(true))
	_check(menu._rows["blossom"].visible and not menu._rows["blossom_color"].visible, "offers the blossom")
	reported["blossom"] = true
	reported["blossom_color"] = "pink"
	menu.show_settings(reported.duplicate(true))
	_check(menu._rows["blossom_color"].visible and menu._colors["pink"].text == "◉", "shows its color")
	menu._colors["blue"].pressed.emit()
	_check(changes.pop_back() == {"blossom_color": "blue"} and menu._colors["blue"].text == "◉", "changes its color")
	_check(not menu._bond_row.visible, "no bond unless the daemon says so")
	menu.show_bond({"title": "beste Freunde", "days": 1, "progress": 0.25})
	_check(menu._bond_text.text == "♥  Beste Freunde · 1 Tag zusammen" and menu._bond_bar.value == 0.25, "shows the bond")
	_check(menu._switches["microphone"].disabled, "no microphone switch without speech recognition")
	menu.show_voice({"state": "ready", "can_listen": true})
	_check(not menu._switches["microphone"].disabled and menu._describe_voice()[0] == "Hört zu", "says that it listens")
	menu._switches["microphone"].button_pressed = false
	_check(menu._switches["needs_name"].disabled and menu._describe_voice()[0] == "Bereit", "the name only matters with a microphone")
	_check(not menu._rows["dances"].visible, "no dances to load unless the daemon says so")
	menu.offer_dances(true)
	_check(menu._rows["dances"].visible, "offers more dances")
	# Pages.
	menu.toggle()
	for page: String in menu._pages:
		menu._go(page)
		var open: Array = menu._pages.keys().filter(func(key: String) -> bool: return menu._pages[key].visible)
		_check(open == [page] and menu._tab_bar.visible == StageMenu.TABS.has(page), "page %s" % page)
		_check(menu.get_combined_minimum_size().x <= StageMenu.WIDTH + 40.0, "page %s is not too wide: %s" % [page, menu.get_combined_minimum_size()])
	menu._go(StageMenu.MEMORIES)
	menu._go_back()
	_check(menu._page == "behaviour", "back from the memories to the settings")
	menu._go_back()
	_check(menu._page == StageMenu.HOME and not menu._back.visible, "and to the first page")
	_check(StageMenu.page_height(900.0, 2000.0, 1.0) == StageMenu.PAGE_HEIGHT and StageMenu.page_height(300.0, 200.0, 1.0) == 200.0, "long pages scroll")
	# Memories.
	var unwanted: Array[int] = []
	menu.memory_unwanted.connect(func(id: int) -> void: unwanted.append(id))
	menu.show_memories([{"id": 7.0, "text": "mag Tee"}])
	var forget: Button = menu._pages[StageMenu.MEMORIES].get_child(0).get_child(0).get_child(1)
	forget.pressed.emit()
	_check(unwanted.is_empty() and forget.text == "Vergessen?", "asks before it forgets")
	forget.pressed.emit()
	_check(unwanted == [7], "forgets")
	menu.show_memories([])
	_check(menu._pages[StageMenu.MEMORIES].get_child_count() == 1, "says that there are no memories")
	var quits: Array[bool] = []
	menu.quit_wanted.connect(func() -> void: quits.append(true))
	menu._on_quit()
	_check(quits.size() == 1 and not menu.visible, "ends the program")
	# Tic-tac-toe.
	var played: Array[String] = []
	menu.board_played.connect(func(result: String) -> void: played.append(result))
	menu.toggle()
	menu._go(StageMenu.BOARD)
	menu._fields[0].pressed.emit()
	menu._fields[1].pressed.emit()
	_check(menu._fields[0].text == "×" and menu._fields[1].text == "", "one move at a time")
	menu._process(StageMenu.THINK_S)
	_check(menu._game.fields.count(TicTacToe.AVATAR) == 1, "the avatar moves too")
	menu._game.fields.assign([1, 1, 0, 2, 2, 0, 0, 0, 0])
	menu._fields[2].pressed.emit()
	_check(played == ["user_won"] and menu._board_text.text == "Du hast gewonnen!", "says who won")
	menu._process(StageMenu.THINK_S)
	_check(menu._game.fields.count(TicTacToe.AVATAR) == 2 and played.size() == 1, "nobody moves after the end")
	menu._new_round()
	menu._process(StageMenu.THINK_S)
	_check(menu._game.fields.count(TicTacToe.AVATAR) == 1, "takes turns in starting")
	menu._go_back()
	_check(menu._page == StageMenu.HOME, "back from the game")
	menu.close()
	# Hours and sliders are sent together once the user pauses.
	menu._on_hour(1, "to")
	menu._sliders["volume"].value = 55.0
	menu._sliders["volume"].value = 60.0
	menu.show_settings(reported.duplicate(true))
	_check(menu._sliders["volume"].value == 60.0, "a report does not take back what is being changed")
	_check(changes.size() == 1, "waits for the pause")
	menu._process(StageMenu.PAUSE_S)
	_check(changes == [{"microphone": false}, {"quiet_hours": {"from": 1320, "to": 540}, "volume": 60}], "sends only what the user changed")
	menu._on_hour(-1, "from")
	for i: int in 22:
		menu._on_hour(-1, "from")
	_check(menu._hours["from"].text == "23 Uhr", "hours go round")
	menu._scale = 1.5
	menu._build()
	_check(menu._sliders["volume"].value == 60.0 and menu._bond_row.visible, "keeps everything on a monitor with another scale")
	menu.set_online(false)
	_check(not menu._online_parts[0].visible, "nothing to change without a daemon")
	menu.free()
	var area := Rect2(0, 0, 1000, 800)
	var size := Vector2(300, 260)
	for avatar: Rect2 in [Rect2(-20, 400, 100, 300), Rect2(900, 400, 100, 300), Rect2(450, 700, 100, 300)]:
		var rect := Rect2(StageMenu.place(size, avatar, area), size)
		_check(area.encloses(rect) and not rect.intersects(avatar), "menu beside the avatar for %s" % avatar)


func _test_tic_tac_toe() -> void:
	var game := TicTacToe.new()
	game.fields.assign([2, 2, 0, 1, 1, 0, 0, 0, 0])
	_check(game.choose(0.0) == 2, "rather wins than defends")
	game.fields.assign([2, 0, 0, 1, 1, 0, 0, 0, 0])
	_check(game.choose(0.9) == 5, "defends")
	_check(game.choose(0.1) != 5, "overlooks it at times")
	_check(not game.put(0, TicTacToe.USER), "fields are taken once")
	var ends: Dictionary = {}
	for i: int in 300:
		game = TicTacToe.new()
		var turn: int = 1 + i % 2
		while game.result() == TicTacToe.Result.OPEN:
			var free: Array = range(9).filter(func(f: int) -> bool: return game.fields[f] == 0)
			var ok: bool = game.put(game.choose(randf()) if turn == TicTacToe.AVATAR else free.pick_random(), turn)
			if not ok:
				break
			turn = 3 - turn
		ends[game.result()] = ends.get(game.result(), 0) + 1
	_check(not ends.has(TicTacToe.Result.OPEN), "every game ends: %s" % ends)
	_check(ends.get(TicTacToe.Result.AVATAR_WON, 0) > ends.get(TicTacToe.Result.USER_WON, 0), "plays better than chance: %s" % ends)


## A face with the shapes of ARKit, in both ways to write them.
func _test_arkit() -> void:
	var mesh := ArrayMesh.new()
	for shape: String in ["jawOpen", "mouthSmileLeft", "mouthSmileRight", "eyeBlink_L", "eyeBlink_R", "tongueOut"]:
		mesh.add_blend_shape(shape)
	var face := MeshInstance3D.new()
	face.mesh = mesh
	var faces: Array[MeshInstance3D] = [face]
	var blink: Array = VrmAvatar._bind_arkit(faces, VrmAvatar.ARKIT_MAP[&"blink"])
	_check(blink == [[face, 3, 1.0], [face, 4, 1.0]], "blinks with both eyes: %s" % [blink])
	var smile: Array = VrmAvatar._bind_arkit(faces, VrmAvatar.ARKIT_MAP[&"happy"])
	_check(smile == [[face, 1, 0.8], [face, 2, 0.8]], "smiles on both sides: %s" % [smile])
	_check(VrmAvatar._bind_arkit(faces, VrmAvatar.ARKIT_MAP[&"aa"]) == [[face, 0, 0.6]], "opens its mouth")
	_check(VrmAvatar.ARKIT_MAP.keys() == VrmAvatar.DEFAULT_EXPRESSION_MAP.keys(), "has every expression")
	face.free()


func _test_bubble_place() -> void:
	var area := Rect2(0, 0, 1000, 800)
	var bubble := Vector2(200, 60)
	var above: Vector2 = SpeechBubble.place(bubble, Rect2(400, 400, 100, 300), area)
	_check(above == Vector2(350, 330), "bubble sits centred above the head")
	for avatar: Rect2 in [Rect2(-20, 400, 100, 300), Rect2(950, 400, 100, 300), Rect2(900, 10, 100, 300), Rect2(0, -50, 100, 300)]:
		var rect := Rect2(SpeechBubble.place(bubble, avatar, area), bubble)
		_check(area.encloses(rect), "bubble stays on the screen for %s" % avatar)


## A lower-floored primary monitor with a smaller one on its left.
func _two_screens() -> DesktopLayout:
	var layout := DesktopLayout.new()
	layout.add_screen(Rect2i(0, 0, 2560, 1600), 1540.0)
	layout.add_screen(Rect2i(-2400, 0, 2400, 1350), 1290.0)
	return layout


func _test_layout() -> void:
	var two: DesktopLayout = _two_screens()
	_check(two.bounds() == Rect2i(-2400, 0, 4960, 1600), "bounds span both monitors")
	_check(two.walkway(0) == [1, 0] and two.walkway(1) == [1, 0], "side by side monitors are connected")
	_check(two.floor_at(Vector2(-100, 1200)) == 1290.0 and two.floor_at(Vector2(100, 1200)) == 1540.0, "each has its floor")
	_check(two.walk_height(0, -1.0) == 1290.0 and two.walk_height(1, 1000.0) == 1540.0, "walks on the floors")
	var last: float = 1290.0
	var jump: float = 0.0
	for x: int in range(-300, 600):
		var y: float = two.walk_height(0, x)
		_check(y <= two.floor_at(Vector2(x, y)) + 0.01, "ramp stays above the floor at %d" % x)
		jump = maxf(jump, absf(y - last))
		last = y
	_check(jump < 6.0, "the step is a ramp, not a jump (%.1f)" % jump)
	_check(two.walkable_x(Vector2(100, 1540), -9000.0, 40.0) == -2360.0, "walks to the far end")
	_check(two.free_area(Vector2(100, 500)) == Rect2(-2400, 0, 4960, 1600), "free to cross where both are visible")
	_check(two.free_area(Vector2(100, 1500)).position.x == 0.0, "no way below the smaller monitor")

	var apart := DesktopLayout.new()
	apart.add_screen(Rect2i(0, 0, 1000, 800), 760.0)
	apart.add_screen(Rect2i(0, 800, 1000, 800), 1560.0)
	apart.add_screen(Rect2i(1000, 900, 1000, 800), 1660.0)
	_check(apart.walkway(0) == [0], "stacked monitors are no walkway")
	_check(apart.walkway(1) == [1, 2], "the lower ones are")
	_check(not apart.can_walk(Vector2(500, 760), Vector2(500, 1560)), "cannot walk downstairs")
	_check(apart.index_at(Vector2(1500, 300)) == 0 or apart.index_at(Vector2(1500, 300)) == 2, "gaps belong to a neighbour")


func _test_space() -> void:
	var camera := Camera3D.new()
	var space := StageSpace.new(camera, 190.0, 30.0)
	space.set_layout(_two_screens(), Rect2i(-2400, 0, 4960, 1599))
	var foot := Vector2(-2000, 1290)
	space.aim_camera(Vector2(2000, 1540))
	var before: Vector3 = space.screen_to_world(foot)
	space.aim_camera(foot)
	_check(before.is_equal_approx(space.screen_to_world(foot)), "a pixel keeps its place when the camera moves")
	_check(is_equal_approx(camera.position.x, before.x), "the camera stands in front of the avatar")
	for z: float in [-0.3, 0.0, 0.6]:
		var back: Vector2 = space.world_to_screen(space.screen_to_world(Vector2(-1500, 400), z))
		_check(back.distance_to(Vector2(-1500, 400)) < 0.1, "round trip at z = %.1f" % z)
	camera.free()


func _test_avatar_on_two_screens() -> void:
	var camera := Camera3D.new()
	var space := StageSpace.new(camera, 190.0, 30.0)
	space.set_layout(_two_screens(), Rect2i(-2400, 0, 4960, 1599))
	var avatar := AvatarController.new()
	root.add_child(camera)
	root.add_child(avatar)
	avatar.setup(space)
	_check(avatar.anchor_px == Vector2(2048, 1540), "starts on the primary monitor")
	var clicks := ClickThrough.new()
	var list := Panel.new()
	list.position = Vector2(300.0, 40.0)
	list.size = Vector2(100.0, 200.0)
	root.add_child(list)
	clicks.setup(avatar, space, [list] as Array[Control])
	var corners := PackedVector2Array([Vector2(list.position), Vector2(list.position + list.size)])
	clicks._process(0.2)
	_check(_covers(clicks._applied, corners), "the opened menu can be clicked")
	list.hide()
	clicks._process(0.2)
	_check(not _covers(clicks._applied, corners), "the closed one is no obstacle")
	var body := ClickMask.new(Vector2(892, 768))
	body.add_rect(Rect2(300, 100, 100, 300))
	var with_menu: PackedVector2Array = ClickThrough.outline_of(body, [Rect2(500, 50, 200, 150), Rect2(250, 20, 220, 50)] as Array[Rect2])
	for inside: Vector2 in [Vector2(350, 380), Vector2(690, 190), Vector2(260, 30)]:
		_check(Geometry2D.is_point_in_polygon(inside, with_menu), "clickable at %s" % inside)
	for outside: Vector2 in [Vector2(450, 380), Vector2(450, 90), Vector2(260, 200), Vector2(600, 260)]:
		_check(not Geometry2D.is_point_in_polygon(outside, with_menu), "free for others at %s" % outside)
	_test_click_switch(clicks, avatar, space, list)
	clicks._extra_controls = []
	list.free()
	# Every change of the region makes the avatar vanish for a moment.
	var window := Window.new()
	window.size = Vector2i(892, 768)
	space.follow_with(window, Vector2(446, 616))
	space.aim_camera(avatar.anchor_px)
	avatar.ragdoll_falls = true
	clicks._process(0.2)
	var region: PackedVector2Array = clicks._applied
	var changes: int = 0
	var start: Vector2 = avatar.anchor_px
	avatar.pick_up()
	for i: int in 60:
		var at: Vector2 = start + Vector2(sin(i * 0.3) * 200.0, -400.0)
		avatar.carry_to(at, at)
		_run(avatar, 0.05)
		clicks._process(0.05)
		if clicks._applied != region:
			region = clicks._applied
			changes += 1
	_check(changes <= 1, "one region for all swings, not %d" % changes)
	avatar.let_go()
	_run(avatar, 3.0)
	avatar.teleport(start)
	avatar.ragdoll_falls = false
	space.follow_with(null, Vector2.ZERO)
	space.set_layout(_two_screens(), Rect2i(-2400, 0, 4960, 1599))
	window.free()
	clicks.free()

	avatar.move_to(Vector2(-600, 0), "walk", 400.0)
	_run(avatar, 9.0)
	_check(avatar.anchor_px == Vector2(-600, 1290), "walks over to the other monitor's floor")

	avatar.pick_up()
	avatar.carry_to(Vector2(-60, 1500), Vector2(-60, 1300))
	_run(avatar, 0.1)
	_check(avatar.anchor_px == Vector2(-60, 1290), "feet stay above the invisible corner")
	avatar.carry_to(Vector2(30, 1700), Vector2(30, 1500))
	_run(avatar, 0.1)
	_check(avatar.anchor_px == Vector2(CarryPhysics.SIDE_MARGIN, 1540), "carried over to the primary monitor")
	avatar.carry_to(Vector2(-900, 600), Vector2(-900, 500))
	_run(avatar, 0.1)
	avatar.let_go()
	_run(avatar, 3.0)
	_check(avatar.anchor_px.y == space.layout.floor_at(avatar.anchor_px) and not avatar.is_carried(), "falls onto the floor below it")

	# A low window at the border: the avatar stands on the monitor next to it.
	var ipc := IpcClient.new()
	var interaction := WindowInteractionRig.new()
	interaction.setup(avatar, ipc, space)
	interaction._direction = 1.0
	var last: float = -1.0
	for x: int in range(10, 500):
		var feet: Vector2 = interaction._anchor_for(Rect2i(x, 1000, 624, 392))
		if feet.x < 0.0:
			_check(feet.y <= 1290.0, "stays visible beside a window at %d" % x)
		_check(last < 0.0 or absf(feet.y - last) < 6.0, "no jump beside a window at %d" % x)
		last = feet.y
	interaction.free()
	ipc.free()

	avatar.teleport(Vector2(-900, 1290))
	var one := DesktopLayout.new()
	one.add_screen(Rect2i(0, 0, 2560, 1600), 1540.0)
	space.set_layout(one, Rect2i(0, 0, 2560, 1599))
	avatar.on_layout_changed()
	_run(avatar, 3.0)
	_check(avatar.anchor_px == Vector2(CarryPhysics.SIDE_MARGIN, 1540), "comes back when its monitor is unplugged")
	avatar.free()
	camera.free()


func _test_sitting() -> void:
	var camera := Camera3D.new()
	var space := StageSpace.new(camera, 190.0, 30.0)
	space.set_layout(_two_screens(), Rect2i(-2400, 0, 4960, 1599))
	var avatar := AvatarController.new()
	root.add_child(camera)
	root.add_child(avatar)
	avatar.setup(space)
	var sunk: float = avatar.rig.get_seat_height() * space.pixels_per_meter()

	avatar.sit_on(7, Vector2(1500, 700))
	_check(avatar.seated_on() == 0, "has to get there first")
	var hung: bool = false
	for i: int in 180:
		_run(avatar, 0.05)
		if avatar._perch == AvatarController.Perch.HANG:
			hung = true
			_check(absf(avatar.anchor_px.y - 700.0 - avatar.rig.get_height() * AvatarController.REACH * 190.0) < 1.0, "hangs below the edge")
	_check(hung and not avatar._hands_on_edge, "catches a high edge, then lets go of it")
	_check(avatar.seated_on() == 7 and avatar.anchor_px.is_equal_approx(Vector2(1500, 700 + sunk)), "sits with its seat on the edge")
	avatar.move_seat(8, Vector2(0, 0))
	avatar.move_seat(7, Vector2(1600, 650))
	_run(avatar, 0.1)
	_check(avatar.anchor_px.is_equal_approx(Vector2(1600, 650 + sunk)), "rides along with its window")
	avatar.leave_seat()
	_run(avatar, 3.0)
	_check(avatar.seated_on() == 0 and avatar.anchor_px == Vector2(1600, 1540), "hops down to the floor")

	avatar.sit_on(7, Vector2(-1000, 500))
	_run(avatar, 11.0)
	_check(avatar.seated_on() == 7 and avatar.anchor_px.x == -1000.0, "reaches a window on the other monitor")
	avatar.move_to(Vector2(-700, 0), "walk", 200.0)
	_run(avatar, 6.0)
	_check(avatar.seated_on() == 0 and avatar.anchor_px == Vector2(-700, 1290), "hops down before it walks on %s" % avatar.anchor_px)

	avatar.leave_seat()
	_run(avatar, 3.0)
	# The window closes, or the user grabs the avatar, in the middle of it.
	for state: AvatarController.Perch in [AvatarController.Perch.JUMP, AvatarController.Perch.HANG, AvatarController.Perch.PULL_UP]:
		for grabbed: bool in [false, true]:
			avatar.sit_on(7, Vector2(-1000, 500))
			for i: int in 240:
				_run(avatar, 0.05)
				if avatar._perch == state:
					break
			_check(avatar._perch == state and avatar.is_lively(), "gets to state %d" % state)
			_run(avatar, 0.1)
			if grabbed:
				avatar.pick_up()
				_run(avatar, 0.2)
				_check(not avatar._hands_on_edge, "the hand lets go when it is grabbed")
				avatar.let_go()
			else:
				avatar.leave_seat()
			_run(avatar, 4.0)
			_check(not avatar.is_seat_bound() and not avatar._hands_on_edge and avatar.anchor_px.y == 1290.0, "back on the floor from state %d" % state)
	avatar.sit_on(7, Vector2(-1000, 1100))
	_run(avatar, 9.0)
	_check(avatar.seated_on() == 7 and not avatar._climbs, "simply jumps onto a low window")
	avatar.pick_up()
	_check(avatar.seated_on() == 0, "can be picked up from its seat")
	avatar.let_go()
	_run(avatar, 3.0)
	# Let go above a window, beside the seat, and with the legs already below the edge.
	for doll: bool in [false, true]:
		for from: Vector2 in [Vector2(-1000, 600), Vector2(-820, 640), Vector2(-1000, 860)]:
			avatar.ragdoll_falls = doll
			avatar.pick_up()
			avatar.carry_to(from, from)
			_run(avatar, 1.5)
			var heights: Array[float] = []
			var note: Callable = func(px: float) -> void: heights.append(px)
			avatar.landed.connect(note)
			avatar.let_go()
			avatar.sit_on(7, Vector2(-1000, 700))
			_run(avatar, 3.0)
			avatar.landed.disconnect(note)
			_check(avatar.seated_on() == 7 and avatar.anchor_px.is_equal_approx(Vector2(-1000, 700 + sunk)), "lands on the window from %s" % from)
			_check(heights.size() == 1 and not avatar.is_carried(), "tells once that it landed")
	avatar.ragdoll_falls = false
	avatar.pick_up()
	avatar.let_go()
	avatar.sit_on(7, Vector2(-1000, 1100))
	avatar.leave_seat()
	_run(avatar, 3.0)
	_check(avatar.anchor_px.y == 1290.0 and not avatar.is_seat_bound(), "falls on if the window is gone")
	avatar.move_to(Vector2(-300, 1290), "walk", 100.0)
	avatar.play_gesture(&"dance")
	_run(avatar, 0.5)
	_check(avatar.is_gesturing(), "stops walking to dance")
	avatar.stop_gesture()
	avatar.sit_on(7, Vector2(-1000, 500))
	_run(avatar, 0.5)
	avatar.leave_seat()
	_run(avatar, 1.0)
	_check(not avatar.is_seat_bound() and avatar.anchor_px.y == 1290.0, "changes its mind on the way")
	avatar.free()
	camera.free()


## What a gesture does with the whole body, and that nothing of it remains.
func _test_gestures_on_avatar() -> void:
	var camera := Camera3D.new()
	var space := StageSpace.new(camera, 190.0, 30.0)
	space.set_layout(_two_screens(), Rect2i(-2400, 0, 4960, 1599))
	var avatar := AvatarController.new()
	root.add_child(camera)
	root.add_child(avatar)
	avatar.setup(space)
	var rig: PlaceholderAvatar = avatar.rig as PlaceholderAvatar
	var feet: Vector2 = avatar.anchor_px
	var ground: float = avatar.global_position.y
	var bounds: Rect2i = avatar.screen_bounds()
	avatar.play_gesture(&"jump")
	var highest: float = 0.0
	for i: int in 60 * 3:
		_step(avatar)
		highest = maxf(highest, avatar.global_position.y - ground)
		_check(avatar.anchor_px == feet and avatar.screen_bounds() == bounds, "a hop is only for the picture")
	_check(highest > 0.25 * rig.get_height() and highest < 0.3 * rig.get_height(), "hops %.2f m high" % highest)
	_check(not avatar.is_gesturing() and avatar.global_position.y == ground and rig._crouch == 0.0, "stands again after it")

	# Broken off in the middle, in every way.
	for kind: StringName in [&"jump", &"crouch", &"turn_around"] as Array[StringName]:
		for how: String in ["stop", "pick_up", "walk", "push"]:
			var what: String = "%s, %s" % [kind, how]
			avatar.teleport(feet)
			avatar.play_gesture(kind)
			for i: int in 32 if kind == &"jump" else 60:
				_step(avatar)
			match kind:
				&"jump":
					_check(avatar.global_position.y > ground + 0.3, "is in the air: %s" % what)
				&"crouch":
					_check(rig._crouch > 1.0, "is down: %s" % what)
				&"turn_around":
					_check(cos(rig._body.rotation.y) < -0.5, "shows its back: %s" % what)
			match how:
				"stop":
					avatar.stop_gesture()
				"pick_up":
					avatar.pick_up()
					avatar.carry_to(feet, feet)
				"walk":
					avatar.move_to(feet - Vector2(30.0, 0.0), "walk", 200.0)
				"push":
					avatar.busy = true
			var steps: int = 20 if how == "stop" else 90
			for i: int in steps:
				_step(avatar)
			_check(not avatar.is_gesturing() and avatar._hop == 0.0 and avatar._squat == 0.0 and rig._crouch == 0.0, "nothing remains: %s" % what)
			_check(is_equal_approx(avatar.global_position.y, space.screen_to_world(avatar.anchor_px).y), "stands where it should: %s" % what)
			avatar.busy = false
			avatar.let_go()
			for i: int in 120:
				_step(avatar)
			if how != "walk":
				_check(cos(rig._body.rotation.y) > 0.99, "faces the user again: %s" % what)

	avatar.move_to(feet - Vector2(60.0, 0.0), "walk", 200.0)
	_run(avatar, 1.0)
	avatar.play_gesture(&"point_left")
	for i: int in 60:
		_step(avatar)
	_check(cos(rig._body.rotation.y) > 0.99, "turns to the user before it points")
	_check(avatar._gaze.x < -0.3, "looks where it points")
	avatar.play_gesture(&"turn_around")
	for i: int in 60 * 2:
		_step(avatar)
	_check(not avatar.is_gesturing() and cos(rig._body.rotation.y) > 0.99, "faces the user after a full turn")

	_seat_at(avatar, Vector2(1500, 700))
	for kind: StringName in [&"jump", &"crouch", &"turn_around", &"dance"] as Array[StringName]:
		avatar.play_gesture(kind)
		_check(avatar._gesture == &"cheer", "cheers on its seat instead: %s" % kind)
		_run(avatar, 0.5)
		_check(avatar._hop == 0.0 and rig._crouch == 0.0, "stays on its seat: %s" % kind)
		avatar.stop_gesture()
	for kind: StringName in [&"raise_right_arm", &"raise_left_arm", &"raise_arms", &"point_left", &"point_right", &"nod", &"shake_head", &"clap", &"shrug"] as Array[StringName]:
		avatar.play_gesture(kind)
		_check(avatar._gesture == kind and avatar.seated_on() == 7, "works while sitting: %s" % kind)
		avatar.stop_gesture()
	avatar.free()
	camera.free()


## One frame of the avatar and its figure.
func _step(avatar: AvatarController) -> void:
	avatar._process(1.0 / 60.0)
	avatar.rig._process(1.0 / 60.0)


## Gets up on a window, walks to its corner and comes down in every way.
func _test_window_trips() -> void:
	var camera := Camera3D.new()
	var space := StageSpace.new(camera, 190.0, 30.0)
	space.set_layout(_two_screens(), Rect2i(-2400, 0, 4960, 1599))
	var avatar := AvatarController.new()
	root.add_child(camera)
	root.add_child(avatar)
	avatar.setup(space)
	var thoughts: Array[String] = []
	avatar.thought.connect(func(text: String) -> void: thoughts.append(text))
	var seat := Vector2(1500, 700)
	avatar.explore(7, seat, Vector2(1800, 700), 400.0, &"rope", "")
	_check(avatar._trip == null, "only from its seat")
	for side: float in [-1.0, 1.0]:
		var edge := Vector2(1500.0 + side * 300.0, 700.0)
		for way: StringName in [&"", &"jump", &"climb", &"rope"] as Array[StringName]:
			for depth: float in [400.0, 2000.0]:
				var what: String = "%s %s %s" % [way, side, depth]
				_seat_at(avatar, seat)
				thoughts.clear()
				var here := Vector2(1450, 700)
				avatar.explore(7, here, edge, depth, way, "Hm")
				var stood: bool = false
				var furthest: float = 0.0
				var jumped: float = 0.0
				var last: Vector2 = avatar.anchor_px
				for i: int in 60 * 60:
					avatar._process(1.0 / 60.0)
					jumped = maxf(jumped, last.distance_to(avatar.anchor_px))
					last = avatar.anchor_px
					if avatar.seated_on() == 7 and avatar._trip != null:
						stood = stood or absf(avatar.anchor_px.y - 700.0) < 0.5
						furthest = maxf(furthest, (avatar.anchor_px.x - 1500.0) * side)
					elif avatar._trip == null and not avatar.is_carried():
						break
				_check(stood and furthest > 200.0, "walks to the corner: %s" % what)
				_check(thoughts == (["Hm"] as Array[String]), "thinks about it once: %s" % what)
				_check(jumped < 45.0, "moves smoothly (%.0f px): %s" % [jumped, what])
				if way == &"":
					_check(avatar.seated_on() == 7 and is_equal_approx(avatar.seat_px().x, 1450.0), "sits down again: %s" % what)
				else:
					_check(avatar.seated_on() == 0 and avatar.anchor_px.y == 1540.0 and (avatar.anchor_px.x - edge.x) * side > 0.0, "gets down beside the window: %s" % what)
				_check(not avatar._kit.visible and avatar.prop_rects().is_empty(), "leaves nothing behind: %s" % what)
	# Grabbed, or the window closes, at any moment.
	for step: LedgeTrip.Step in [LedgeTrip.Step.STAND_UP, LedgeTrip.Step.WALK_OUT, LedgeTrip.Step.HAMMER, LedgeTrip.Step.THROW, LedgeTrip.Step.ABSEIL, LedgeTrip.Step.TUG]:
		for grabbed: bool in [false, true]:
			_seat_at(avatar, seat)
			avatar.explore(7, seat, Vector2(1800, 700), 400.0, &"rope", "")
			for i: int in 60 * 60:
				avatar._process(1.0 / 60.0)
				if avatar._trip != null and avatar._trip.step == step:
					break
			_run(avatar, 0.1)
			_check(avatar._trip != null and avatar._trip.step == step and avatar.is_lively(), "gets to step %d" % step)
			avatar.play_gesture(&"wave")
			_check(not avatar.is_gesturing(), "has its hands full")
			if grabbed:
				avatar.pick_up()
				_run(avatar, 0.1)
				_check(avatar.seated_on() == 0 and not avatar._kit.visible, "drops everything when grabbed")
				avatar.let_go()
			else:
				avatar.leave_seat()
			_run(avatar, 4.0)
			_check(avatar.is_free() and avatar.anchor_px.y == 1540.0 and not avatar._kit.visible, "back on the floor from step %d" % step)
	# Follows the window while it climbs.
	_seat_at(avatar, seat)
	avatar.explore(7, seat, Vector2(1800, 700), 1000.0, &"climb", "")
	for i: int in 60 * 60:
		avatar._process(1.0 / 60.0)
		if avatar._trip.step == LedgeTrip.Step.CLIMB:
			break
	var before: Vector2 = avatar.anchor_px
	avatar.move_seat(7, seat + Vector2(-50, 0))
	_run(avatar, 1.0 / 30.0)
	_check(absf(avatar.anchor_px.x - before.x + 50.0) < 1.0, "rides along while it climbs")
	avatar.free()
	camera.free()


func _seat_at(avatar: AvatarController, seat: Vector2) -> void:
	avatar.sit_on(7, seat)
	for i: int in 60 * 20:
		avatar._process(1.0 / 60.0)
		if avatar.seated_on() == 7:
			break
	_check(avatar.seated_on() == 7, "sits first")


func _test_rope() -> void:
	var rope := Rope.new(Vector2(100, 200), 800.0)
	rope.corner = Vector2(110, 210)
	rope.floor_y = 900.0
	rope.held = Vector2(80, 150)
	for i: int in 30:
		rope.step(1.0 / 60.0)
	_check(rope.points[Rope.POINTS - 1].distance_to(rope.held) < 40.0, "is a bundle in the hand")
	rope.throw(Vector2(420, -420))
	for i: int in 240:
		rope.step(1.0 / 60.0)
	var end: Vector2 = rope.points[Rope.POINTS - 1]
	_check(end.y > 880.0 and end.x > 110.0, "hangs down to the floor, ends at %s" % end)
	var longest: float = 0.0
	var inside: int = 0
	for i: int in Rope.POINTS - 1:
		longest = maxf(longest, rope.points[i].distance_to(rope.points[i + 1]))
		if rope.points[i].y > 225.0 and rope.points[i].x < 110.0:
			inside += 1
	_check(longest < 800.0 / (Rope.POINTS - 1) * 1.3, "hardly stretches (%.1f)" % longest)
	_check(inside == 0, "not through the window")
	rope.held = Vector2(150, 500)
	rope.step(1.0 / 60.0)
	_check(rope.points[0] == Vector2(100, 200) and rope.points.has(rope.held), "taut to the hands")
	rope.held = Vector2.INF
	rope.top = Vector2.INF
	for i: int in 180:
		rope.step(1.0 / 60.0)
	_check(rope.points[0].y > 880.0, "falls down once it is loose")


## A standing figure of 1.6 m.
func _figure() -> PackedVector3Array:
	return PackedVector3Array([
		Vector3(0, 0.88, 0), Vector3(0, 1.1, 0), Vector3(0, 1.35, 0), Vector3(0, 1.6, 0),
		Vector3(0.12, 1.3, 0), Vector3(-0.12, 1.3, 0), Vector3(0.08, 0.83, 0), Vector3(-0.08, 0.83, 0),
		Vector3(0.3, 0.85, 0), Vector3(-0.3, 0.85, 0), Vector3(0.08, 0.08, 0), Vector3(-0.08, 0.08, 0)])


func _doll() -> Ragdoll:
	var body: PackedVector3Array = _figure()
	return Ragdoll.new(body, body, Vector3.ZERO, 1.6, Vector2(0.24, 0.23), Vector2(0.37, 0.38))


func _test_ragdoll() -> void:
	var trunk: float = _figure()[Ragdoll.Joint.HIPS].distance_to(_figure()[Ragdoll.Joint.NECK])
	for joint: int in [Ragdoll.Joint.L_FOOT, Ragdoll.Joint.R_HAND, Ragdoll.Joint.HEAD_TOP, Ragdoll.Joint.NECK]:
		var doll: Ragdoll = _doll()
		doll.floor_y = 0.0
		var hand := Vector3(0.0, 3.0, 0.0)
		doll.grab(joint as Ragdoll.Joint, hand)
		for i: int in 600:
			doll.step(1.0 / 60.0)
		_check(doll.pos[joint].distance_to(hand) < 0.02, "stays in the hand at %d" % joint)
		_check(doll.pos[Ragdoll.Joint.HIPS].y < 3.0, "hangs below the hand at %d" % joint)
		_check(absf(doll.pos[Ragdoll.Joint.HIPS].distance_to(doll.pos[Ragdoll.Joint.NECK]) - trunk) < 0.03, "keeps its shape at %d" % joint)
		_check(doll.frame().determinant() > 0.99, "has a proper orientation at %d" % joint)
		var head_down: bool = doll.pos[Ragdoll.Joint.HEAD_TOP].y < doll.pos[Ragdoll.Joint.HIPS].y
		_check(head_down == (joint == Ragdoll.Joint.L_FOOT), "head down only by the foot, not at %d" % joint)
		doll.let_go()
		doll.walls = Vector2(-1.0, 1.0)
		for i: int in 300:
			doll.step(1.0 / 60.0)
		var inside: bool = true
		for p: Vector3 in doll.pos:
			inside = inside and p.is_finite() and p.y >= -0.001 and absf(p.x) <= 1.001
		_check(inside, "stays above the floor and between the walls")
		_check(doll.speed() < 0.5, "comes to rest (%.2f m/s)" % doll.speed())
	var knee: Vector3 = Ragdoll.hinge(Vector3(0, 1, 0), Vector3(0, 0.4, 0), 0.4, 0.4, Vector3.BACK)
	_check(knee.z > 0.2 and is_equal_approx(knee.distance_to(Vector3(0, 1, 0)), 0.4), "knees bend forwards")


func _test_posture() -> void:
	for label: StringName in MoodPosture.MOODS.keys():
		var posture := MoodPosture.new()
		posture.set_mood(label)
		var jump: float = 0.0
		var last := Vector3(posture.bend, posture.roll, posture.head.x)
		for i: int in 1200:
			posture.update(1.0 / 60.0, true)
			var now := Vector3(posture.bend, posture.roll, posture.head.x)
			jump = maxf(jump, now.distance_to(last))
			last = now
		_check(jump < 0.03, "%s moves smoothly (%.3f)" % [label, jump])
		_check(absf(posture.bend) < 0.3 and absf(posture.roll) < 0.15, "%s stays upright" % label)
	var sulking := MoodPosture.new()
	sulking.set_mood(&"grumpy")
	for i: int in 120:
		sulking.update(1.0 / 60.0, true)
	_check(sulking.hands == MoodPosture.Hands.CROSSED and sulking.hand_weight == 1.0, "crosses its arms")
	for i: int in 60:
		sulking.update(1.0 / 60.0, false)
	_check(sulking.hand_weight == 0.0, "frees its hands for other things")
	_check(MoodPosture.nod(0.0) == 0.0 and MoodPosture.nod(0.86) > 0.95 and MoodPosture.nod(1.0) == 0.0, "nods off and wakes up")


func _run(avatar: AvatarController, seconds: float) -> void:
	for _i: int in int(seconds * 60.0):
		avatar._process(1.0 / 60.0)


func _covers(region: PackedVector2Array, needed: PackedVector2Array) -> bool:
	for p: Vector2 in needed:
		if not Geometry2D.is_point_in_polygon(p, region):
			return false
	return region.size() > 2


## The daemon switches the window: no region, only word about the pointer.
func _test_click_switch(clicks: ClickThrough, avatar: AvatarController, space: StageSpace, list: Control) -> void:
	var told: Array[bool] = []
	var note: Callable = func(on: bool) -> void: told.append(on)
	clicks.clicks_wanted.connect(note)
	clicks.use_switch(true)
	_check(clicks._applied.is_empty(), "no region that clips the picture")
	list.show()
	StageSpace.streamed_mouse = space.to_screen_px(list.position + list.size * 0.5)
	clicks._process(0.2)
	_check(told == [true], "takes clicks on the menu")
	StageSpace.streamed_mouse = avatar.joint_px(Ragdoll.Joint.CHEST)
	clicks._process(0.01)
	_check(told == [true], "says it only once")
	clicks._process(ClickThrough.REPEAT_S)
	_check(told == [true, true], "repeats it now and then")
	StageSpace.streamed_mouse = space.to_screen_px(list.position + list.size + Vector2(60.0, 0.0))
	clicks._process(0.01)
	_check(told == [true, true, false], "lets clicks pass at once beside it")
	list.hide()
	StageSpace.streamed_mouse = space.to_screen_px(list.position + list.size * 0.5)
	clicks._process(0.2)
	_check(told.count(true) == 2, "the closed menu is no obstacle")
	_check(clicks._applied.is_empty(), "still no region")
	StageSpace.streamed_mouse = Vector2.INF
	clicks.clicks_wanted.disconnect(note)
	clicks.use_switch(false)
	clicks._process(0.2)
	_check(not clicks._applied.is_empty(), "has a region again without the daemon")


func _test_region() -> void:
	var box := PackedVector2Array([Vector2(0, 0), Vector2(100, 0), Vector2(100, 200), Vector2(0, 200)])
	_check(is_equal_approx(ClickThrough.area(box), 20000.0), "measures a region")
	var size := Vector2(892, 768)
	# Spread wings, the body below and a feather that touches nothing.
	var body := ClickMask.new(size)
	_check(body.is_empty(), "starts empty")
	body.add_hull(PackedVector2Array([Vector2(400, 200), Vector2(480, 200), Vector2(480, 600), Vector2(400, 600)]))
	body.add_hull(PackedVector2Array([Vector2(410, 300), Vector2(200, 100), Vector2(240, 80)]))
	body.add_hull(PackedVector2Array([Vector2(470, 300), Vector2(680, 100), Vector2(640, 80)]))
	body.add_hull(PackedVector2Array([Vector2(700, 60), Vector2(720, 60), Vector2(720, 90)]))
	for inside: Vector2 in [Vector2(440, 400), Vector2(225, 100), Vector2(655, 100), Vector2(330, 210), Vector2(715, 70)]:
		_check(body.has_point(inside), "covered at %s" % inside)
	var outline: PackedVector2Array = ClickThrough.outline_of(body.grown(2), [] as Array[Rect2])
	_check(_covers(outline, PackedVector2Array([Vector2(440, 590), Vector2(225, 100), Vector2(715, 70), Vector2(482, 610)])), "one outline around all parts")
	for free: Vector2 in [Vector2(300, 400), Vector2(580, 400), Vector2(440, 100), Vector2(210, 300)]:
		_check(not body.has_point(free) and not Geometry2D.is_point_in_polygon(free, outline), "free below and between the wings at %s" % free)
	var hand := ClickMask.new(size)
	hand.add_hull(PackedVector2Array([Vector2(470, 400), Vector2(560, 380), Vector2(560, 400)]))
	_check(not body.grown(2).covers(hand), "notices a hand reaching out")
	body.add(hand)
	_check(body.covers(hand) and body.grown(2).covers(body), "then covers both without another change")
	# Partly outside of the window, and wider than one word.
	var edge := ClickMask.new(size)
	edge.add_hull(PackedVector2Array([Vector2(-50, -50), Vector2(900, -50), Vector2(900, 20), Vector2(-50, 20)]))
	_check(edge.has_point(Vector2(5, 5)) and edge.has_point(Vector2(885, 5)) and not edge.has_point(Vector2(400, 40)), "cut off at the border")
	edge.add_hull(PackedVector2Array([Vector2(10, 900), Vector2(20, 900), Vector2(20, 950)]))
	_check(not edge.has_point(Vector2(15, 765)), "nothing from outside")
