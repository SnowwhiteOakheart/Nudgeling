class_name AvatarController
extends Node3D
## Model-agnostic avatar behaviour: locomotion in desktop pixel space,
## expression fading, mood, natural gaze, blinking, breathing, gestures, being
## carried and dropped, lip-sync scheduling and hand IK pass-through. Talks only to the `AvatarRig` interface.

signal arrived
signal state_changed
## Back on the floor after the user carried it; fall height in desktop pixels.
signal landed(drop_px: float)
## Stopped eating; `finished` = to the last bite.
signal model_changed
signal meal_over(finished: bool)
## Something it says to itself.
signal thought(text: String)

## Optional VRM/glTF model (e.g. "res://avatars/buddy.vrm", imported by
## godot-vrm). Empty or missing -> procedural placeholder figure.
@export_file("*.vrm", "*.glb", "*.gltf", "*.tscn") var model_path: String = ""
@export var default_walk_speed_px: float = 220.0

enum Carry { NONE, HELD, FALLING, LANDING, TUMBLING }
## On the way below a window, jumping up to it, hanging from its edge, pulling
## itself up, sitting on it. DROP: let go by the user, it falls onto the window.
## EXPLORE: walks around on it or gets down (`LedgeTrip`).
enum Perch { NONE, APPROACH, JUMP, HANG, PULL_UP, SEATED, DROP, EXPLORE }

## Jumping off a window (px/s) to the side and up.
const LEAP := Vector2(230.0, -520.0)
## Room beside the rope that shows and can be clicked (px).
const ROPE_ROOM_PX := 16.0

## Let go above a window it lands this close to its seat, or hops there.
const SEAT_NEAR_PX := 4.0
## How fast it drifts to the seat while falling (1/s).
const SEAT_DRIFT := 9.0

## Seconds the landing pose holds before the avatar stands again.
const LANDING_TIME := 0.7
## How quickly the gaze moves to a new target (1/s).
const GAZE_FOLLOW := 9.0
## Gaze shifts beyond this angle (radians) may come with a blink.
## Counts as moving this long after the window below it moved (s).
const SEAT_RIDE_S := 0.5
const BLINK_SHIFT := 0.3
const BLINK_SHIFT_SHARE := 0.6
## Carried speed (px/s) at which the body swings out fully.
const SWING_SPEED := 1400.0
const MAX_SWING := 0.55
## Fastest way up or down between two floors (px/s).
const CLIMB_SPEED := 420.0
## Walks at least this fast (px/s) to a seat, and arrives within this time (s).
const TO_SEAT_SPEED := 240.0
const TO_SEAT_TIME := 6.0
const JUMP_TIME := 0.75
## Edges it cannot jump over are caught with the hands: it hangs this long (s),
## then pulls itself up within this long. Times from OtakuSoul.
## Shortest and longest dance.
const DANCE_S := Vector2(6.0, 20.0)
const HANG_TIME := 1.1
const PULL_UP_TIME := 0.9
## Height of the edge above the feet while hanging, in body heights.
const REACH := 1.16
## Distance of each hand from the middle, in body heights.
const GRIP_WIDTH := 0.1
## The hands are a little in front of the body (m).
const GRIP_DEPTH := 0.06
## Turned a little to the side while sitting, so that the legs are visible.
const SEAT_FACING := 0.22
## The body takes this long (s) to go limp, to straighten in the air and to
## get up from the floor.
const LIMP_TIME := 0.15
const STRAIGHTEN_TIME := 0.4
const GET_UP_TIME := 0.9
## A ragdoll fall lasts at least and at most this long (s); in between it ends
## once the body lies nearly still (m/s).
const TUMBLE_TIME := Vector2(0.8, 3.5)
const LIES_STILL := 0.35
## Broken off in a hop or crouch it comes down (body heights/s) and gets up
## (1/s) this fast. A gesture itself is never faster.
const HOP_SINKS := 3.0
const SQUAT_RISES := 9.0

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
## Last mood from the daemon.
var _mood: Dictionary = {}
## Path of the model to change into, "" = none.
var _next_model: String = ""
var _mood_expression: StringName = &"neutral"

var _look_mode: String = "cursor"
var _look_point_px: Vector2

var _viseme_frames: Array = []
var _viseme_utterance: int = -1
var _viseme_start_ms: int = 0

var _time: float = 0.0
var _attention := GazeAttention.new()
var _blinker := Blinker.new()
var _breathing := Breathing.new()
var _gaze: Vector3 = Vector3(0, 0, 1)
var _gaze_goal: Vector3 = Vector3(0, 0, 1)
var _sleepiness: float = 0.0

var _gesture: StringName = &""
var _gesture_time: float = 0.0
var _gesture_length: float = 0.0
## Height of a hop (m) and bent knees of a gesture. Only for the picture:
## `anchor_px` stays on the floor.
var _hop: float = 0.0
var _squat: float = 0.0

