extends SceneTree
## Pictures of gestures at chosen moments with a real model, side by side in
## one file per model. Draws into a texture; its own window stays outside the
## screen, and `--fixed-fps` makes every run the same:
##   godot --path stage --position -9000,-9000 --resolution 64x64 --fixed-fps 60 --script res://tools/gesture_shots.gd -- --out=C:/path
##     [--model=res://avatars/x.vrm] [--shots=wave@1.0,jump@0.5] [--name=file] [--zoom=2] [--sit]
## "placeholder" as the model takes the figure without a file. Also tells how much of the drawn
## figure lies outside of the clickable region (should be 0).

## At `--zoom=1`, as large as on the desktop.
const FULL_SIZE := Vector2i(440, 520)
const PIXELS_PER_METER := 190.0
const COLUMNS := 5
const FLOOR_SHARE := 0.94
const BACKGROUND := Color("5b7a94")
const SHOTS := "raise_right_arm@2.5,raise_left_arm@2.5,raise_arms@2.5,point_left@1.6,point_right@1.6," \
	+ "nod@0.8,shake_head@0.8,shake_head@1.1,clap@0.5,clap@1.1,shrug@1.1,crouch@1.5,jump@0.2,jump@0.53,turn_around@0.7," \
	+ "raise_arms@0.3,raise_arms@0.5,point_left@0.4,turn_around@1.1,turn_around@1.79"

var _zoom: float = 1.0
var _size: Vector2i
var _floor_y: float
var _view: SubViewport
var _avatar: AvatarController
var _space: StageSpace


func _initialize() -> void:
	var out: String = ""
	var model: String = "res://avatars/seed_san.vrm"
	var shots: String = SHOTS
	var file: String = ""
	for arg: String in OS.get_cmdline_user_args():
		if arg.begins_with("--out="):
			out = arg.trim_prefix("--out=")
		elif arg.begins_with("--model="):
			model = arg.trim_prefix("--model=")
		elif arg.begins_with("--shots="):
			shots = arg.trim_prefix("--shots=")
		elif arg.begins_with("--zoom="):
			_zoom = arg.trim_prefix("--zoom=").to_float()
		elif arg.begins_with("--name="):
			file = arg.trim_prefix("--name=")
	if out == "":
		printerr("missing --out=<folder>")
		quit(1)
		return
	DirAccess.make_dir_recursive_absolute(out)
	_size = Vector2i(Vector2(FULL_SIZE) * _zoom)
	_floor_y = _size.y * FLOOR_SHARE
	await process_frame
	_set_stage(model)
	if "--sit" in OS.get_cmdline_user_args():
		_avatar.sit_on(1, Vector2(_size.x * 0.5, _floor_y - 120.0 * _zoom))
	await _wait(3.0)
	var list: PackedStringArray = shots.split(",")
	var sheet: Image = Image.create_empty(_size.x * mini(COLUMNS, list.size()), _size.y * ceili(list.size() / float(COLUMNS)), false, Image.FORMAT_RGBA8)
	sheet.fill(BACKGROUND)
	for i: int in list.size():
		var parts: PackedStringArray = list[i].split("@")
		var image: Image = await _shoot(StringName(parts[0]), parts[1].to_float())
		sheet.blend_rect(image, Rect2i(Vector2i.ZERO, _size), Vector2i(i % COLUMNS, i / COLUMNS) * _size)
	if file == "":
		file = "gestures_" + model.get_file().get_basename()
	if sheet.save_png(out.path_join(file + ".png")) != OK:
		printerr("cannot write to ", out)
	quit()


## The light is the one of `MainStage.tscn`.
func _set_stage(model: String) -> void:
	_view = SubViewport.new()
	_view.size = _size
	_view.transparent_bg = true
	_view.own_world_3d = true
	_view.render_target_update_mode = SubViewport.UPDATE_ALWAYS
	root.add_child(_view)
	var stage: Node = (load("res://scenes/MainStage.tscn") as PackedScene).instantiate()
	for child: Node in stage.get_children():
		if child is Light3D or child is WorldEnvironment:
			stage.remove_child(child)
			child.owner = null
			_view.add_child(child)
	stage.free()
	var camera := Camera3D.new()
	_view.add_child(camera)
	camera.make_current()
	var layout := DesktopLayout.new()
	layout.add_screen(Rect2i(Vector2i.ZERO, _size), _floor_y)
	_space = StageSpace.new(camera, PIXELS_PER_METER * _zoom, 30.0)
	_space.set_layout(layout, Rect2i(Vector2i.ZERO, _size))
	StageSpace.streamed_mouse = Vector2(_size) * 0.5
	_avatar = AvatarController.new()
	_avatar.model_path = "" if model == "placeholder" else model
	_view.add_child(_avatar)
	_avatar.setup(_space)
	_avatar.teleport(Vector2(_size.x * 0.5, _floor_y))


func _wait(seconds: float) -> void:
	var left: float = seconds
	while left > 0.0:
		await process_frame
		left -= 1.0 / 60.0


func _shoot(gesture: StringName, at: float) -> Image:
	_avatar.play_gesture(gesture)
	while _avatar.is_gesturing() and _avatar.gesture_time() < at:
		await process_frame
	await RenderingServer.frame_post_draw
	var image: Image = _view.get_texture().get_image()
	image.convert(Image.FORMAT_RGBA8)
	var clicks := ClickThrough.new()
	clicks.setup(_avatar, _space, [] as Array[Control])
	var region: ClickMask = clicks._silhouette().grown(ClickThrough.SLACK_CELLS)
	clicks.free()
	var drawn: int = 0
	var outside: int = 0
	var top: int = _size.y
	for y: int in _size.y:
		for x: int in _size.x:
			if image.get_pixel(x, y).a > 0.1:
				drawn += 1
				top = mini(top, y)
				if not region.has_point(Vector2(x, y)):
					outside += 1
	print("%s @ %.2f: %.2f %% outside of the region, top %.2f body heights above the floor" % [
		gesture, at, 100.0 * outside / maxi(drawn, 1), (_floor_y - top) / _space.pixels_per_meter() / _avatar.rig.get_height()])
	_avatar.stop_gesture()
	await _wait(1.0)
	return image
