extends Node3D
## Root of the overlay: sets up the transparent window around the avatar,
## wires IPC <-> avatar <-> window interaction rig, routes daemon messages
## and reports avatar state/clicks back.

const STAGE_VERSION := "0.1.0"
## Room in the window beside the avatar and above its head for bubble and chat.
## At a scale of 100 %, see `UiStyle`.
const UI_ROOM := Vector2(StageMenu.WIDTH + 56.0, 330.0)
## How often to look for plugged or rearranged monitors (s).
const LAYOUT_CHECK_S := 2.0
## Stands in for the monitor if there is none.
const NO_SCREEN := Rect2i(0, 0, 1920, 1080)
## Frames per second while something happens and while it only breathes.
const LIVELY_FPS := 120
const CALM_FPS := 30
## Stays lively this long afterwards (s).
const CALM_AFTER := 0.6
## How long a thought is shown.
const THOUGHT_MS := 3200
## The daemon gets this long to end everything (s).
const QUIT_PATIENCE := 3.0
const DEMO_GRIPS := {
	&"grab_hand": Ragdoll.Joint.R_HAND,
	&"grab_foot": Ragdoll.Joint.L_FOOT,
	&"grab_head": Ragdoll.Joint.HEAD_TOP,
	&"grab_body": Ragdoll.Joint.CHEST,
}
## Avatar scale: how many screen pixels one meter covers on the avatar plane.
@export var pixels_per_meter: float = 190.0
@export var camera_fov: float = 30.0
## Monitor index to stay on (-1 = all monitors).
@export var screen_index: int = -1

@onready var camera: Camera3D = $Camera3D
@onready var ipc: IpcClient = $IpcClient
@onready var avatar: AvatarController = $AvatarController
@onready var interaction: WindowInteractionRig = $WindowInteractionRig
@onready var click_through: ClickThrough = $ClickThrough
@onready var touch: AvatarTouch = $AvatarTouch
@onready var bubble: SpeechBubble = $UI/SpeechBubble
@onready var menu: StageMenu = $UI/StageMenu

var hearts := Hearts.new()
var meal := Meal.new()
var game := HideAndSeek.new()
var space: StageSpace
var _layout_accum: float = 0.0
var _calm_time: float = 0.0
var _last_state: Dictionary = {}
var _state_accum: float = 0.0
## Developer options from user args (after `--`):
##   --model=res://avatars/x.vrm      override AvatarController.model_path
##   --capture-dir=C:/path            save viewport PNGs there
##   --capture-every=1.0              seconds between captures (default 1)
##   --blossom                        with the blossom in its hair
##   --dances=<folder>                more dances for captures (.vrma files)
##   --gesture=wave                   repeat a gesture (or "fall", "sit") for captures
##                                    or "pet" for the hearts, "explore_rope" (jump, climb)
##                                    or lift it: grab_hand, grab_foot, grab_head, grab_body
##   --ragdoll                        hangs and falls as a ragdoll
##   --mood=sleepy                    start in this mood
##   --screen=0                       stay on one monitor (default: all)
##   --real-pixels                    set by run.cmd, see _sees_real_pixels()
##   --bubble=Text                    show a speech bubble
##   --question=Text                  ask with a yes and a no button
##   --page=voice                     with --menu: this page (see `StageMenu`)
##   --avatars=<folder>               where the user's own models are
##   --figure=<file>                  start as this model of the menu
##   --hide                           play hide and seek
##   --menu                           open the menu
##   --port=47800                     port of the daemon
var _capture_dir: String = ""
var _capture_every: float = 1.0
var _capture_accum: float = 0.0
var _capture_index: int = 0
var _demo_gesture: StringName = &""
var _demo_bubble: String = ""
var _demo_question: String = ""
## The command line named the model; only a choice in the menu changes it.
var _model_is_fixed: bool = false
## Color of the blossom in its hair, empty without one.
var _blossom: String = ""
var _dance_files := PackedStringArray()
var _demo_menu: bool = false
var _demo_page: String = StageMenu.HOME
var _demo_blossom: bool = false
var _demo_dances: String = ""
var _demo_mood: String = ""
var _demo_grip := Vector2.INF