var _carry: Carry = Carry.NONE
var _body := CarryPhysics.new()
var _carry_target: Vector2
## Where the pointer holds the avatar; decides which monitor it is on.
var _carry_pointer: Vector2
var _carried_by_user: bool = false
var _landing_time: float = 0.0
## Where to walk after landing (NAN = nowhere).
var _walk_after: float = NAN

var _perch: Perch = Perch.NONE
var _perch_window: int = 0
## Point on the upper edge of the window.
var _seat: Vector2
var _jump_from: Vector2
var _jump_time: float = 0.0
## The jump ends hanging from the edge.
var _climbs: bool = false
var _hands_on_edge: bool = false
var _swing: float = 0.0
## Hangs and falls as a ragdoll instead of dangling and landing on its feet.
var ragdoll_falls: bool = false
var _doll: Ragdoll
var _doll_weight: float = 0.0
var _tumble_time: float = 0.0
## What it does on the window while it explores it.
var _trip: LedgeTrip
var _trip_thought: String = ""
var _kit := AbseilKit.new()
## When the window it sits on last moved.
var _seat_moved_at: float = -INF
## World position of the root when the ragdoll was last updated.
var _doll_root: Vector3


func setup(p_space: StageSpace) -> void:
	space = p_space
	rig = _load_rig()
	add_child(rig)
	add_child(_kit)
	_kit.setup(space)
	# Start standing on the desktop floor, bottom-right area.
	var home: Rect2i = space.layout.screens[0]
	teleport(Vector2(home.position.x + home.size.x * 0.8, space.layout.floors[0]))
	space.aim_camera(anchor_px)
	_sync_position()


## The monitors changed: back onto a visible place if necessary.
func on_layout_changed() -> void:
	var layout: DesktopLayout = space.layout
	var screen: Rect2 = layout.screen_at(anchor_px).grow_individual(-CarryPhysics.SIDE_MARGIN, 0.0, -CarryPhysics.SIDE_MARGIN, 0.0)
	var at: Vector2 = anchor_px.clamp(screen.position, screen.end)
	at.y = minf(at.y, layout.floor_at(at))
	_moving = false
	_perch = Perch.NONE
	space.aim_camera(at)
	teleport(at)
	if not busy and not is_carried():
		rig.set_body_state(AvatarRig.STATE_IDLE)
		fall_to_floor()


func _load_rig() -> AvatarRig:
	if model_path != "":
		var vrm: VrmAvatar = _open_model(model_path)
		if vrm != null:
			return vrm
		push_warning("AvatarController: cannot use %s, using placeholder" % model_path)
	return PlaceholderAvatar.new()


func _open_model(path: String) -> VrmAvatar:
	var model: Node3D = Figures.open(path)
	if model == null:
		return null
	var vrm := VrmAvatar.new()
	vrm.setup(model)
	if vrm.skeleton == null:
		vrm.free()
		return null
	return vrm


## Turns into the model at `path` as soon as it stands still on the floor.
func change_model(path: String) -> void:
	if path != model_path:
		_next_model = path
		leave_seat()


func _update_model() -> void:
	if _next_model == "" or busy or is_carried() or _doll != null or _perch != Perch.NONE:
		return
	var path: String = _next_model
	_next_model = ""
	var next: VrmAvatar = _open_model(path)
	if next == null:
		push_warning("AvatarController: cannot use %s, staying as it is" % path)
		return
	stop_gesture()
	stop_moving()
	model_path = path
	remove_child(rig)
	rig.queue_free()
	rig = next
	add_child(rig)
	_sync_position()
	apply_mood(_mood)
	model_changed.emit()


# --- Locomotion -------------------------------------------------------------

func teleport(screen_px: Vector2) -> void:
	anchor_px = screen_px
	_moving = false
	_sync_position()


func move_to(screen_px: Vector2, locomotion: String, speed_px: float) -> void:
	var walking: bool = locomotion == "walk"
	if _perch > Perch.APPROACH:
		_perch = Perch.NONE
		if walking:
			_walk_after = screen_px.x
			_move_speed = speed_px
			fall_to_floor()
			return
	_perch = Perch.NONE
	if is_carried():
		return
	_start_moving(screen_px, locomotion, speed_px)


func _start_moving(screen_px: Vector2, locomotion: String, speed_px: float) -> void:
	var walking: bool = locomotion == "walk"
	if walking:
		# Only as far as the monitors are connected, on their floor line.
		var way: int = space.layout.index_at(anchor_px)
		screen_px.x = space.layout.walkable_x(anchor_px, screen_px.x, CarryPhysics.SIDE_MARGIN)
		screen_px.y = space.layout.walk_height(way, screen_px.x)
	if locomotion == "teleport":
		teleport(screen_px)
		arrived.emit()
		return
	_move_target = screen_px
	_move_speed = speed_px if speed_px > 0.0 else default_walk_speed_px
	_move_state = AvatarRig.STATE_FLOAT if locomotion == "float" else AvatarRig.STATE_WALK
	_moving = true
	rig.set_walk_speed(_move_speed / space.pixels_per_meter())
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
	if _move_state == AvatarRig.STATE_WALK and _is_on_walkway():
		_walk(delta)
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


