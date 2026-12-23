class_name StageMenu
extends PanelContainer
## Menu beside the avatar: talk to it by typing and change the user's
## switches. The daemon keeps the switches; the menu shows what it reports and
## sends what the user changed.

## The user typed something.
signal text_entered(text: String)
## The user changed switches: the fields of `change_settings`.
signal settings_changed(changes: Dictionary)
## The user offers a snack (key of `Meal.FOODS`).
signal food_chosen(food: String)
## The user chose a model (file name, see `Figures`).
signal figure_chosen(file: String)
## The user wants to play hide and seek.
signal game_wanted
## The user wants the optional dances.
signal dances_wanted
## The user wants to end the program, not only to close the menu.
signal quit_wanted

const GAP_PX := 14.0
const WIDTH_PX := 270.0
const LIST_PX := Vector2i(400, 330)
## Closes by itself this long after the pointer left it.
const FORGOTTEN_S := 45.0
const SWITCHES := {
	"ragdoll_falls": "Hängt und fällt wie eine Stoffpuppe",
	"nudges_windows": "Darf aus Langeweile Fenster anstupsen",
	"microphone": "Mikrofon an",
	"remembers_talks": "Merkt sich, worüber ihr redet",
	"lean_graphics": "Sparsame Grafik (startet die Figur neu)",
	"blossom": "Blüte im Haar",
}

var _avatar: AvatarController
var _space: StageSpace
var _input := LineEdit.new()
var _switches: Dictionary[String, CheckButton] = {}
var _quiet_from := SpinBox.new()
var _quiet_to := SpinBox.new()
var _settings := VBoxContainer.new()
var _dances := Button.new()
var _figures := OptionButton.new()
var _bond := Label.new()
var _bond_bar := ProgressBar.new()
var _left: float = 0.0


func _ready() -> void:
	visible = false
	mouse_filter = Control.MOUSE_FILTER_STOP
	var style := StyleBoxFlat.new()
	style.bg_color = Color(0.16, 0.15, 0.21, 0.96)
	style.set_corner_radius_all(14)
	style.set_content_margin_all(12.0)
	style.set_border_width_all(2)
	style.border_color = Color(0.55, 0.52, 0.7, 0.9)
	add_theme_stylebox_override("panel", style)
	var rows := VBoxContainer.new()
	rows.add_theme_constant_override("separation", 8)
	add_child(rows)

	var top := HBoxContainer.new()
	rows.add_child(top)
	_input.placeholder_text = "Sag etwas …"
	_input.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	_input.text_submitted.connect(_submit)
	top.add_child(_input)
	var close_button := Button.new()
	close_button.text = "×"
	close_button.focus_mode = Control.FOCUS_NONE
	close_button.custom_minimum_size = Vector2(32.0, 0.0)
	close_button.pressed.connect(close)
	top.add_child(close_button)

	rows.add_child(_settings)
	_bond.add_theme_font_size_override("font_size", 14)
	_bond.add_theme_color_override("font_color", Color(1.0, 0.75, 0.85))
	_settings.add_child(_bond)
	_bond_bar.max_value = 1.0
	_bond_bar.show_percentage = false
	_bond_bar.custom_minimum_size = Vector2(0.0, 6.0)
	_bond_bar.mouse_filter = Control.MOUSE_FILTER_IGNORE
	_bond_bar.add_theme_stylebox_override("background", _bar_style(Color(1.0, 1.0, 1.0, 0.12)))
	_bond_bar.add_theme_stylebox_override("fill", _bar_style(Color(1.0, 0.55, 0.72)))
	_settings.add_child(_bond_bar)
	show_bond({})
	var snacks := HBoxContainer.new()
	_settings.add_child(snacks)
	snacks.add_child(_caption("Snack:"))
	for food: String in Meal.FOODS:
		var snack := Button.new()
		snack.text = Meal.FOODS[food][0]
		snack.tooltip_text = Meal.FOODS[food][1]
		snack.focus_mode = Control.FOCUS_NONE
		snack.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		snack.pressed.connect(_on_snack.bind(food))
		snacks.add_child(snack)
	var figure := HBoxContainer.new()
	_settings.add_child(figure)
	figure.add_child(_caption("Figur:"))
	_figures.focus_mode = Control.FOCUS_NONE
	_figures.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	# The list may cover the button: letting go of it must not choose anything.
	_figures.action_mode = BaseButton.ACTION_MODE_BUTTON_RELEASE
	_figures.fit_to_longest_item = false
	_figures.get_popup().max_size = LIST_PX
	_figures.clip_text = true
	_figures.item_selected.connect(_on_figure_selected)
	figure.add_child(_figures)
	var game := Button.new()
	game.text = "Verstecken spielen"
	game.focus_mode = Control.FOCUS_NONE
	game.pressed.connect(_on_game)
	_settings.add_child(game)
	for key: String in SWITCHES:
		var button := CheckButton.new()
		button.text = SWITCHES[key]
		button.focus_mode = Control.FOCUS_NONE
		button.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
		button.custom_minimum_size = Vector2(WIDTH_PX, 0.0)
		button.add_theme_font_size_override("font_size", 14)
		button.toggled.connect(_on_toggled.bind(key))
		_settings.add_child(button)
		_switches[key] = button
	var quiet := HBoxContainer.new()
	_settings.add_child(quiet)
	quiet.add_child(_caption("Ruhe von"))
	quiet.add_child(_quiet_from)
	quiet.add_child(_caption("bis"))
	quiet.add_child(_quiet_to)
	quiet.add_child(_caption("Uhr"))
	for box: SpinBox in [_quiet_from, _quiet_to]:
		box.max_value = 23.0
		box.value_changed.connect(_on_quiet_changed)
	_dances.text = "Mehr Tänze laden …"
	_dances.focus_mode = Control.FOCUS_NONE
	_dances.visible = false
	_dances.pressed.connect(_on_dances)
	_settings.add_child(_dances)
	var quit := Button.new()
	quit.text = "Nudgeling beenden"
	quit.focus_mode = Control.FOCUS_NONE
	quit.pressed.connect(_on_quit)
	rows.add_child(quit)
	set_online(false)


