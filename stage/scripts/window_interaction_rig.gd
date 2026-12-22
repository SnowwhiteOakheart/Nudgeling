class_name WindowInteractionRig
extends Node
## Plays the four phases of push_window / pull_window:
##
##   APPROACH -> walk/float to the contact edge          (stage only)
##   DOCK     -> blend hand IK onto the edge, then report window_contact_reached
##   STRAIN   -> follow window_moved at 60 Hz, lean + strained face
##   RELEASE  -> on release_window: let go, relax, back to idle
##
## The daemon owns the real OS window; this rig never moves windows itself.
## A click on the avatar during an action sends action_interrupted.

enum Phase { IDLE, APPROACH, DOCK, STRAIN, RELEASE }

const APPROACH_TIMEOUT := 8.0
## Hurries on long ways so that it arrives within this time.
const APPROACH_TIME := 5.0
const DOCK_TIME := 0.3
const RELEASE_TIME := 0.35
## Vertical spacing of the two hands on the window edge (px, at 1:1 scale).
const HAND_SPREAD_PX := 46.0
## Keep hands this far inside the window's vertical range.
const EDGE_MARGIN_PX := 24.0
## Facing while docked: 1.0 = pure profile; 0.67 turns the body ~30° towards
## the camera so lean and strained face stay readable.
const PUSH_FACING := 0.67

var phase: Phase = Phase.IDLE

var _avatar: AvatarController
var _ipc: IpcClient
var _space: StageSpace

var _action_id: int = 0
var _window_id: int = 0
var _is_pull: bool = false
var _direction: float = 1.0
var _effort: float = 0.5
var _rect: Rect2i
var _contact_y: float = 0.0
var _ik_weight: float = 0.0
var _phase_time: float = 0.0
var _velocity: float = 0.0
var _contact_sent: bool = false


func setup(avatar: AvatarController, ipc: IpcClient, space: StageSpace) -> void:
	_avatar = avatar
	_ipc = ipc
	_space = space
	_avatar.arrived.connect(_on_arrived)
	_ipc.disconnected.connect(func() -> void:
		if phase != Phase.IDLE:
			_finish(false))


## Entry point for push_window ("push") and pull_window ("pull").
func begin(kind: String, msg: Dictionary) -> void:
	if phase != Phase.IDLE:
		# A new action supersedes the old one.
		_interrupt("animation_failed")
	_action_id = int(msg.get("action_id", 0))
	_window_id = int(msg.get("window", 0))
	_is_pull = kind == "pull"
	if _avatar.is_carried():
		_ipc.send("action_interrupted", {"action_id": _action_id, "reason": "user_interaction"})
		return
	_avatar.stop_gesture()
	_direction = -1.0 if str(msg.get("direction", "right")) == "left" else 1.0
	_effort = clampf(float(msg.get("effort", 0.5)), 0.0, 1.0)
	_rect = StageSpace.rect_from_dict(msg.get("window_rect", {}))
	_velocity = 0.0
	_ik_weight = 0.0
	_contact_sent = false

	var anchor: Vector2 = _anchor_for(_rect)
	var on_floor: bool = anchor.y >= _ground_at(_rect, anchor.x) - 1.0
	var walking: bool = on_floor and _space.layout.can_walk(_avatar.anchor_px, anchor)
	var speed: float = maxf(260.0 + 200.0 * (1.0 - _effort), _avatar.anchor_px.distance_to(anchor) / APPROACH_TIME)
	_avatar.busy = true
	_enter(Phase.APPROACH)
	_avatar.move_to(anchor, "walk" if walking else "float", speed)


## Streamed window position during STRAIN.
func on_window_moved(msg: Dictionary) -> void:
	if int(msg.get("action_id", -1)) != _action_id or phase == Phase.IDLE:
		return
	_rect = StageSpace.rect_from_dict(msg.get("window_rect", {}))
	_velocity = float(msg.get("velocity_px_per_s", 0.0))
	if phase == Phase.DOCK:
		_enter(Phase.STRAIN)
	# Body glued to the edge: the window position is the source of truth.
	_avatar.teleport(_anchor_for(_rect))


func on_release(msg: Dictionary) -> void:
	if int(msg.get("action_id", -1)) != _action_id or phase == Phase.IDLE:
		return
	_finish(str(msg.get("outcome", "completed")) == "completed")


## Called by MainStage when the user clicks the avatar.
func on_avatar_clicked() -> void:
	if phase != Phase.IDLE and phase != Phase.RELEASE:
		_interrupt("user_interaction")


# --- Geometry ---------------------------------------------------------------