## Standing on the floor or on a ramp between two floors.
func _is_on_walkway() -> bool:
	var way: int = space.layout.index_at(anchor_px)
	return absf(anchor_px.y - space.layout.walk_height(way, anchor_px.x)) < 2.0


## One step along the floor line; hovers up or down where two floors meet.
func _walk(delta: float) -> void:
	var way: int = space.layout.index_at(anchor_px)
	var x: float = move_toward(anchor_px.x, _move_target.x, _move_speed * delta)
	var y: float = space.layout.walk_height(way, x)
	# On a steep ramp the way gets longer: slow down so it does not shoot up.
	var climb: float = absf(y - anchor_px.y)
	var most: float = maxf(_move_speed, CLIMB_SPEED) * delta
	if climb > most:
		x = lerpf(anchor_px.x, x, most / climb)
		y = space.layout.walk_height(way, x)
	var on_ramp: bool = absf(y - space.layout.floor_at(Vector2(x, y))) > 2.0
	rig.set_body_state(AvatarRig.STATE_FLOAT if on_ramp else AvatarRig.STATE_WALK)
	anchor_px = Vector2(x, y)
	_sync_position()
	if is_equal_approx(x, _move_target.x):
		anchor_px.x = _move_target.x
		_moving = false
		rig.set_body_state(AvatarRig.STATE_IDLE)
		arrived.emit()


func _sync_position() -> void:
	if space != null:
		global_position = space.screen_to_world(anchor_px) + Vector3.UP * _hop
	state_changed.emit()


# --- Sitting on windows ---------------------------------------------------------

## Goes to the point `seat` on the upper edge of a window and sits down there.
func sit_on(window: int, seat: Vector2) -> void:
	if not busy and (_carry == Carry.FALLING or _carry == Carry.TUMBLING):
		_drop_onto(window, seat)
		return
	if busy or is_carried():
		return
	stop_gesture()
	if _perch == Perch.SEATED or anchor_px.y < space.layout.floor_at(anchor_px) - 1.0:
		_perch_window = window
		_seat = seat
		_jump()
		return
	_perch = Perch.APPROACH
	_perch_window = window
	_seat = seat
	if space.layout.can_walk(anchor_px, seat):
		var speed: float = maxf(TO_SEAT_SPEED, absf(seat.x - anchor_px.x) / TO_SEAT_TIME)
		_start_moving(seat, "walk", speed)
	else:
		_jump()


## The user let go above a window: it lands on the edge, not on the floor.
func _drop_onto(window: int, seat: Vector2) -> void:
	_perch_window = window
	_seat = seat
	_jump_from = anchor_px
	if _carry == Carry.TUMBLING:
		_carry = Carry.FALLING
		_tumble_time = 0.0
		rig.set_body_state(AvatarRig.STATE_FALL)
	_perch = Perch.DROP
	if _body.feet.y > _seat_anchor().y:
		_end_drop()


## Reached the height of the seat.
func _end_drop() -> void:
	_carry = Carry.NONE
	anchor_px = _body.feet
	if absf(anchor_px.x - _seat.x) <= SEAT_NEAR_PX and absf(anchor_px.y - _seat_anchor().y) <= SEAT_NEAR_PX:
		_sit()
	else:
		_jump()
	landed.emit(_body.drop_height())


## The seat's height above the feet is where the user let go of it.
func seat_px() -> Vector2:
	return anchor_px - Vector2(0.0, rig.get_seat_height() * space.pixels_per_meter())


## The user moved the window.
func move_seat(window: int, seat: Vector2) -> void:
	if _perch == Perch.NONE or window != _perch_window:
		return
	_seat = seat
	_seat_moved_at = _time
	if _perch == Perch.APPROACH and _moving:
		_move_target.x = space.layout.walkable_x(anchor_px, seat.x, CarryPhysics.SIDE_MARGIN)


## Gets up and hops down.
func leave_seat() -> void:
	if _perch == Perch.NONE:
		return
	var walking: bool = _perch == Perch.APPROACH
	_perch = Perch.NONE
	rig.set_facing(0.0)
	if walking:
		stop_moving()
	else:
		fall_to_floor()


## Id of the window it sits on or walks around on, 0 = none.
func seated_on() -> int:
	return _perch_window if _perch == Perch.SEATED or _perch == Perch.EXPLORE else 0