func _caption(text: String) -> Label:
	var label := Label.new()
	label.text = text
	label.add_theme_font_size_override("font_size", 14)
	return label


func _bar_style(color: Color) -> StyleBoxFlat:
	var style := StyleBoxFlat.new()
	style.bg_color = color
	style.set_corner_radius_all(3)
	return style


## Shows how close the two are (`bond`); hidden until the daemon says so.
func show_bond(msg: Dictionary) -> void:
	_bond.visible = msg.has("title")
	_bond_bar.visible = _bond.visible
	var days: int = int(msg.get("days", 1))
	_bond.text = "♥ %s · %d %s zusammen" % [_first_upper(str(msg.get("title", ""))), days, "Tag" if days == 1 else "Tage"]
	_bond_bar.value = float(msg.get("progress", 0.0))


static func _first_upper(text: String) -> String:
	return text.left(1).to_upper() + text.substr(1)


func setup(avatar: AvatarController, space: StageSpace) -> void:
	_avatar = avatar
	_space = space
	avatar.model_changed.connect(_show_figures)


## Without a daemon there is nothing to change.
func set_online(online: bool) -> void:
	_settings.visible = online


## Shows what the daemon reports in `stage_settings`.
func show_settings(msg: Dictionary) -> void:
	for key: String in _switches:
		_switches[key].set_pressed_no_signal(bool(msg.get(key, false)))
	# Comes with the friendship.
	_switches["blossom"].visible = msg.has("blossom")
	var hours: Dictionary = msg.get("quiet_hours", {})
	_quiet_from.set_value_no_signal(floorf(float(hours.get("from", 0)) / 60.0))
	_quiet_to.set_value_no_signal(floorf(float(hours.get("to", 0)) / 60.0))
	set_online(true)


func toggle() -> void:
	if visible:
		close()
		return
	visible = true
	_show_figures()
	_left = FORGOTTEN_S
	_follow()
	_input.grab_focus()


func close() -> void:
	visible = false
	_input.clear()


## Top-left corner beside `avatar`, on the side with more room, inside `area`.
static func place(menu: Vector2, avatar: Rect2, area: Rect2) -> Vector2:
	var at := Vector2(avatar.end.x + GAP_PX, avatar.position.y)
	if area.end.x - avatar.end.x < avatar.position.x - area.position.x:
		at.x = avatar.position.x - GAP_PX - menu.x
	return at.clamp(area.position, (area.end - menu).max(area.position))


func _submit(text: String) -> void:
	close()
	if text.strip_edges() != "":
		text_entered.emit(text)


## The opened list of figures.
func figure_list() -> PopupMenu:
	return _figures.get_popup()


func _show_figures() -> void:
	if visible:
		_list_figures(Figures.available(), _avatar.model_path.get_file())


func _list_figures(files: PackedStringArray, current: String) -> void:
	_figures.clear()
	for file: String in files:
		_figures.add_item(Figures.title(file))
		_figures.set_item_metadata(_figures.item_count - 1, file)
	_figures.add_separator()
	_figures.add_item("Eigene Figuren …")
	_figures.select(files.find(current))
	if _figures.selected < 0:
		_figures.text = "wählen …"


func _on_figure_selected(index: int) -> void:
	var file: Variant = _figures.get_item_metadata(index)
	close()
	if file != null:
		figure_chosen.emit(str(file))
		return
	# Shows the folder for them.
	DirAccess.make_dir_recursive_absolute(Figures.own_dir())
	OS.shell_open(Figures.own_dir())


## Offers to load the optional dances.
func offer_dances(offer: bool) -> void:
	_dances.visible = offer


func _on_game() -> void:
	close()
	game_wanted.emit()


func _on_quit() -> void:
	close()
	quit_wanted.emit()


func _on_dances() -> void:
	close()
	dances_wanted.emit()


func _on_snack(food: String) -> void:
	close()
	food_chosen.emit(food)


func _on_toggled(on: bool, key: String) -> void:
	settings_changed.emit({key: on})


func _on_quiet_changed(_value: float) -> void:
	settings_changed.emit({
		"quiet_hours": {"from": int(_quiet_from.value) * 60, "to": int(_quiet_to.value) * 60},
	})


func _process(delta: float) -> void:
	if not visible:
		return
	var in_use: bool = _figures.get_popup().visible or get_global_rect().has_point(get_global_mouse_position())
	_left = FORGOTTEN_S if in_use else _left - delta
	if _left <= 0.0:
		close()
		return
	_follow()


func _follow() -> void:
	if _avatar == null or _space == null:
		return
	reset_size()
	var bounds: Rect2i = _avatar.screen_bounds()
	var local := Rect2(_space.to_local_px(Vector2(bounds.position)), Vector2(bounds.size))
	var area: Rect2 = _space.visible_area(_avatar.anchor_px)
	position = place(size, local, area)
	# Godot only keeps the list inside the window, which goes on below the monitor.
	var list: PopupMenu = figure_list()
	if list.visible:
		list.position.y = mini(list.position.y, floori(area.end.y) - list.size.y)
