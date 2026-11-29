class_name AvatarController
extends Node3D
## Model-agnostic avatar behaviour: locomotion in desktop pixel space,
## expression fading, mood, look-at (cursor tracking), lip-sync scheduling
## and hand IK pass-through. Talks only to the `AvatarRig` interface.

signal arrived
signal state_changed

## Optional VRM/glTF model (e.g. "res://avatars/buddy.vrm", imported by
## godot-vrm). Empty or missing -> procedural placeholder figure.
@export_file("*.vrm", "*.glb", "*.gltf", "*.tscn") var model_path: String = ""
@export var default_walk_speed_px: float = 220.0

const MOOD_EXPRESSIONS := {
	&"cheerful": [&"happy", 0.35],
	&"playful": [&"happy", 0.55],
	&"excited": [&"happy", 0.8],
	&"calm": [&"relaxed", 0.3],
	&"sleepy": [&"relaxed", 0.6],
	&"bored": [&"sad", 0.25],
	&"grumpy": [&"angry", 0.45],
}

var rig: AvatarRig
var space: StageSpace

## Current anchor (feet) in desktop pixels.
var anchor_px: Vector2 = Vector2.ZERO
var busy: bool = false

var _move_target: Vector2
var _move_speed: float = 0.0
var _moving: bool = false
var _move_state: StringName = AvatarRig.STATE_WALK

## expression -> {current, target, rate}
var _expressions: Dictionary = {}
var _mood_expression: StringName = &"neutral"

var _look_mode: String = "cursor"
var _look_point_px: Vector2

var _viseme_frames: Array = []
var _viseme_utterance: int = -1
var _viseme_start_ms: int = 0
var _blink_timer: float = 3.0


func setup(p_space: StageSpace) -> void:
	space = p_space
	rig = _load_rig()
	add_child(rig)
	# Start standing on the desktop floor, bottom-right area.
	var r: Rect2i = space.overlay_rect
	teleport(Vector2(r.position.x + r.size.x * 0.8, space.floor_y))


func _load_rig() -> AvatarRig:
	if model_path != "" and ResourceLoader.exists(model_path):
		var packed: PackedScene = load(model_path) as PackedScene
		if packed != null:
			var vrm := VrmAvatar.new()
			vrm.setup(packed.instantiate() as Node3D)
			return vrm
		push_warning("AvatarController: %s is not a scene, using placeholder" % model_path)
	return PlaceholderAvatar.new()


# --- Locomotion -------------------------------------------------------------

func teleport(screen_px: Vector2) -> void:
	anchor_px = screen_px
	_moving = false
	_sync_position()


func move_to(screen_px: Vector2, locomotion: String, speed_px: float) -> void:
	if locomotion == "teleport":
		teleport(screen_px)
		arrived.emit()
		return
	_move_target = screen_px
	_move_speed = speed_px if speed_px > 0.0 else default_walk_speed_px
	_move_state = AvatarRig.STATE_FLOAT if locomotion == "float" else AvatarRig.STATE_WALK
	_moving = true
	rig.set_body_state(_move_state)
	var dx: float = screen_px.x - anchor_px.x
	if absf(dx) > 2.0:
		rig.set_facing(signf(dx))


func stop_moving() -> void:
	_moving = false
	rig.set_body_state(AvatarRig.STATE_IDLE)


func _update_locomotion(delta: float) -> void:
	if not _moving:
		return
	var to_target: Vector2 = _move_target - anchor_px
	var step: float = _move_speed * delta
	if to_target.length() <= step:
		anchor_px = _move_target
		_moving = false
		rig.set_body_state(AvatarRig.STATE_IDLE)
		_sync_position()
		arrived.emit()
		return
	anchor_px += to_target.normalized() * step
	_sync_position()


func _sync_position() -> void:
	if space != null:
		global_position = space.screen_to_world(anchor_px)
	state_changed.emit()


# --- Expressions & mood -----------------------------------------------------

func set_expression(expression: StringName, weight: float, fade_ms: int) -> void:
	if expression == &"neutral":
		for key: StringName in _expressions.keys():
			_fade(key, 0.0, fade_ms)
		return
	_fade(expression, weight, fade_ms)


func _fade(expression: StringName, target: float, fade_ms: int) -> void:
	var entry: Dictionary = _expressions.get(expression, {"current": 0.0})
	entry["target"] = clampf(target, 0.0, 1.0)
	entry["rate"] = 1000.0 / maxf(float(fade_ms), 1.0)
	_expressions[expression] = entry