func _ready() -> void:
	_parse_user_args()
	space = StageSpace.new(camera, pixels_per_meter, camera_fov)
	var layout: DesktopLayout = _read_layout()
	space.set_layout(layout, _covered_area(layout))
	_setup_window()
	if screen_index < 0 and DisplayServer.get_screen_count() > 1 and not _sees_real_pixels():
		push_warning("staying on the primary monitor; start with stage/run.cmd to use all monitors")

	avatar.setup(space)
	avatar.model_changed.connect(_on_model_changed)
	avatar.thought.connect(func(text: String) -> void: bubble.show_text(text, THOUGHT_MS))
	if _can_move_window():
		_shrink_window()
	interaction.setup(avatar, ipc, space)
	var clickable_ui: Array[Control] = [menu, bubble]
	click_through.setup(avatar, space, clickable_ui)
	click_through.clicks_wanted.connect(func(on: bool) -> void: ipc.send("takes_clicks", {"on": on}))
	ipc.disconnected.connect(click_through.use_switch.bind(false))

	touch.setup(avatar, interaction, ipc, space)
	hearts.set_anchors_preset(Control.PRESET_FULL_RECT)
	$UI.add_child(hearts)
	touch.petted.connect(func(at: Vector2) -> void: hearts.burst(at))
	meal.setup(avatar, space)
	$UI.add_child(meal)
	click_through.held = [meal]
	meal.eaten.connect(func(food: String) -> void: ipc.send("avatar_fed", {"food": food}))
	menu.food_chosen.connect(meal.serve)
	game.setup(avatar, space)
	add_child(game)
	touch.game = game
	menu.game_wanted.connect(game.start)
	menu.board_played.connect(func(result: String) -> void: ipc.send("board_game", {"result": result}))
	game.announced.connect(func(state: String) -> void: ipc.send("hide_and_seek", {"state": state}))
	menu.figure_chosen.connect(_on_figure_chosen)
	menu.dance_wanted.connect(avatar.play_gesture.bind(&"dance"))
	menu.memories_wanted.connect(func() -> void: ipc.send("request_memories"))
	menu.memory_unwanted.connect(func(id: int) -> void: ipc.send("forget_memory", {"id": id}))
	menu.dances_wanted.connect(func() -> void: ipc.send("request_dances"))
	menu.quit_wanted.connect(_quit)
	bubble.setup(avatar, space)
	bubble.answered.connect(func(id: int, accepted: bool) -> void:
		ipc.send("confirmation_answered", {"id": id, "accepted": accepted}))
	ipc.disconnected.connect(bubble.close_any_question)
	menu.setup(avatar, space)
	menu.text_entered.connect(func(text: String) -> void: ipc.send("user_text", {"text": text}))
	menu.settings_changed.connect(func(changes: Dictionary) -> void: ipc.send("change_settings", changes))
	ipc.disconnected.connect(menu.set_online.bind(false))

	ipc.hello_provider = _hello
	ipc.message_received.connect(_on_message)
	ipc.connected.connect(func() -> void: print("[stage] connected to daemon"))
	ipc.disconnected.connect(func() -> void: print("[stage] daemon disconnected, retrying ..."))
	# Nobody would tell it when the window goes away.
	ipc.disconnected.connect(avatar.leave_seat)
	ipc.disconnected.connect(func() -> void: StageSpace.streamed_mouse = Vector2.INF)

	if "--hide" in OS.get_cmdline_user_args():
		get_tree().create_timer(3.0).timeout.connect(game.start)
	if _demo_blossom:
		avatar.rig.set_blossom("pink")
	if _demo_dances != "":
		var files := PackedStringArray()
		for file: String in DirAccess.get_files_at(_demo_dances):
			files.append(_demo_dances.path_join(file))
		avatar.rig.add_dances(files)
	if _demo_mood != "":
		avatar.apply_mood({"label": _demo_mood})
	if _demo_bubble != "":
		bubble.show_text(_demo_bubble, 60_000)
	if _demo_question != "":
		bubble.ask(1, _demo_question, 60_000)
	if _demo_menu:
		menu.show_settings({
			"microphone": true, "barge_in": true, "remembers_talks": true, "volume": 80, "figure_size": 100,
			"blossom": _demo_blossom, "quiet_hours": {"from": 1320, "to": 480},
		})
		menu.show_bond({"title": "gute Freunde", "days": 12, "progress": 0.6})
		menu.show_voice({"state": "ready", "can_listen": true})
		menu.show_mood("cheerful")
		menu.offer_dances(true)
		menu.toggle()
		menu._go(_demo_page)
		menu.show_memories([{"id": 1, "text": "Trinkt am liebsten Tee."}, {"id": 2, "text": "Hat eine Monstera, die viel Licht braucht, und einen Bruder namens Max."}])


