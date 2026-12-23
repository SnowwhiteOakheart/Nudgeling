class_name HideAndSeek
extends Node
## Hide and seek: the avatar announces it, vanishes and peeks out at a side of
## the desktop. A click finds it; after a while it comes out by itself. The
## daemon hears about it (`hide_and_seek`) and finds the words.

## `counting`, `found` or `not_found`.
signal announced(state: String)

enum Phase { OFF, COUNTING, VANISHED, HIDDEN }

## Sitting somewhere, it first comes down.
const PATIENCE_S := 6.0
const COUNT_S := 3.5
const VANISH_S := 1.2
## Gives itself away this often, and comes out after this long.
const GIGGLE_S := 14.0
const HIDE_S := 45.0
## How much of its half width stays outside of the monitor.
const OUTSIDE := 0.4
const COME_OUT_PX := 160.0
const COME_OUT_SPEED := 260.0

var _avatar: AvatarController
var _space: StageSpace
var _phase: Phase = Phase.OFF
var _time: float = 0.0
## Waits this much longer until the avatar is free to play.
var _patience: float = 0.0
var _next_giggle: float = 0.0
## Where it hides: x = monitor, y = side (-1 left, 1 right).
var _place := Vector2i(-1, 0)


func setup(avatar: AvatarController, space: StageSpace) -> void:
	_avatar = avatar
	_space = space


func is_playing() -> bool:
	return _phase != Phase.OFF


func is_hidden() -> bool:
	return _phase == Phase.HIDDEN


func start() -> void:
	if is_playing():
		return
	if not _avatar.is_free():
		_avatar.leave_seat()
		_patience = PATIENCE_S
		return
	_patience = 0.0
	_avatar.stop_gesture()
	_avatar.stop_moving()
	_enter(Phase.COUNTING)
	announced.emit("counting")


## The user clicked it.
func find() -> void:
	if is_hidden():
		_come_out()
		announced.emit("found")


## Something more important came up: back to where it can be seen.
func cancel() -> void:
	if _phase == Phase.HIDDEN:
		_come_out()
	_phase = Phase.OFF
	_patience = 0.0
	_avatar.visible = true


## Sides of the desktop where nothing follows, as in `_place`.
static func places(layout: DesktopLayout) -> Array[Vector2i]:
	var found: Array[Vector2i] = []
	for i: int in layout.screens.size():
		for side: int in [-1, 1]:
			if layout.neighbour(i, side) < 0:
				found.append(Vector2i(i, side))
	return found


## Feet of an avatar with `half_width` that peeks out at `place`.
static func spot(layout: DesktopLayout, place: Vector2i, half_width: float) -> Vector2:
	var screen: Rect2i = layout.screens[place.x]
	var edge: float = screen.end.x if place.y > 0 else screen.position.x
	return Vector2(edge + place.y * half_width * OUTSIDE, layout.floors[place.x])


func _enter(phase: Phase) -> void:
	_phase = phase
	_time = 0.0


func _process(delta: float) -> void:
	if _patience > 0.0:
		_patience -= delta
		if _avatar.is_free():
			start()
	if not is_playing():
		return
	_time += delta
	match _phase:
		Phase.COUNTING:
			if _time >= COUNT_S:
				_avatar.visible = false
				_enter(Phase.VANISHED)
		Phase.VANISHED:
			if _time >= VANISH_S:
				_slip_in()
		Phase.HIDDEN:
			if _time >= HIDE_S:
				_come_out()
				announced.emit("not_found")
			elif _time >= _next_giggle:
				_next_giggle += GIGGLE_S
				_avatar.play_gesture(&"nuzzle")


func _slip_in() -> void:
	var free: Array[Vector2i] = places(_space.layout)
	if free.size() > 1:
		free.erase(_place)
	_place = free.pick_random()
	_avatar.stop_gesture()
	_avatar.teleport(spot(_space.layout, _place, _avatar.screen_bounds().size.x * 0.5))
	_avatar.visible = true
	_next_giggle = GIGGLE_S
	_enter(Phase.HIDDEN)


func _come_out() -> void:
	_phase = Phase.OFF
	_avatar.stop_gesture()
	_avatar.move_to(_avatar.anchor_px - Vector2(_place.y * COME_OUT_PX, 0.0), "walk", COME_OUT_SPEED)