func apply_mood(msg: Dictionary) -> void:
	var label := StringName(str(msg.get("label", "calm")))
	rig.set_mood_style(label, float(msg.get("energy", 0.5)))
	if _mood_expression != &"neutral":
		_fade(_mood_expression, 0.0, 600)
	var mapping: Array = MOOD_EXPRESSIONS.get(label, [&"neutral", 0.0])
	_mood_expression = mapping[0]
	if _mood_expression != &"neutral":
		_fade(_mood_expression, float(mapping[1]), 600)


func _update_expressions(delta: float) -> void:
	for key: StringName in _expressions.keys():
		var e: Dictionary = _expressions[key]
		var current: float = move_toward(float(e["current"]), float(e["target"]), float(e["rate"]) * delta)
		e["current"] = current
		rig.set_expression_weight(key, current)
	# Autonomous blinking.
	_blink_timer -= delta
	if _blink_timer <= 0.0:
		_blink_timer = randf_range(2.5, 6.0)
		_fade(&"blink", 1.0, 60)
		get_tree().create_timer(0.12).timeout.connect(func() -> void: _fade(&"blink", 0.0, 80))


# --- Look-at ------------------------------------------------------------------

func set_look_target(target: Dictionary) -> void:
	_look_mode = str(target.get("kind", "cursor"))
	if _look_mode == "screen":
		_look_point_px = StageSpace.point_from_dict(target.get("point", {}))


func _update_look() -> void:
	match _look_mode:
		"cursor":
			# Global desktop position (works on Windows/X11; on Wayland only
			# while the cursor is over the overlay).
			var mouse: Vector2 = Vector2(DisplayServer.mouse_get_position())
			rig.set_look_target(space.screen_to_world(mouse, 0.6), 1.0)
		"screen":
			rig.set_look_target(space.screen_to_world(_look_point_px, 0.6), 1.0)
		"user":
			rig.set_look_target(space.camera.global_position, 1.0)
		_:
			rig.set_look_target(Vector3.ZERO, 0.0)


# --- Lip-sync -------------------------------------------------------------------

func queue_visemes(utterance_id: int, frames: Array) -> void:
	_viseme_utterance = utterance_id
	_viseme_frames = frames
	_viseme_start_ms = Time.get_ticks_msec()
	rig.set_talking(not frames.is_empty())


func stop_visemes(utterance_id: int) -> void:
	if utterance_id == _viseme_utterance:
		_viseme_frames = []
		rig.set_viseme(&"sil", 0.0)
		rig.set_talking(false)


func _update_visemes() -> void:
	if _viseme_frames.is_empty():
		return
	var t: int = Time.get_ticks_msec() - _viseme_start_ms
	var active: Dictionary = {}
	var finished: bool = true
	for f: Variant in _viseme_frames:
		var frame: Dictionary = f
		var start: int = int(frame.get("start_ms", 0))
		var end: int = start + int(frame.get("duration_ms", 0))
		if t < end:
			finished = false
		if t >= start and t < end:
			active = frame
	if finished:
		_viseme_frames = []
		rig.set_viseme(&"sil", 0.0)
		rig.set_talking(false)
	elif not active.is_empty():
		rig.set_viseme(StringName(str(active.get("viseme", "sil"))), float(active.get("weight", 1.0)))


# --- Window interaction hooks --------------------------------------------------

func set_hand_targets_px(left_px: Vector2, right_px: Vector2, weight: float) -> void:
	var left := Transform3D(Basis.IDENTITY, space.screen_to_world(left_px, 0.15))
	var right := Transform3D(Basis.IDENTITY, space.screen_to_world(right_px, -0.15))
	rig.set_hand_targets(left, right, weight)


func set_effort(lean: float, strain: float) -> void:
	rig.set_effort_pose(lean, strain)
	rig.set_body_state(AvatarRig.STATE_STRAIN if strain > 0.05 else AvatarRig.STATE_IDLE)


## Hand height and reach converted to desktop pixels.
func hand_height_px() -> float:
	return rig.get_hand_height() * space.pixels_per_meter()


func reach_px() -> float:
	return rig.get_reach() * space.pixels_per_meter()


## Screen-space bounding box of the avatar (desktop pixels).
func screen_bounds() -> Rect2i:
	var aabb: AABB = rig.get_world_aabb()
	var points := PackedVector2Array()
	for i: int in 8:
		points.append(space.world_to_screen(aabb.get_endpoint(i)))
	var rect := Rect2(points[0], Vector2.ZERO)
	for p: Vector2 in points:
		rect = rect.expand(p)
	return Rect2i(rect)


func _process(delta: float) -> void:
	if rig == null or space == null:
		return
	_update_locomotion(delta)
	_update_expressions(delta)
	_update_look()
	_update_visemes()