func _parse_user_args() -> void:
	var figure: String = ""
	for arg: String in OS.get_cmdline_user_args():
		if arg.begins_with("--model="):
			avatar.model_path = arg.trim_prefix("--model=")
			_model_is_fixed = true
		elif arg.begins_with("--capture-dir="):
			_capture_dir = arg.trim_prefix("--capture-dir=")
			DirAccess.make_dir_recursive_absolute(_capture_dir)
		elif arg.begins_with("--capture-every="):
			_capture_every = maxf(arg.trim_prefix("--capture-every=").to_float(), 0.1)
		elif arg.begins_with("--gesture="):
			_demo_gesture = StringName(arg.trim_prefix("--gesture="))
		elif arg.begins_with("--port="):
			ipc.url = "ws://127.0.0.1:%d" % arg.trim_prefix("--port=").to_int()
		elif arg.begins_with("--dances="):
			_demo_dances = arg.trim_prefix("--dances=")
		elif arg.begins_with("--avatars="):
			Figures.own_dir_override = arg.trim_prefix("--avatars=")
		elif arg.begins_with("--figure="):
			figure = arg.trim_prefix("--figure=")
		elif arg == "--blossom":
			_demo_blossom = true
		elif arg == "--menu":
			_demo_menu = true
		elif arg.begins_with("--page="):
			_demo_page = arg.trim_prefix("--page=")
		elif arg == "--ragdoll":
			avatar.ragdoll_falls = true
		elif arg.begins_with("--mood="):
			_demo_mood = arg.trim_prefix("--mood=")
		elif arg.begins_with("--screen="):
			screen_index = arg.trim_prefix("--screen=").to_int()
		elif arg.begins_with("--question="):
			_demo_question = arg.trim_prefix("--question=")
		elif arg.begins_with("--bubble="):
			_demo_bubble = arg.trim_prefix("--bubble=")
	if figure == "" or Figures.find(figure) == "":
		figure = Figures.bundled()
	# After the loop: the folder may be named behind it.
	if figure != "" and not _model_is_fixed:
		avatar.model_path = Figures.find(figure)


func _play_demo_gesture() -> void:
	if _demo_gesture == &"fall":
		if not avatar.is_carried():
			avatar.teleport(avatar.anchor_px - Vector2(0.0, 500.0))
			avatar.fall_to_floor()
	elif _demo_gesture == &"pet":
		if hearts.count() == 0:
			hearts.burst(space.to_local_px(avatar.joint_px(DEMO_GRIPS[&"grab_head"])), 6)
	elif _demo_gesture == &"eat":
		if not avatar.is_eating():
			meal.serve("apple")
	elif DEMO_GRIPS.has(_demo_gesture):
		_play_demo_grip()
	elif _demo_gesture == &"sit":
		if avatar.seated_on() == 0:
			if not avatar.is_seat_bound():
				avatar.sit_on(1, avatar.anchor_px - Vector2(0.0, 500.0))
	elif String(_demo_gesture).begins_with("explore"):
		_play_demo_trip()
	elif not avatar.is_gesturing():
		avatar.play_gesture(_demo_gesture)


