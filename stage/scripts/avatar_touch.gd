class_name AvatarTouch
extends Node
## Turns mouse input on the avatar into touches: a tap, petting (wiggling the
## pointer over it without a button) and carrying it around by dragging.
##
## Only recognises what the user did and moves the body; how the buddy feels
## about it is decided by the daemon (`avatar_touched`, `avatar_carried`).

## The pointer must travel this far with the button down to pick the avatar up.
const DRAG_START_PX := 8.0
## So far beside the avatar a click still counts.
const EDGE_PX := 6.0
## Upper share of the body that counts as the head.
const HEAD_SHARE := 0.24
## Petted at `at` (pixels in the window).
signal petted(at: Vector2)

## Smallest petting swing, as a share of the body height.
const STROKE_SWING_SHARE := 0.09

var _avatar: AvatarController
var _interaction: WindowInteractionRig
var _ipc: IpcClient
var _space: StageSpace
var _stroke := StrokeDetector.new()

## Touching means something else while they play.
var game: HideAndSeek
var _pressed: bool = false
var _dragging: bool = false
var _press_px: Vector2
## Feet relative to the pointer while carried.
var _grip: Vector2


func setup(avatar: AvatarController, interaction: WindowInteractionRig, ipc: IpcClient, space: StageSpace) -> void:
	_avatar = avatar
	_interaction = interaction
	_ipc = ipc
	_space = space
	_measure()
	_avatar.model_changed.connect(_measure)
	_avatar.landed.connect(_on_landed)


func _measure() -> void:
	_stroke.min_swing = _avatar.rig.get_height() * _space.pixels_per_meter() * STROKE_SWING_SHARE


## Called by MainStage with every input event on the avatar.
func handle(event: InputEvent) -> void:
	var button := event as InputEventMouseButton
	if button != null and button.button_index == MOUSE_BUTTON_LEFT:
		if button.pressed and game != null and game.is_playing():
			game.find()
		elif button.pressed and is_on_avatar():
			_pressed = true
			_press_px = _pointer()
			_stroke.reset()
		elif _pressed:
			_release()
		return
	var motion := event as InputEventMouseMotion
	if motion == null or not is_on_avatar() or _pressed or (game != null and game.is_playing()):
		return
	if _stroke.move(motion.position, Time.get_ticks_msec() / 1000.0):
		_send_touch("stroke", _pointer())
		petted.emit(motion.position)


## The clickable region is a bit larger than the avatar.
func is_on_avatar() -> bool:
	return Rect2(_avatar.screen_bounds()).grow(EDGE_PX).has_point(_pointer())


func _process(_delta: float) -> void:
	if not _pressed:
		return
	# Polled: a fast drag can leave the clickable region between two updates.
	if (DisplayServer.mouse_get_button_state() & MOUSE_BUTTON_MASK_LEFT) == 0:
		_release()
		return
	var pointer: Vector2 = _pointer()
	if not _dragging and pointer.distance_to(_press_px) >= DRAG_START_PX:
		_dragging = true
		_grip = _avatar.anchor_px - _press_px
		_interaction.on_avatar_clicked()
		_avatar.pick_up(_press_px)
		_ipc.send("avatar_carried", {"state": "picked_up", "drop_px": 0})
	if _dragging:
		_avatar.carry_to(pointer + _grip, pointer)


func _release() -> void:
	_pressed = false
	if _dragging:
		_dragging = false
		_avatar.let_go()
		_ipc.send("avatar_let_go", {"seat": StageSpace.point_to_dict(_avatar.seat_px())})
	else:
		_send_touch("tap", _press_px)


func _on_landed(drop_px: float) -> void:
	_ipc.send("avatar_carried", {"state": "landed", "drop_px": int(roundf(drop_px))})


func _send_touch(kind: String, at: Vector2) -> void:
	var bounds: Rect2i = _avatar.screen_bounds()
	var head: bool = at.y < bounds.position.y + bounds.size.y * HEAD_SHARE
	_ipc.send("avatar_touched", {"touch": kind, "zone": "head" if head else "body"})


func _pointer() -> Vector2:
	return StageSpace.mouse_px()