## Gets up from its seat, walks to the corner at `edge`, looks down there and
## thinks `text`. Then it gets down (`descent`: jump, climb, rope) or, if that
## is empty, sits down at `seat`. `depth`: length of the window's side.
func explore(window: int, seat: Vector2, edge: Vector2, depth: float, descent: StringName, text: String) -> void:
	if _perch != Perch.SEATED or window != _perch_window or busy:
		return
	stop_gesture()
	var ppm: float = space.pixels_per_meter()
	_trip = LedgeTrip.new(_seat.x - seat.x, rig.get_seat_height() * ppm, rig.get_height() * ppm, edge.x - seat.x, depth, descent)
	_trip_thought = text
	_seat = seat
	_perch = Perch.EXPLORE


func _update_trip(delta: float) -> void:
	if _trip == null:
		return
	if _perch != Perch.EXPLORE:
		_end_trip()
		return
	var before: LedgeTrip.Step = _trip.step
	# The floor on the side where it gets down.
	var floor_y: float = space.layout.floor_at(Vector2(_seat.x + _trip.edge_x + _trip.side * 60.0, _seat.y))
	_trip.update(delta, floor_y - _seat.y)
	anchor_px = _seat + _trip.feet
	_sync_position()
	if _trip.is_walking():
		rig.set_walk_speed(_trip.walk_speed / space.pixels_per_meter())
	if _trip.step == LedgeTrip.Step.LOOK and before != _trip.step and _trip_thought != "":
		thought.emit(_trip_thought)
	if _trip.step == LedgeTrip.Step.THROW and before != _trip.step:
		var long: float = floor_y - _seat.y + rig.get_height() * 0.2 * space.pixels_per_meter()
		space.make_room(long, long)
	_pose_for(_trip)
	_kit.follow(_trip, _seat, floor_y, joint_px(Ragdoll.Joint.R_HAND), delta)
	if not _trip.is_over():
		return
	var last: LedgeTrip.Step = _trip.step
	var side: float = _trip.side
	_end_trip()
	match last:
		LedgeTrip.Step.SEATED:
			_jump_from = anchor_px
			_sit()
		LedgeTrip.Step.DOWN:
			_perch = Perch.NONE
			rig.set_facing(0.0)
		_:
			_perch = Perch.NONE
			fall_to_floor()
			if last == LedgeTrip.Step.JUMPED:
				_body.velocity = Vector2(side * LEAP.x, LEAP.y)
				rig.set_facing(side * 0.5)


func _pose_for(trip: LedgeTrip) -> void:
	rig.set_body_state(trip.state)
	rig.set_facing(trip.facing)
	rig.set_effort_pose(trip.lean, 1.0)
	rig.set_crouch(trip.crouch)
	var at: Array[Vector3] = []
	for p: Vector3 in trip.hands + trip.soles:
		at.append(space.screen_to_world(_seat + Vector2(p.x, p.y), p.z * rig.get_height()))
	rig.set_hand_targets(Transform3D(Basis.IDENTITY, at[0]), Transform3D(Basis.IDENTITY, at[1]), trip.hand_weight)
	rig.set_sole_targets(at[2], at[3], trip.sole_weight)


## It is over, or something came in between: hands and props away.
func _end_trip() -> void:
	_trip = null
	_kit.put_away()
	space.make_room(0.0, 0.0)
	rig.set_effort_pose(0.0, 0.0)
	rig.set_crouch(0.0)
	rig.set_hand_targets(Transform3D.IDENTITY, Transform3D.IDENTITY, 0.0)
	rig.set_sole_targets(Vector3.ZERO, Vector3.ZERO, 0.0)
	if not is_carried() and not busy and not _moving and _perch != Perch.JUMP:
		rig.set_body_state(AvatarRig.STATE_IDLE)


## Where the props are inside the stage window. They stay the same while the
## avatar moves: every change of the clickable region makes it flicker.
func prop_rects() -> Array[Rect2]:
	var rects: Array[Rect2] = []
	if _trip == null or not _trip.has_kit():
		return rects
	var feet: Vector2 = space.to_local_px(anchor_px)
	if _trip.step < LedgeTrip.Step.THROW:
		var peg := Vector2(feet.x + _trip.edge_x - _trip.feet.x, feet.y)
		rects.append(Rect2(peg, Vector2.ZERO).grow_individual(_trip.height * 0.12, _trip.height * 0.4, _trip.height * 0.12, 6.0))
		return rects
	# The rope as seen from where it stands and from where it will hang.
	var hangs: float = feet.x + _trip.edge_x - _trip.rope_x()
	var band := Rect2(hangs, 0.0, 0.0, space.window_rect.size.y)
	band = band.expand(Vector2(hangs + _trip.side * 0.14 * _trip.height, 0.0))
	band = band.expand(Vector2(hangs - _trip.side * LedgeTrip.PEG_DISTANCE * _trip.height, 0.0))
	if _trip.step < LedgeTrip.Step.ABSEIL:
		band = band.expand(Vector2(feet.x + _trip.edge_x - _trip.work_x() - _trip.side * LedgeTrip.PEG_DISTANCE * _trip.height, 0.0))
		band = band.expand(Vector2(feet.x + _trip.edge_x - _trip.work_x() + _trip.side * 0.3 * _trip.height, 0.0))
	rects.append(band.grow_individual(ROPE_ROOM_PX, 0.0, ROPE_ROOM_PX, 0.0))
	return rects