## Sits down on a window that is not there and gets up again: explore,
## explore_jump, explore_climb or explore_rope.
func _play_demo_trip() -> void:
	if not avatar.is_seat_bound():
		if avatar.is_free():
			avatar.sit_on(1, avatar.anchor_px - Vector2(0.0, 700.0))
	elif avatar._perch == AvatarController.Perch.SEATED:
		var seat: Vector2 = avatar.seat_px()
		avatar.explore(1, seat, seat + Vector2(160.0, 0.0), 450.0,
			StringName(String(_demo_gesture).trim_prefix("explore").trim_prefix("_")), "Hm …")


## Lifts it by a part of its body, swings it around and lets go.
func _play_demo_grip() -> void:
	var time: float = fmod(Time.get_ticks_msec() / 1000.0, 8.0)
	if time < 1.0 or time > 5.0:
		if _demo_grip != Vector2.INF:
			avatar.let_go()
			ipc.send("avatar_let_go", {"seat": StageSpace.point_to_dict(avatar.seat_px())})
			_demo_grip = Vector2.INF
		return
	if _demo_grip == Vector2.INF:
		if avatar.is_carried():
			return
		_demo_grip = avatar.joint_px(DEMO_GRIPS[_demo_gesture])
		avatar.pick_up(_demo_grip)
	var up: float = smoothstep(1.0, 2.0, time) * 450.0
	var at: Vector2 = _demo_grip + Vector2(sin((time - 1.0) * 2.5) * 160.0, -up)
	avatar.carry_to(at, at)


func _capture(delta: float) -> void:
	_capture_accum += delta
	if _capture_accum < _capture_every:
		return
	_capture_accum = 0.0
	var image: Image = get_viewport().get_texture().get_image()
	var path: String = _capture_dir.path_join("frame_%03d.png" % _capture_index)
	_capture_index += 1
	if image.save_png(path) != OK:
		push_warning("capture failed: %s" % path)


## Monitors the avatar may use, its home (primary) first.
func _read_layout() -> DesktopLayout:
	var home: int = DisplayServer.get_primary_screen()
	var count: int = DisplayServer.get_screen_count()
	if screen_index >= 0 and screen_index < count:
		home = screen_index
	var indices: Array[int] = [home]
	if screen_index < 0 and _can_move_window() and _sees_real_pixels():
		for i: int in count:
			if i != home:
				indices.append(i)
	var layout := DesktopLayout.new()
	var origin: Vector2i = StageSpace.desktop_origin()
	for i: int in indices:
		var rect := Rect2i(DisplayServer.screen_get_position(i) - origin, DisplayServer.screen_get_size(i))
		if rect.has_area():
			layout.add_screen(rect, float(DisplayServer.screen_get_usable_rect(i).end.y - origin.y))
	if layout.screens.is_empty():
		# While monitors are switched, or without any (`--headless`).
		if space.layout != null:
			return space.layout
		layout.add_screen(NO_SCREEN, NO_SCREEN.end.y)
	return layout


## Godot is only system-DPI aware: on a monitor with another scale than the
## primary one Windows gives it converted pixels, which do not match those of
## the daemon. `run.cmd` starts it with real pixels and says so.
func _sees_real_pixels() -> bool:
	return OS.get_name() != "Windows" or "--real-pixels" in OS.get_cmdline_user_args()


## Wayland does not let a window choose its place.
func _can_move_window() -> bool:
	return DisplayServer.get_name() in ["Windows", "X11"]


## Saves energy: the avatar mostly just stands there, all day long.
func _limit_frames(delta: float) -> void:
	_calm_time = 0.0 if avatar.is_lively() or menu.visible else _calm_time + delta
	Engine.max_fps = CALM_FPS if _calm_time > CALM_AFTER else LIVELY_FPS


func _watch_layout(delta: float) -> void:
	_layout_accum += delta
	if _layout_accum < LAYOUT_CHECK_S:
		return
	_layout_accum = 0.0
	var layout: DesktopLayout = _read_layout()
	if layout.equals(space.layout):
		return
	print("[stage] monitors changed: ", layout.screens)
	interaction.on_avatar_clicked()
	space.set_layout(layout, _covered_area(layout))
	if not _can_move_window():
		_setup_window()
	game.cancel()
	avatar.on_layout_changed()
	_last_state = {}
	if ipc.is_ready():
		ipc.send_hello()