## X of the window edge the hands touch.
func _edge_x(rect: Rect2i) -> float:
	var left: float = float(rect.position.x)
	var right: float = float(rect.end.x)
	if _is_pull:
		return right if _direction > 0.0 else left
	return left if _direction > 0.0 else right


## Which side of the edge the avatar stands on (-1 left of edge, +1 right).
func _side() -> float:
	return _direction if _is_pull else -_direction


## Feet position for a given window rect.
func _anchor_for(rect: Rect2i) -> Vector2:
	var hand_h: float = _avatar.hand_height_px()
	var top: float = float(rect.position.y) + EDGE_MARGIN_PX
	var bottom: float = float(rect.end.y) - EDGE_MARGIN_PX
	var desired_contact: float = clampf(float(rect.position.y) + rect.size.y * 0.55, top, maxf(top, bottom))
	# Stand on the floor if possible, float otherwise.
	var x: float = _edge_x(rect) + _side() * _avatar.reach_px()
	var feet_y: float = minf(_ground_at(rect, x), desired_contact + hand_h)
	_contact_y = clampf(feet_y - hand_h, top, maxf(top, bottom))
	return Vector2(x, feet_y)


## Floor below the avatar at `x`. Next to a window at the border that is the
## floor of the neighbouring monitor.
func _ground_at(rect: Rect2i, x: float) -> float:
	var layout: DesktopLayout = _space.layout
	return layout.walk_height(layout.index_at(Vector2(x, rect.get_center().y)), x)


func _update_hands() -> void:
	var x: float = _edge_x(_rect)
	var spread: float = HAND_SPREAD_PX * _space.pixels_per_meter() / 180.0
	_avatar.set_hand_targets_px(
		Vector2(x, _contact_y - spread * 0.5),
		Vector2(x, _contact_y + spread * 0.5),
		_ik_weight)


# --- Phase machine --------------------------------------------------------------

func _enter(next: Phase) -> void:
	phase = next
	_phase_time = 0.0
	match next:
		Phase.APPROACH:
			_avatar.set_expression(&"focused", 0.5, 300)
		Phase.DOCK:
			# Face the edge: push -> facing motion dir; pull -> facing the window.
			_avatar.rig.set_facing(-_side() * PUSH_FACING)
		Phase.STRAIN:
			_avatar.set_expression(&"strain", 0.4 + 0.6 * _effort, 250)
		Phase.RELEASE:
			_avatar.set_expression(&"strain", 0.0, 300)
			_avatar.set_expression(&"focused", 0.0, 300)
			_avatar.set_effort(0.0, 0.0)
		Phase.IDLE:
			_avatar.busy = false
			# Turn back towards the user.
			_avatar.rig.set_facing(0.0)
			_avatar.fall_to_floor()
	_avatar.state_changed.emit()


func _on_arrived() -> void:
	if phase == Phase.APPROACH:
		_enter(Phase.DOCK)


func _interrupt(reason: String) -> void:
	_ipc.send("action_interrupted", {"action_id": _action_id, "reason": reason})
	_finish(false)


func _finish(success: bool) -> void:
	_avatar.stop_moving()
	_enter(Phase.RELEASE)
	if success:
		_avatar.set_expression(&"happy", 0.9, 200)
		get_tree().create_timer(1.2).timeout.connect(func() -> void: _avatar.set_expression(&"happy", 0.0, 500))


func _process(delta: float) -> void:
	_phase_time += delta
	match phase:
		Phase.APPROACH:
			if _phase_time > APPROACH_TIMEOUT:
				_interrupt("unreachable")
		Phase.DOCK:
			_ik_weight = minf(_ik_weight + delta / DOCK_TIME, 1.0)
			_update_hands()
			if _ik_weight >= 1.0 and not _contact_sent:
				# Stay in DOCK until the first window_moved arrives.
				_contact_sent = true
				_ipc.send("window_contact_reached", {"action_id": _action_id, "window": _window_id})
		Phase.STRAIN:
			_ik_weight = 1.0
			_update_hands()
			var speed: float = clampf(absf(_velocity) / 300.0, 0.0, 1.0)
			var strain: float = _effort * (0.4 + 0.6 * speed)
			# Push: lean into the window; pull: lean back away from it.
			var lean: float = (0.4 + 0.6 * strain) * (-1.0 if _is_pull else 1.0)
			_avatar.set_effort(lean, strain)
		Phase.RELEASE:
			_ik_weight = maxf(_ik_weight - delta / RELEASE_TIME, 0.0)
			_update_hands()
			if _ik_weight <= 0.0:
				_enter(Phase.IDLE)
		_:
			pass