## Sits or is on the way to a seat.
func is_seat_bound() -> bool:
	return _perch != Perch.NONE


## Root position with the seat at `_seat`.
func _seat_anchor() -> Vector2:
	return _seat + Vector2(0.0, rig.get_seat_height() * space.pixels_per_meter())


## Root position while it hangs from the edge by its hands.
func _hang_anchor() -> Vector2:
	return _seat + Vector2(0.0, rig.get_height() * REACH * space.pixels_per_meter())


func _hold_edge(weight: float) -> void:
	_hands_on_edge = true
	var grip := Vector2(rig.get_height() * GRIP_WIDTH * space.pixels_per_meter(), 0.0)
	# It faces the viewer: its left hand is on the right.
	var left := Transform3D(Basis.IDENTITY, space.screen_to_world(_seat + grip, GRIP_DEPTH))
	var right := Transform3D(Basis.IDENTITY, space.screen_to_world(_seat - grip, GRIP_DEPTH))
	rig.set_hand_targets(left, right, weight)


func _jump() -> void:
	_moving = false
	_climbs = _hang_anchor().y < anchor_px.y - 1.0
	_perch = Perch.JUMP
	_jump_from = anchor_px
	_jump_time = 0.0
	rig.set_facing(clampf((_seat.x - anchor_px.x) / 200.0, -1.0, 1.0))
	rig.set_body_state(AvatarRig.STATE_JUMP)


func _update_perch(delta: float) -> void:
	_update_trip(delta)
	if _hands_on_edge and (_perch < Perch.JUMP or _perch > Perch.PULL_UP):
		_hands_on_edge = false
		set_hand_targets_px(anchor_px, anchor_px, 0.0)
	match _perch:
		Perch.APPROACH:
			if not _moving:
				_jump()
		Perch.JUMP:
			var to: Vector2 = _hang_anchor() if _climbs else _seat_anchor()
			var way: float = _jump_from.distance_to(to)
			_jump_time += delta
			var share: float = clampf(_jump_time / (JUMP_TIME + way / 1600.0), 0.0, 1.0)
			# Up over the edge, then down onto it; or up until it can grab it.
			var arc: float = 0.0 if _climbs else sin(share * PI) * minf(70.0, way * 0.25)
			anchor_px = _jump_from.lerp(to, smoothstep(0.0, 1.0, share)) - Vector2(0.0, arc)
			_sync_position()
			if _climbs:
				_hold_edge(smoothstep(0.55, 0.95, share))
			if share >= 1.0 and _climbs:
				_perch = Perch.HANG
				_jump_time = 0.0
				rig.set_facing(0.0)
			elif share >= 1.0:
				_sit()
		Perch.HANG:
			_jump_time += delta
			anchor_px = _hang_anchor()
			_sync_position()
			_hold_edge(1.0)
			if _jump_time >= HANG_TIME:
				_perch = Perch.PULL_UP
				_jump_time = 0.0
		Perch.PULL_UP:
			_jump_time += delta
			var lift: float = clampf(_jump_time / PULL_UP_TIME, 0.0, 1.0)
			anchor_px = _hang_anchor().lerp(_seat_anchor(), smoothstep(0.0, 1.0, lift))
			_sync_position()
			_hold_edge(1.0 - smoothstep(0.8, 1.0, lift))
			# The legs are up before the hands let go.
			if lift >= 0.55 and _jump_time - delta < 0.55 * PULL_UP_TIME:
				rig.set_body_state(AvatarRig.STATE_SIT)
			if lift >= 1.0:
				_sit()
		Perch.SEATED:
			var at: Vector2 = _seat_anchor()
			if at != anchor_px:
				anchor_px = at
				_sync_position()


func _sit() -> void:
	_perch = Perch.SEATED
	rig.set_facing(SEAT_FACING if _jump_from.x <= _seat.x else -SEAT_FACING)
	rig.set_body_state(AvatarRig.STATE_SIT)


# --- Carrying & falling -------------------------------------------------------

## Stands (or walks) on the floor with nothing important to do.
func is_free() -> bool:
	return not busy and not is_carried() and _doll == null and _perch == Perch.NONE


## The user holds it or just let it go.
func is_in_hand() -> bool:
	return is_carried() and _carried_by_user


## True while the avatar is held by the user, falls or gets up again.
func is_carried() -> bool:
	return _carry != Carry.NONE