## Desktop area of the monitors of `layout`.
func _covered_area(layout: DesktopLayout) -> Rect2i:
	var rect: Rect2i = layout.bounds()
	# One pixel smaller than the monitor: prevents Windows from treating the
	# overlay as exclusive fullscreen (which breaks transparency and makes
	# the daemon's fullscreen protection fire).
	rect.size.y -= 1
	return rect


func _setup_window() -> void:
	var win: Window = get_window()
	win.borderless = true
	win.transparent = true
	win.always_on_top = true
	win.unresizable = true
	get_viewport().transparent_bg = true
	if not _can_move_window():
		win.position = space.overlay_rect.position + StageSpace.desktop_origin()
		win.size = space.overlay_rect.size


## Makes the window just large enough for every pose, bubble and chat input.
## It then moves with the avatar: a window over all monitors would need a new
## input region with every step, and each one makes the avatar flicker.
func _shrink_window() -> void:
	var body: float = avatar.rig.get_height() * space.pixels_per_meter()
	var room: Vector2 = UI_ROOM * UiStyle.largest_scale()
	var side: float = body * 0.35 + room.x
	var above: float = body * 1.15 + room.y
	var win: Window = get_window()
	win.size = Vector2i(ceili(side * 2.0), ceili(above + body * 0.5))
	space.follow_with(win, Vector2(side, above))
	space.aim_camera(avatar.anchor_px)


## Another size for the figure, 1.0 = as usual.
func _resize_figure(share: float) -> void:
	var wanted: float = pixels_per_meter * share
	if is_equal_approx(wanted, space.pixels_per_meter()):
		return
	interaction.on_avatar_clicked()
	game.cancel()
	space.set_pixels_per_meter(wanted)
	if _can_move_window():
		_shrink_window()
	avatar.on_layout_changed()
	_last_state = {}


func _on_figure_chosen(file: String) -> void:
	_model_is_fixed = false
	ipc.send("avatar_chosen", {"file": file})


## Ends the daemon and with it the model servers, then the stage.
func _quit() -> void:
	if not ipc.is_ready():
		get_tree().quit()
		return
	ipc.disconnected.connect(func() -> void: get_tree().quit())
	get_tree().create_timer(QUIT_PATIENCE).timeout.connect(func() -> void: get_tree().quit())
	ipc.send("quit_requested")


func _on_model_changed() -> void:
	if _can_move_window():
		_shrink_window()
	avatar.rig.set_blossom(_blossom)
	avatar.rig.add_dances(_dance_files)


func _hello() -> Dictionary:
	var screens: Array[Dictionary] = []
	for screen: Rect2i in space.layout.screens:
		screens.append(StageSpace.rect_to_dict(screen))
	return {
		"stage_version": STAGE_VERSION,
		"process_id": OS.get_process_id(),
		"overlay_rect": StageSpace.rect_to_dict(space.overlay_rect),
		"screens": screens,
	}