## The user picked the avatar up; `carry_to()` moves it from now on.
## `pointer_px` is where it was grabbed: it dangles from that part of its body.
func pick_up(pointer_px: Vector2 = Vector2.INF) -> void:
	_moving = false
	_perch = Perch.NONE
	_walk_after = NAN
	stop_gesture()
	_body.feet = anchor_px
	_body.velocity = Vector2.ZERO
	_carry_target = anchor_px
	_carry_pointer = anchor_px if pointer_px == Vector2.INF else pointer_px
	_carried_by_user = true
	_carry = Carry.HELD
	rig.set_facing(0.0)
	rig.set_body_state(AvatarRig.STATE_HELD)
	_doll = rig.make_ragdoll(Vector3.ZERO) if ragdoll_falls else null
	rig.set_ragdoll(_doll, 0.0)
	if _doll != null:
		_doll_weight = 0.0
		_doll.grab(grabbed_joint(_carry_pointer), space.screen_to_world(_carry_pointer))


## Where the feet should be while the pointer carries it (desktop pixels).
func carry_to(feet_px: Vector2, pointer_px: Vector2) -> void:
	_carry_target = feet_px
	_carry_pointer = pointer_px


## The user let go: the avatar falls, thrown with the speed of the mouse.
func let_go() -> void:
	if _carry == Carry.HELD:
		_start_falling()


## Drops an avatar that floats (after pushing a high window) to the floor.
func fall_to_floor() -> void:
	if _carry != Carry.NONE or anchor_px.y >= space.layout.floor_at(anchor_px) - 1.0:
		return
	_moving = false
	_body.feet = anchor_px
	_body.velocity = Vector2.ZERO
	_body.drop_from = anchor_px.y
	_carried_by_user = false
	_start_falling()


## Part of the body at `pointer_px` that a hand can hold.
func grabbed_joint(pointer_px: Vector2) -> Ragdoll.Joint:
	var best: Ragdoll.Joint = Ragdoll.Joint.CHEST
	var best_distance: float = INF
	for joint: int in Ragdoll.COUNT:
		if joint == Ragdoll.Joint.HIPS or joint == Ragdoll.Joint.NECK:
			continue
		var distance: float = space.world_to_screen(_doll.pos[joint]).distance_to(pointer_px)
		if distance < best_distance:
			best_distance = distance
			best = joint as Ragdoll.Joint
	# By the collar: held at the chest it would fold over.
	return Ragdoll.Joint.NECK if best == Ragdoll.Joint.CHEST else best


func _start_falling() -> void:
	if _doll != null:
		_doll.let_go()
		_body.velocity = _px_per_s(_doll.velocity())
	if _doll != null and ragdoll_falls and _carried_by_user:
		_carry = Carry.TUMBLING
		_tumble_time = 0.0
		return
	_carry = Carry.FALLING
	rig.set_facing(0.0)
	rig.set_body_state(AvatarRig.STATE_FALL)


func _px_per_s(velocity: Vector3) -> Vector2:
	return Vector2(velocity.x, -velocity.y) * space.pixels_per_meter()


## Moves the ragdoll and puts the root where its hips would stand.
func _step_doll(delta: float) -> void:
	var hips_px: Vector2 = space.world_to_screen(_doll.pos[Ragdoll.Joint.HIPS])
	var at: Vector2 = _carry_pointer if _carry == Carry.HELD else hips_px
	var area: Rect2 = space.layout.free_area(at)
	_doll.floor_y = space.screen_to_world(Vector2(at.x, space.layout.floor_at(at))).y
	_doll.walls = Vector2(space.screen_to_world(area.position).x, space.screen_to_world(area.end).x)
	_doll.hand = space.screen_to_world(at)
	_doll.step(delta)
	hips_px = space.world_to_screen(_doll.pos[Ragdoll.Joint.HIPS])
	anchor_px = hips_px + Vector2(0.0, rig.get_hips_height() * space.pixels_per_meter())
	_body.feet = anchor_px
	_sync_position()


func _update_doll(delta: float) -> void:
	if _doll == null:
		return
	if _carry == Carry.HELD or _carry == Carry.TUMBLING:
		_doll_weight = minf(_doll_weight + delta / LIMP_TIME, 1.0)
		_step_doll(delta)
	else:
		# Falls together with the root while it straightens.
		var moved: Vector3 = space.screen_to_world(anchor_px) - _doll_root
		_doll.shift(moved)
		var time: float = GET_UP_TIME if _tumble_time > 0.0 else STRAIGHTEN_TIME
		_doll_weight -= delta / time
	if _doll_weight <= 0.0:
		_doll = null
		_tumble_time = 0.0
	_doll_root = space.screen_to_world(anchor_px)
	rig.set_ragdoll(_doll, smoothstep(0.0, 1.0, _doll_weight))


## Desktop pixel of a hand, foot or the head (for demos).
func joint_px(joint: Ragdoll.Joint) -> Vector2:
	var doll: Ragdoll = _doll if _doll != null else rig.make_ragdoll(Vector3.ZERO)
	return space.world_to_screen(doll.pos[joint]) if doll != null else anchor_px


## Lies still or tumbled long enough: gets up where it is.
func _update_tumble(delta: float) -> void:
	_tumble_time += delta
	_body.drop_from = minf(_body.drop_from, anchor_px.y)
	if _tumble_time < TUMBLE_TIME.x or (_doll.speed() > LIES_STILL and _tumble_time < TUMBLE_TIME.y):
		return
	anchor_px.y = space.layout.floor_at(anchor_px)
	_body.feet = anchor_px
	_carry = Carry.LANDING
	_landing_time = 0.0
	_sync_position()
	rig.set_body_state(AvatarRig.STATE_LAND)
	landed.emit(_body.drop_height())


func _update_carry(delta: float) -> void:
	var swing_goal: float = 0.0
	_update_doll(delta)
	match _carry:
		Carry.TUMBLING:
			_update_tumble(delta)
		Carry.HELD when _doll != null:
			_body.velocity = _px_per_s(_doll.velocity())
			_body.drop_from = anchor_px.y
		Carry.HELD:
			# The feet may point below a small monitor, the pointer never does.
			var held_at := Vector2(_carry_target.x, _carry_pointer.y)
			_body.hold(_carry_target, space.layout.free_area(held_at), space.layout.floor_at(held_at), delta)
			swing_goal = clampf(-_body.velocity.x / SWING_SPEED, -1.0, 1.0) * MAX_SWING
		Carry.FALLING:
			if _perch == Perch.DROP:
				_body.velocity.x = 0.0
				_body.feet.x = lerpf(_body.feet.x, _seat.x, 1.0 - exp(-SEAT_DRIFT * delta))
				if _body.fall(space.layout.free_area(_body.feet), _seat_anchor().y, delta):
					_end_drop()
			elif _body.fall(space.layout.free_area(_body.feet), space.layout.floor_at(_body.feet), delta):
				_carry = Carry.LANDING
				_landing_time = 0.0
				rig.set_body_state(AvatarRig.STATE_LAND)
				if _carried_by_user:
					landed.emit(_body.drop_height())
		Carry.LANDING:
			_landing_time += delta
			if _landing_time >= LANDING_TIME and _doll == null:
				_carry = Carry.NONE
				rig.set_body_state(AvatarRig.STATE_IDLE)
				if not is_nan(_walk_after):
					_start_moving(Vector2(_walk_after, anchor_px.y), "walk", _move_speed)
					_walk_after = NAN
	_swing = lerpf(_swing, swing_goal, 1.0 - exp(-7.0 * delta))
	rig.set_swing(_swing + (_trip.swing if _trip != null else 0.0))
	if _carry != Carry.NONE:
		anchor_px = _body.feet
		_sync_position()


# --- Gestures -----------------------------------------------------------------

func play_gesture(gesture: StringName) -> void:
	if not GesturePose.is_known(gesture):
		push_warning("AvatarController: unknown gesture '%s'" % gesture)
		return
	if busy or is_carried() or _perch == Perch.EXPLORE:
		return
	stop_gesture()
	if _perch == Perch.NONE and _moving:
		# Not while walking: it stops for it.
		stop_moving()
	if _perch != Perch.NONE and GesturePose.STANDING_ONLY.has(gesture):
		gesture = &"cheer"
	if _perch == Perch.NONE and GesturePose.FACES_USER.has(gesture):
		rig.set_facing(0.0)
	_gesture = gesture
	_gesture_length = GesturePose.duration(gesture)
	if gesture == &"dance":
		var length: float = rig.choose_dance()
		if length > 0.0:
			_gesture_length = dance_length(length)
	if gesture == &"sulk":
		# Turned away from the user.
		rig.set_facing(-0.6)


## Whole rounds of a clip, so that a dance does not break off in the middle.
static func dance_length(clip_length: float) -> float:
	return minf(ceilf(DANCE_S.x / clip_length) * clip_length, DANCE_S.y)


func is_gesturing() -> bool:
	return _gesture != &""


func is_eating() -> bool:
	return _gesture == &"eat"


## Seconds since the current gesture began.
func gesture_time() -> float:
	return _gesture_time


func stop_gesture() -> void:
	if _gesture == &"":
		return
	var ate: bool = is_eating()
	var finished: bool = _gesture_time >= _gesture_length
	if _gesture == &"sulk" and not _moving:
		rig.set_facing(SEAT_FACING if _perch == Perch.SEATED else 0.0)
	_gesture = &""
	_gesture_time = 0.0
	rig.set_gesture(&"", 0.0)
	if ate:
		if _viseme_frames.is_empty():
			rig.set_viseme(&"sil", 0.0)
		meal_over.emit(finished)


## Hop and bent knees of the gesture, or what is left of them.
func _update_offsets(delta: float) -> void:
	var height: float = rig.get_height()
	var hop: float = GesturePose.hop(_gesture, _gesture_time) * height
	hop = maxf(hop, _hop - HOP_SINKS * height * delta)
	if hop != _hop:
		_hop = maxf(hop, 0.0)
		_sync_position()
	if _trip != null:
		# Bends its knees itself.
		_squat = 0.0
		return
	var squat: float = maxf(GesturePose.squat(_gesture, _gesture_time), _squat - SQUAT_RISES * delta)
	if squat != _squat:
		_squat = maxf(squat, 0.0)
		rig.set_crouch(_squat)