func _on_message(type: String, msg: Dictionary) -> void:
	if type in ["move_avatar", "push_window", "pull_window", "sit_on_window", "avatar"]:
		game.cancel()
	match type:
		"move_avatar":
			avatar.move_to(
				StageSpace.point_from_dict(msg.get("target", {})),
				str(msg.get("locomotion", "walk")),
				float(msg.get("speed_px_per_s", 0.0)))
		"push_window":
			interaction.begin("push", msg)
		"pull_window":
			interaction.begin("pull", msg)
		"window_moved":
			interaction.on_window_moved(msg)
		"release_window":
			interaction.on_release(msg)
		"sit_on_window":
			avatar.sit_on(int(msg.get("window", 0)), StageSpace.point_from_dict(msg.get("seat", {})))
		"seat_moved":
			avatar.move_seat(int(msg.get("window", 0)), StageSpace.point_from_dict(msg.get("seat", {})))
		"explore_window":
			var seat: Vector2 = StageSpace.point_from_dict(msg.get("seat", {}))
			var edge: Vector2 = StageSpace.point_from_dict(msg.get("edge", msg.get("seat", {})))
			avatar.explore(int(msg.get("window", 0)), seat, edge, float(msg.get("height", 0)),
				StringName(str(msg.get("descent", ""))), str(msg.get("thought", "")))
		"leave_seat":
			avatar.leave_seat()
		"click_switch_ready":
			click_through.use_switch(true)
		"cursor":
			var at: Dictionary = msg.get("position", {})
			StageSpace.streamed_mouse = Vector2(float(at.get("x", 0)), float(at.get("y", 0)))
		"stage_settings":
			avatar.ragdoll_falls = bool(msg.get("ragdoll_falls", false))
			_blossom = str(msg.get("blossom_color", "pink")) if bool(msg.get("blossom", false)) else ""
			avatar.rig.set_blossom(_blossom)
			_resize_figure(clampf(float(msg.get("figure_size", 100)), 30.0, 300.0) / 100.0)
			menu.show_settings(msg)
		"voice_status":
			menu.show_voice(msg)
		"memories":
			menu.show_memories(msg.get("items", []))
		"set_mood":
			avatar.apply_mood(msg)
			menu.show_mood(str(msg.get("label", "")))
		"set_expression":
			avatar.set_expression(
				StringName(str(msg.get("expression", "neutral"))),
				float(msg.get("weight", 1.0)),
				int(msg.get("fade_ms", 200)))
		"look_at":
			avatar.set_look_target(msg.get("target", {}))
		"dances":
			_dance_files = PackedStringArray(msg.get("files", []))
			menu.offer_dances(_dance_files.is_empty())
			avatar.rig.add_dances(_dance_files)
		"bond":
			menu.show_bond(msg)
		"avatar":
			var path: String = Figures.find(str(msg.get("file", "")))
			if path != "" and not _model_is_fixed:
				avatar.change_model(path)
		"play_gesture":
			avatar.play_gesture(StringName(str(msg.get("gesture", ""))))
		"ask_confirmation":
			bubble.ask(int(msg.get("id", 0)), str(msg.get("text", "")), int(msg.get("timeout_ms", 0)))
		"close_confirmation":
			bubble.close_question(int(msg.get("id", 0)))
		"show_bubble":
			bubble.show_text(str(msg.get("text", "")), int(msg.get("duration_ms", 4000)))
		"speak_viseme":
			avatar.queue_visemes(int(msg.get("utterance_id", 0)), msg.get("frames", []))
		"stop_speaking":
			avatar.stop_visemes(int(msg.get("utterance_id", 0)))
		_:
			push_warning("IPC: unknown message type '%s'" % type)


func _unhandled_input(event: InputEvent) -> void:
	# Mouse events only arrive inside the passthrough region = the avatar.
	touch.handle(event)
	var mb := event as InputEventMouseButton
	if mb == null or not mb.pressed or not touch.is_on_avatar():
		return
	var button: String = "left"
	match mb.button_index:
		MOUSE_BUTTON_RIGHT:
			button = "right"
			menu.toggle()
		MOUSE_BUTTON_MIDDLE:
			button = "middle"
		MOUSE_BUTTON_LEFT:
			button = "left"
		_:
			return
	interaction.on_avatar_clicked()
	ipc.send("avatar_clicked", {
		"button": button,
		"position": StageSpace.point_to_dict(space.to_screen_px(mb.position)),
	})


func _process(delta: float) -> void:
	_watch_layout(delta)
	_limit_frames(delta)
	if _demo_gesture != &"":
		_play_demo_gesture()
	if _capture_dir != "":
		_capture(delta)
	# avatar_state at max 10 Hz, only on change.
	_state_accum += delta
	if _state_accum < 0.1 or not ipc.is_ready():
		return
	_state_accum = 0.0
	var state: Dictionary = {
		"anchor": StageSpace.point_to_dict(avatar.anchor_px),
		"bounds": StageSpace.rect_to_dict(avatar.screen_bounds()),
		"busy": avatar.busy or avatar.is_carried() or avatar.is_eating() or menu.visible or game.is_playing(),
	}
	if avatar.seated_on() != 0:
		state["seated_on"] = avatar.seated_on()
	if state != _last_state:
		_last_state = state
		ipc.send("avatar_state", state)