func _update_gesture(delta: float) -> void:
	if _gesture == &"":
		return
	_gesture_time += delta
	var lost_floor: bool = (is_carried() or _perch != Perch.NONE) and GesturePose.STANDING_ONLY.has(_gesture)
	if busy or _moving or lost_floor or _gesture_time >= _gesture_length:
		stop_gesture()
	else:
		rig.set_gesture(_gesture, _gesture_time)
		if is_eating() and _viseme_frames.is_empty():
			rig.set_viseme(&"aa", GesturePose.eating_mouth(_gesture_time))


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
	_mood = msg
	var label := StringName(str(msg.get("label", "calm")))
	rig.set_mood_style(label, float(msg.get("energy", 0.5)))
	_sleepiness = 1.0 if label == &"sleepy" else 0.0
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
	# Autonomous blinking on top of a requested `blink` weight.
	var requested: float = float((_expressions.get(&"blink", {}) as Dictionary).get("current", 0.0))
	rig.set_expression_weight(&"blink", maxf(requested, _blinker.update(_time)))


func _update_breath(delta: float) -> void:
	var effort: float = 0.0
	if _carry == Carry.HELD or _carry == Carry.FALLING:
		effort = clampf(_body.velocity.length() / SWING_SPEED, 0.0, 1.0)
	elif _moving or busy:
		effort = 0.45
	rig.set_breath(_breathing.update(delta, effort, _sleepiness))


# --- Look-at ------------------------------------------------------------------

func set_look_target(target: Dictionary) -> void:
	_look_mode = str(target.get("kind", "cursor"))
	if _look_mode == "screen":
		_look_point_px = StageSpace.point_from_dict(target.get("point", {}))


func _update_look(delta: float) -> void:
	if _look_mode == "none" or _gesture == &"sulk" or _doll != null:
		rig.set_look_target(Vector3.ZERO, 0.0)
		return
	var eyes: Vector3 = rig.get_eye_position()
	var at: Vector3 = space.camera.global_position
	var side: float = GesturePose.pointing_side(_gesture)
	match _look_mode:
		_ when side != 0.0:
			at = eyes + Vector3(side * 0.8, -0.05, 1.0)
		_ when _gesture == &"nod" or _gesture == &"shake_head":
			pass
		_ when _trip != null and _trip.look.is_finite():
			at = space.screen_to_world(_seat + _trip.look, 0.1)
		"cursor":
			at = _attention_point(eyes)
		"screen":
			at = space.screen_to_world(_look_point_px, 0.6)
	var goal: Vector3 = (at - eyes).normalized()
	if goal.is_zero_approx():
		return
	if goal.angle_to(_gaze_goal) > BLINK_SHIFT and randf() < BLINK_SHIFT_SHARE:
		_blinker.soon(_time)
	_gaze_goal = goal
	_gaze = _gaze.lerp(goal, 1.0 - exp(-GAZE_FOLLOW * delta)).normalized()
	if _gaze.is_zero_approx():
		_gaze = goal
	# Seen from behind the user is nowhere to be looked at.
	rig.set_look_target(eyes + _gaze, 1.0 - GesturePose.weight(_gesture, _gesture_time) if _gesture == &"turn_around" else 1.0)


## World point the relaxed avatar looks at: pointer, user or somewhere else.
func _attention_point(eyes: Vector3) -> Vector3:
	var mouse: Vector2 = StageSpace.mouse_px()
	var body_px: float = rig.get_height() * space.pixels_per_meter()
	_attention.see(_time, (mouse - space.world_to_screen(eyes)) / body_px, mouse / body_px)
	match _attention.update(_time, not _viseme_frames.is_empty()):
		GazeAttention.Target.POINTER:
			return space.screen_to_world(mouse, 0.6)
		GazeAttention.Target.AWAY:
			return eyes + Vector3(_attention.away.x, _attention.away.y, 1.0)
	return space.camera.global_position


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


## Does it move so much that every frame counts?
func is_lively() -> bool:
	return _moving or busy or is_carried() or is_gesturing() or _time - _seat_moved_at < SEAT_RIDE_S \
		or (_perch > Perch.APPROACH and _perch != Perch.SEATED) or not _viseme_frames.is_empty()


## Screen-space bounding box of the avatar (desktop pixels).
func screen_bounds() -> Rect2i:
	var aabb: AABB = rig.get_world_aabb()
	aabb.position.y -= _hop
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
	_time += delta
	_update_model()
	_update_locomotion(delta)
	_update_perch(delta)
	_update_carry(delta)
	space.aim_camera(anchor_px, delta)
	_update_gesture(delta)
	_update_offsets(delta)
	_update_expressions(delta)
	_update_breath(delta)
	_update_look(delta)
	_update_visemes()
