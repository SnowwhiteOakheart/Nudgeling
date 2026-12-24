class_name StageMenu
extends PanelContainer
## Menu beside the avatar. Its first page is for being together: talk, feed,
## play. The settings are one click further, on four short pages. The daemon
## keeps them; the menu shows what it reports and sends what the user changed.

## The user typed something.
signal text_entered(text: String)
## The user changed settings: the fields of `change_settings`.
signal settings_changed(changes: Dictionary)
## The user offers a snack (key of `Meal.FOODS`).
signal food_chosen(food: String)
## The user chose a model (file name, see `Figures`).
signal figure_chosen(file: String)
## The user wants to play hide and seek.
signal game_wanted
## A game of tic-tac-toe is over: `user_won`, `avatar_won` or `draw`.
signal board_played(result: String)
## The user wants to see it dance.
signal dance_wanted
## The user wants the optional dances.
signal dances_wanted
## The user looks at what it remembers.
signal memories_wanted
## The user deletes a memory.
signal memory_unwanted(id: int)
## The user wants to end the program, not only to close the menu.
signal quit_wanted

const GAP_PX := 14.0
const WIDTH := 330.0
## Most a page takes before it scrolls.
const PAGE_HEIGHT := 400.0
## Closes by itself this long after the pointer left it.
const FORGOTTEN_S := 45.0
## Sliders and hours are sent once the user pauses this long.
const PAUSE_S := 0.35
## A button that asks back waits this long for the second click.
const SURE_S := 3.0
const HOME := "home"
const FIGURES := "figures"
const LANGUAGES := "languages"
const MEMORIES := "memories"
const BOARD := "board"
## Pages of the settings with their names.
const TABS := {"figure": "Figur", "behaviour": "Verhalten", "voice": "Stimme", "system": "System"}
## Pages below another one: that page and their names.
const LISTS := {
	FIGURES: ["figure", "Figur wählen"], LANGUAGES: ["figure", "Sprache der Figur"], MEMORIES: ["behaviour", "Erinnerungen"], BOARD: [HOME, "Tic-Tac-Toe"],
}
const RESULTS := {
	TicTacToe.Result.USER_WON: ["user_won", "Du hast gewonnen!"],
	TicTacToe.Result.AVATAR_WON: ["avatar_won", "Ich hab gewonnen!"],
	TicTacToe.Result.DRAW: ["draw", "Unentschieden."],
}
## The avatar thinks this long about its move.
const THINK_S := 0.7
const MOODS := {
	"cheerful": "gut gelaunt", "playful": "verspielt", "excited": "aufgeregt", "calm": "entspannt",
	"sleepy": "müde", "bored": "gelangweilt", "grumpy": "mürrisch",
}

var _avatar: AvatarController
var _space: StageSpace
var _scale: float = 1.0
var _page: String = HOME
var _left: float = 0.0

# Tic-tac-toe.
var _game := TicTacToe.new()
var _user_starts: bool = true
## Until the avatar's move; 0 = it is not its turn.
var _thinking: float = 0.0
var _fields: Array[Button] = []
var _board_text: Label

# What the daemon reported last.
var _online: bool = false
var _settings: Dictionary = {}
var _bond: Dictionary = {}
var _voice: Dictionary = {}
var _mood: String = ""
var _offers_dances: bool = false

## Changed by the user but not sent yet.
var _pending: Dictionary = {}
var _pause: float = 0.0
## The button that asks back, its usual text and how long it still waits.
var _asking: Button
var _asking_text: String = ""
var _asking_left: float = 0.0

var _pages: Dictionary[String, Control] = {}
var _tabs: Dictionary[String, Button] = {}
var _switches: Dictionary[String, UiSwitch] = {}
var _sliders: Dictionary[String, HSlider] = {}
var _rows: Dictionary[String, Control] = {}
var _title: Label
var _status: Label
var _dot: Label
var _back: Button
var _tab_bar: Control
var _scroll: ScrollContainer
var _input: LineEdit
var _bond_row: Control
var _bond_text: Label
var _bond_bar: ProgressBar
var _hours: Dictionary[String, Label] = {}
var _colors: Dictionary[String, Button] = {}
var _figure_name: Label
var _figure_language: Label
## Buttons of the figure's languages.
var _languages: Dictionary[String, Button] = {}
var _voice_hint: Label
var _online_parts: Array[Control] = []


func _ready() -> void:
	visible = false
	mouse_filter = Control.MOUSE_FILTER_STOP
	_build()


func setup(avatar: AvatarController, space: StageSpace) -> void:
	_avatar = avatar
	_space = space
	avatar.model_changed.connect(_show_figures)


# --- What the daemon reports ------------------------------------------------


## Without a daemon there is nothing to change.
func set_online(online: bool) -> void:
	_online = online
	if not online:
		_pending.clear()
		_voice = {}
		_go(HOME)
	_show_state()


## Shows what the daemon reports in `stage_settings`.
func show_settings(msg: Dictionary) -> void:
	_settings = msg
	_online = true
	_speak(str(msg.get("ui_language", UiText.language)))
	_show_state()


## Shows everything in `language`.
func _speak(language: String) -> void:
	if language != UiText.language and UiText.LANGUAGES.has(language):
		UiText.language = language
		_build()


## Shows how close the two are (`bond`); hidden until the daemon says so.
func show_bond(msg: Dictionary) -> void:
	_bond = msg
	_show_state()


## Shows how the voice is doing (`voice_status`).
func show_voice(msg: Dictionary) -> void:
	_voice = msg
	_show_state()


func show_mood(label: String) -> void:
	_mood = label
	_show_state()


## Offers to load the optional dances.
func offer_dances(offer: bool) -> void:
	_offers_dances = offer
	_show_state()


## Lists what it remembers (`memories`).
func show_memories(items: Array) -> void:
	var list: Control = _pages[MEMORIES]
	_empty(list)
	if items.is_empty():
		list.add_child(_text(UiText.of("Noch nichts. Erzähl mir etwas!"), UiStyle.DIM))
	for item: Dictionary in items:
		var row: HBoxContainer = _line(8.0)
		var text: Label = _text(str(item.get("text", "")))
		text.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
		text.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		row.add_child(text)
		var forget: Button = _button("×", &"Flat")
		forget.size_flags_vertical = Control.SIZE_SHRINK_CENTER
		var id: int = int(item.get("id", 0))
		forget.pressed.connect(_sure.bind(forget, UiText.of("Vergessen?"), func() -> void: memory_unwanted.emit(id)))
		row.add_child(forget)
		list.add_child(_card(row))


# --- Opening, closing, finding its place ------------------------------------


func toggle() -> void:
	if visible:
		close()
		return
	var scale_now: float = UiStyle.scale_at(_avatar.anchor_px) if _avatar != null else _scale
	if not is_equal_approx(scale_now, _scale):
		_scale = scale_now
		_build()
	_go(HOME)
	visible = true
	_left = FORGOTTEN_S
	_follow()
	_input.grab_focus()


func close() -> void:
	_send_pending()
	_stop_asking()
	visible = false
	_input.clear()



## Top-left corner beside `avatar`, on the side with more room, inside `area`.
static func place(menu: Vector2, avatar: Rect2, area: Rect2) -> Vector2:
	var at := Vector2(avatar.end.x + GAP_PX, avatar.position.y)
	if area.end.x - avatar.end.x < avatar.position.x - area.position.x:
		at.x = avatar.position.x - GAP_PX - menu.x
	return at.clamp(area.position, (area.end - menu).max(area.position))


func _process(delta: float) -> void:
	if not _pending.is_empty():
		_pause -= delta
		if _pause <= 0.0:
			_send_pending()
	if _asking != null:
		_asking_left -= delta
		if _asking_left <= 0.0:
			_stop_asking()
	if not visible:
		return
	if _thinking > 0.0:
		_thinking -= delta
		if _thinking <= 0.0:
			_game.put(_game.choose(randf()), TicTacToe.AVATAR)
			_after_move()
	_left = FORGOTTEN_S if get_global_rect().has_point(get_global_mouse_position()) else _left - delta
	if _left <= 0.0:
		close()
		return
	_follow()


func _follow() -> void:
	if _avatar == null or _space == null:
		return
	var bounds: Rect2i = _avatar.screen_bounds()
	var local := Rect2(_space.to_local_px(Vector2(bounds.position)), Vector2(bounds.size))
	var area: Rect2 = _space.visible_area(_avatar.anchor_px)
	var around: float = get_combined_minimum_size().y - _scroll.custom_minimum_size.y
	_scroll.custom_minimum_size.y = page_height(_pages[_page].get_combined_minimum_size().y, area.size.y - around, _scale)
	reset_size()
	position = place(size, local, area)


## Height for a page that needs `wanted` with `room` left on the screen.
static func page_height(wanted: float, room: float, scale: float) -> float:
	return minf(minf(wanted, PAGE_HEIGHT * scale), maxf(room, 80.0 * scale))


func _unhandled_key_input(event: InputEvent) -> void:
	if visible and event.is_action_pressed("ui_cancel"):
		if _page == HOME:
			close()
		else:
			_go_back()
		get_viewport().set_input_as_handled()


# --- Pages ------------------------------------------------------------------


func _go(page: String) -> void:
	_stop_asking()
	_page = page
	for key: String in _pages:
		_pages[key].visible = key == page
	for key: String in _tabs:
		_tabs[key].set_pressed_no_signal(key == page)
	_tab_bar.visible = TABS.has(page)
	_back.visible = page != HOME
	_scroll.scroll_vertical = 0
	if page == FIGURES:
		_show_figures()
	elif page == MEMORIES:
		memories_wanted.emit()
	elif page == BOARD:
		_show_board()
	_show_state()


func _go_back() -> void:
	_go(str(LISTS[_page][0]) if LISTS.has(_page) else HOME)


## Puts everything that is known into the controls.
func _show_state() -> void:
	for part: Control in _online_parts:
		part.visible = _online
	if LISTS.has(_page):
		_title.text = UiText.of(LISTS[_page][1])
	else:
		_title.text = UiText.of("Einstellungen") if _page != HOME else "Nudgeling"
	var voice: Array = _describe_voice()
	_dot.add_theme_color_override("font_color", voice[1])
	_status.text = voice[0] if not MOODS.has(_mood) or not _online else "%s · %s" % [voice[0], UiText.of(MOODS[_mood])]
	_status.get_parent().visible = _page == HOME
	_bond_row.visible = _online and _bond.has("title")
	var days: int = int(_bond.get("days", 1))
	var together: String = UiText.of("♥  %s · %d Tag zusammen") if days == 1 else UiText.of("♥  %s · %d Tage zusammen")
	_bond_text.text = together % [_first_upper(str(_bond.get("title", ""))), days]
	_bond_bar.value = float(_bond.get("progress", 0.0))
	for key: String in _switches:
		if not _pending.has(key):
			_switches[key].set_pressed_no_signal(bool(_settings.get(key, false)))
	for key: String in _sliders:
		if not _pending.has(key):
			_sliders[key].set_value_no_signal(float(_settings.get(key, 100)))
			_show_percent(key)
	if not _pending.has("quiet_hours"):
		_show_hours(_settings.get("quiet_hours", {}))
	# Comes with the friendship.
	_rows["blossom"].visible = _settings.has("blossom")
	_rows["blossom_color"].visible = _settings.has("blossom_color") and bool(_settings.get("blossom", false))
	for color: String in _colors:
		_colors[color].text = "◉" if color == str(_settings.get("blossom_color", "")) else "●"
	_rows["dances"].visible = _offers_dances
	var spoken: String = str(_settings.get("figure_language", "de"))
	_figure_language.text = str(UiText.SPOKEN.get(spoken, spoken))
	for language: String in _languages:
		_languages[language].set_pressed_no_signal(language == spoken)
	# Without speech recognition there is nothing to switch.
	var listens: bool = bool(_voice.get("can_listen", false))
	for key: String in ["microphone", "barge_in", "needs_name"]:
		_switches[key].disabled = not listens or (key != "microphone" and not _switches["microphone"].button_pressed)
	_voice_hint.text = _voice_help(listens)
	_voice_hint.get_parent().visible = _voice_hint.text != ""
	if _avatar != null:
		_figure_name.text = Figures.title(_avatar.model_path.get_file())


## Short text and colour of the state of the voice.
func _describe_voice() -> Array:
	if not _online:
		return [UiText.of("Keine Verbindung"), UiStyle.BAD]
	match str(_voice.get("state", "off")):
		"loading":
			return [UiText.of("Wird gerade wach …"), UiStyle.WAITING]
		"failed":
			return [UiText.of("Stimme fehlt"), UiStyle.BAD]
		"ready":
			if not bool(_voice.get("can_listen", false)) or not bool(_settings.get("microphone", false)):
				return [UiText.of("Bereit"), UiStyle.GOOD]
			return [UiText.of("Hört auf seinen Namen") if bool(_settings.get("needs_name", false)) else UiText.of("Hört zu"), UiStyle.GOOD]
	return [UiText.of("Stimme aus"), UiStyle.DIM]


func _voice_help(listens: bool) -> String:
	match str(_voice.get("state", "off")):
		"loading":
			return UiText.of("Die Modelle werden geladen. Das dauert ein paar Augenblicke.")
		"failed":
			return UiText.of("Die Stimme konnte nicht starten. Pfade und Modelle stehen in voice.toml, der Grund im Ordner logs (System → Datenordner öffnen).")
		"ready":
			return "" if listens else UiText.of("Kein Mikrofon gefunden oder in voice.toml ausgeschaltet. Schreiben geht immer.")
	return UiText.of("Die Stimme ist in voice.toml ausgeschaltet.")


static func _first_upper(text: String) -> String:
	return text.left(1).to_upper() + text.substr(1)


# --- Sending changes --------------------------------------------------------


func _on_toggled(on: bool, key: String) -> void:
	_settings[key] = on
	settings_changed.emit({key: on})
	_show_state()


func _on_blossom_color(color: String) -> void:
	_settings["blossom_color"] = color
	settings_changed.emit({"blossom_color": color})
	_show_state()


func _on_ui_language(language: String) -> void:
	_settings["ui_language"] = language
	settings_changed.emit({"ui_language": language})
	_speak(language)
	_show_state()


func _on_figure_language(language: String) -> void:
	_settings["figure_language"] = language
	settings_changed.emit({"figure_language": language})
	_show_state()


func _on_slid(value: float, key: String) -> void:
	_change_later({key: int(value)})
	_show_percent(key)


func _on_hour(step: int, edge: String) -> void:
	var hours: Dictionary = _pending.get("quiet_hours", _settings.get("quiet_hours", {"from": 0, "to": 0})).duplicate()
	hours["from"] = int(hours.get("from", 0))
	hours["to"] = int(hours.get("to", 0))
	hours[edge] = posmod(floori(hours[edge] / 60.0) + step, 24) * 60
	_change_later({"quiet_hours": hours})
	_show_hours(hours)


func _change_later(changes: Dictionary) -> void:
	_pending.merge(changes, true)
	_pause = PAUSE_S


func _send_pending() -> void:
	if _pending.is_empty():
		return
	var changes: Dictionary = _pending
	_pending = {}
	_settings.merge(changes, true)
	settings_changed.emit(changes)


func _show_percent(key: String) -> void:
	var label: Label = _sliders[key].get_meta(&"label")
	label.text = "%d %%" % int(_sliders[key].value)


func _show_hours(hours: Dictionary) -> void:
	for edge: String in _hours:
		_hours[edge].text = UiText.of("%d Uhr") % floori(float(hours.get(edge, 0)) / 60.0)


## The first click asks `question`, the second one within a moment does it.
func _sure(button: Button, question: String, action: Callable) -> void:
	if _asking == button:
		_stop_asking()
		action.call()
		return
	_stop_asking()
	_asking = button
	_asking_text = button.text
	_asking_left = SURE_S
	button.text = question
	button.add_theme_color_override("font_color", UiStyle.BAD)
	button.add_theme_color_override("font_hover_color", UiStyle.BAD)


func _stop_asking() -> void:
	if _asking != null and is_instance_valid(_asking):
		_asking.text = _asking_text
		_asking.remove_theme_color_override("font_color")
		_asking.remove_theme_color_override("font_hover_color")
	_asking = null


func _submit(text: String) -> void:
	close()
	if text.strip_edges() != "":
		text_entered.emit(text)


## Closes, so that the avatar is free for what comes next.
func _close_and(action: Callable) -> void:
	close()
	action.call()


# --- Figures ----------------------------------------------------------------


func _show_figures() -> void:
	if _avatar != null and visible and _page == FIGURES:
		_list_figures(Figures.available(), _avatar.model_path.get_file())
	_show_state()


func _list_figures(files: PackedStringArray, current: String) -> void:
	var list: Control = _pages[FIGURES]
	_empty(list)
	for file: String in files:
		var button: Button = _button(Figures.title(file), &"Choice")
		button.alignment = HORIZONTAL_ALIGNMENT_LEFT
		button.toggle_mode = true
		button.clip_text = true
		button.set_pressed_no_signal(file == current)
		button.pressed.connect(_choose_figure.bind(file))
		list.add_child(button)
	var own: Button = _button(UiText.of("Eigene Figuren hinzufügen …"))
	own.pressed.connect(func() -> void: _close_and(_open_folder.bind(Figures.own_dir())))
	list.add_child(own)
	list.add_child(_text(UiText.of("Lege .vrm-Dateien in den Ordner, dann stehen sie hier."), UiStyle.DIM, UiStyle.SMALL_PX))


func _choose_figure(file: String) -> void:
	close()
	figure_chosen.emit(file)


func _open_folder(path: String) -> void:
	DirAccess.make_dir_recursive_absolute(path)
	OS.shell_open(path)


# --- Building ---------------------------------------------------------------


func _build() -> void:
	_stop_asking()
	_empty(self)
	_pages.clear()
	_tabs.clear()
	_switches.clear()
	_sliders.clear()
	_rows.clear()
	_hours.clear()
	_colors.clear()
	_languages.clear()
	_fields.clear()
	_online_parts.clear()
	theme = UiStyle.theme(_scale)
	var back: StyleBoxFlat = UiStyle.box(UiStyle.BACK, _px(16.0), _px(16.0), _px(14.0))
	back.border_color = UiStyle.EDGE
	back.set_border_width_all(1)
	add_theme_stylebox_override("panel", back)
	var rows: VBoxContainer = _stack(12.0)
	rows.custom_minimum_size.x = _px(WIDTH)
	add_child(rows)
	rows.add_child(_build_header())
	_tab_bar = _build_tabs()
	rows.add_child(_tab_bar)
	_scroll = ScrollContainer.new()
	_scroll.horizontal_scroll_mode = ScrollContainer.SCROLL_MODE_DISABLED
	rows.add_child(_scroll)
	var pages: VBoxContainer = _stack(0.0)
	pages.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	_scroll.add_child(pages)
	_pages = {
		HOME: _build_home(), "figure": _build_figure(), "behaviour": _build_behaviour(),
		"voice": _build_voice(), "system": _build_system(), FIGURES: _stack(6.0), MEMORIES: _stack(6.0),
		BOARD: _build_board(), LANGUAGES: _build_languages(),
	}
	for key: String in _pages:
		pages.add_child(_pages[key])
	_go(_page)


func _build_header() -> Control:
	var top: HBoxContainer = _line(8.0)
	_back = _button("‹", &"Flat")
	_back.add_theme_font_size_override("font_size", roundi(_px(20.0)))
	_back.pressed.connect(_go_back)
	top.add_child(_back)
	var names: VBoxContainer = _stack(0.0)
	names.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	names.alignment = BoxContainer.ALIGNMENT_CENTER
	top.add_child(names)
	_title = _text("", UiStyle.TEXT, UiStyle.TITLE_PX)
	_title.add_theme_font_override("font", UiStyle.font(600))
	names.add_child(_title)
	var state: HBoxContainer = _line(6.0)
	names.add_child(state)
	_dot = _text("●", UiStyle.DIM, UiStyle.SMALL_PX)
	state.add_child(_dot)
	_status = _text("", UiStyle.DIM, UiStyle.SMALL_PX)
	state.add_child(_status)
	var shut: Button = _button("×", &"Flat")
	shut.add_theme_font_size_override("font_size", roundi(_px(20.0)))
	shut.pressed.connect(close)
	top.add_child(shut)
	return top


func _build_tabs() -> Control:
	var bar: HBoxContainer = _line(2.0)
	for key: String in TABS:
		var tab: Button = _button(UiText.of(TABS[key]), &"Choice")
		tab.toggle_mode = true
		tab.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		tab.add_theme_font_size_override("font_size", roundi(_px(13.0)))
		tab.pressed.connect(_go.bind(key))
		bar.add_child(tab)
		_tabs[key] = tab
	return bar


func _build_home() -> Control:
	var page: VBoxContainer = _stack(12.0)
	var online: VBoxContainer = _stack(12.0)
	page.add_child(online)
	_online_parts.append(online)

	var talk: HBoxContainer = _line(6.0)
	online.add_child(talk)
	_input = LineEdit.new()
	_input.placeholder_text = UiText.of("Sag etwas …")
	_input.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	_input.text_submitted.connect(_submit)
	_input.text_changed.connect(func(_new: String) -> void: _left = FORGOTTEN_S)
	talk.add_child(_input)
	var send: Button = _button("➤", &"Accent")
	send.pressed.connect(func() -> void: _submit(_input.text))
	talk.add_child(send)

	_bond_row = _stack(6.0)
	online.add_child(_bond_row)
	_bond_text = _text("", UiStyle.HEART, 13.0)
	_bond_row.add_child(_bond_text)
	_bond_bar = ProgressBar.new()
	_bond_bar.max_value = 1.0
	_bond_bar.step = 0.0
	_bond_bar.show_percentage = false
	_bond_bar.custom_minimum_size.y = _px(6.0)
	_bond_bar.mouse_filter = Control.MOUSE_FILTER_IGNORE
	_bond_row.add_child(_bond_bar)

	var snacks: HBoxContainer = _line(6.0)
	online.add_child(snacks)
	for food: String in Meal.FOODS:
		snacks.add_child(_tile(Meal.FOODS[food][0], UiText.of(Meal.FOODS[food][1]), func() -> void: food_chosen.emit(food)))
	var games: HBoxContainer = _line(6.0)
	online.add_child(games)
	games.add_child(_tile("🙈", UiText.of("Verstecken"), func() -> void: game_wanted.emit()))
	games.add_child(_tile("⭕", UiText.of("Tic-Tac-Toe"), _go.bind(BOARD), false))
	games.add_child(_tile("💃", UiText.of("Tanzen"), func() -> void: dance_wanted.emit()))

	var foot: HBoxContainer = _line(6.0)
	page.add_child(foot)
	var settings: Button = _button(UiText.of("⚙  Einstellungen"), &"Flat")
	settings.pressed.connect(_go.bind("figure"))
	foot.add_child(settings)
	_online_parts.append(settings)
	var space := Control.new()
	space.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	foot.add_child(space)
	var quit: Button = _button(UiText.of("Beenden"), &"Flat")
	quit.pressed.connect(_sure.bind(quit, UiText.of("Wirklich beenden?"), _on_quit))
	foot.add_child(quit)
	return page


# --- Tic-tac-toe --------------------------------------------------------------


func _build_board() -> Control:
	var page: VBoxContainer = _stack(10.0)
	_board_text = _text("")
	_board_text.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
	page.add_child(_board_text)
	var board := GridContainer.new()
	board.columns = 3
	board.size_flags_horizontal = Control.SIZE_SHRINK_CENTER
	for gap: StringName in [&"h_separation", &"v_separation"]:
		board.add_theme_constant_override(gap, roundi(_px(6.0)))
	page.add_child(board)
	for i: int in 9:
		var field: Button = _button("")
		field.custom_minimum_size = Vector2.ONE * _px(76.0)
		field.add_theme_font_size_override("font_size", roundi(_px(34.0)))
		field.pressed.connect(_on_field.bind(i))
		board.add_child(field)
		_fields.append(field)
	var again: Button = _button(UiText.of("Neue Runde"))
	again.size_flags_horizontal = Control.SIZE_SHRINK_CENTER
	again.pressed.connect(_new_round)
	page.add_child(again)
	return page


## They take turns in starting.
func _new_round() -> void:
	_game = TicTacToe.new()
	_user_starts = not _user_starts
	_thinking = 0.0 if _user_starts else THINK_S
	_show_board()


func _on_field(field: int) -> void:
	_left = FORGOTTEN_S
	if _thinking <= 0.0 and _game.put(field, TicTacToe.USER):
		_thinking = THINK_S
		_after_move()


func _after_move() -> void:
	var result: TicTacToe.Result = _game.result()
	if result != TicTacToe.Result.OPEN:
		_thinking = 0.0
		board_played.emit(RESULTS[result][0])
	_show_board()


func _show_board() -> void:
	for i: int in _fields.size():
		var owner_of: int = _game.fields[i]
		_fields[i].text = ["", "×", "○"][owner_of]
		var color: Color = UiStyle.ACCENT_HOVER if owner_of == TicTacToe.USER else UiStyle.HEART
		for state: StringName in [&"font_color", &"font_hover_color", &"font_pressed_color", &"font_hover_pressed_color"]:
			_fields[i].add_theme_color_override(state, color)
	var result: TicTacToe.Result = _game.result()
	if result != TicTacToe.Result.OPEN:
		_board_text.text = UiText.of(RESULTS[result][1])
	else:
		_board_text.text = UiText.of("Hm, lass mich überlegen …") if _thinking > 0.0 else UiText.of("Du bist dran (×)")


func _on_quit() -> void:
	_close_and(quit_wanted.emit)


func _build_figure() -> Control:
	var page: VBoxContainer = _stack(6.0)
	_figure_name = _text("", UiStyle.DIM)
	page.add_child(_link(UiText.of("Figur"), _figure_name, FIGURES))
	_figure_language = _text("", UiStyle.DIM)
	page.add_child(_link(UiText.of("Sprache"), _figure_language, LANGUAGES))
	page.add_child(_slider("figure_size", UiText.of("Größe"), 60.0, 160.0, 10.0))
	page.add_child(_switch("ragdoll_falls", UiText.of("Stoffpuppe"), UiText.of("Hängt und fällt schlaff, statt sich abzufangen.")))
	page.add_child(_switch("blossom", UiText.of("Blüte im Haar"), UiText.of("Dein Freundschaftsgeschenk.")))
	var colors: HBoxContainer = _line(2.0)
	for color: String in Blossom.COLORS:
		var dot: Button = _button("", &"Flat")
		dot.add_theme_font_size_override("font_size", roundi(_px(20.0)))
		for state: StringName in [&"font_color", &"font_hover_color", &"font_pressed_color"]:
			dot.add_theme_color_override(state, Blossom.COLORS[color][0])
		dot.pressed.connect(_on_blossom_color.bind(color))
		colors.add_child(dot)
		_colors[color] = dot
	_rows["blossom_color"] = _row(UiText.of("Farbe der Blüte"), "", colors)
	page.add_child(_rows["blossom_color"])
	var dances: Button = _button(UiText.of("Laden …"), &"Inner")
	dances.size_flags_vertical = Control.SIZE_SHRINK_CENTER
	dances.pressed.connect(func() -> void: _close_and(dances_wanted.emit))
	_rows["dances"] = _row(UiText.of("Mehr Tänze"), UiText.of("Acht zusätzliche Tänze aus dem Internet. Quelle und Lizenz siehst du vorher."), dances)
	page.add_child(_rows["dances"])
	return page


func _build_languages() -> Control:
	var page: VBoxContainer = _stack(8.0)
	var grid := GridContainer.new()
	grid.columns = 2
	for gap: StringName in [&"h_separation", &"v_separation"]:
		grid.add_theme_constant_override(gap, roundi(_px(6.0)))
	page.add_child(grid)
	for language: String in UiText.SPOKEN:
		var button: Button = _button(UiText.SPOKEN[language], &"Choice")
		button.toggle_mode = true
		button.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		button.pressed.connect(_on_figure_language.bind(language))
		grid.add_child(button)
		_languages[language] = button
	var help: Label = _text(UiText.of("So spricht und schreibt die Figur, und so versteht sie dich."), UiStyle.DIM, UiStyle.SMALL_PX)
	help.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
	page.add_child(help)
	return page


func _build_behaviour() -> Control:
	var page: VBoxContainer = _stack(6.0)
	page.add_child(_switch("nudges_windows", UiText.of("Fenster anstupsen"), UiText.of("Schiebt aus Langeweile mal ein Fenster, höchstens zweimal pro Stunde.")))
	var hours: HBoxContainer = _line(4.0)
	for edge: String in ["from", "to"]:
		if edge == "to":
			hours.add_child(_text(UiText.of("bis"), UiStyle.DIM))
		for step: int in [-1, 1]:
			var button: Button = _button("−" if step < 0 else "+", &"Inner")
			button.pressed.connect(_on_hour.bind(step, edge))
			hours.add_child(button)
			if step < 0:
				_hours[edge] = _text("")
				_hours[edge].custom_minimum_size.x = _px(48.0)
				_hours[edge].horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
				hours.add_child(_hours[edge])
	page.add_child(_block(UiText.of("Ruhezeit"), UiText.of("Dann meldet es sich nicht von selbst. Gleiche Zeiten heißen: keine Ruhezeit."), hours))
	page.add_child(_switch("remembers_talks", UiText.of("Gespräche merken"), UiText.of("Schreibt auf diesem Computer auf, worüber ihr redet.")))
	page.add_child(_link(UiText.of("Erinnerungen ansehen"), null, MEMORIES))
	return page


func _build_voice() -> Control:
	var page: VBoxContainer = _stack(6.0)
	_voice_hint = _text("", UiStyle.DIM, UiStyle.SMALL_PX)
	_voice_hint.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
	page.add_child(_card(_voice_hint))
	page.add_child(_slider("volume", UiText.of("Lautstärke"), 0.0, 100.0, 5.0))
	page.add_child(_switch("microphone", UiText.of("Mikrofon"), UiText.of("Aus heißt: Das Gerät ist geschlossen.")))
	page.add_child(_switch("needs_name", UiText.of("Nur auf Namen hören"), UiText.of("Antwortet erst, wenn du es beim Namen rufst.")))
	page.add_child(_switch("barge_in", UiText.of("Unterbrechen erlauben"), UiText.of("Du kannst dazwischenreden. Ohne Headset besser aus.")))
	return page


func _build_system() -> Control:
	var page: VBoxContainer = _stack(6.0)
	var languages: HBoxContainer = _line(6.0)
	for language: String in UiText.LANGUAGES:
		var button: Button = _button(UiText.LANGUAGES[language], &"Choice")
		button.toggle_mode = true
		button.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		button.set_pressed_no_signal(language == UiText.language)
		button.pressed.connect(_on_ui_language.bind(language))
		languages.add_child(button)
	page.add_child(_block(UiText.of("Sprache des Menüs"), UiText.of("Die Figur hat ihre eigene, unter Figur."), languages))
	page.add_child(_switch("lean_graphics", UiText.of("Sparsame Grafik"), UiText.of("Braucht weniger Speicher und sieht etwas anders aus. Startet die Figur neu.")))
	var folder: Button = _button(UiText.of("Öffnen"), &"Inner")
	folder.size_flags_vertical = Control.SIZE_SHRINK_CENTER
	folder.pressed.connect(func() -> void: _close_and(_open_folder.bind(Figures.own_dir().get_base_dir())))
	page.add_child(_row(UiText.of("Datenordner"), UiText.of("Eigene Figuren, voice.toml, apps.toml und Protokolle."), folder))
	page.add_child(_text("Nudgeling %s" % ProjectSettings.get_setting("application/config/version", ""), UiStyle.DIM, UiStyle.SMALL_PX))
	return page


func _px(units: float) -> float:
	return units * _scale


func _stack(gap: float) -> VBoxContainer:
	var stack := VBoxContainer.new()
	stack.add_theme_constant_override("separation", roundi(_px(gap)))
	return stack


func _line(gap: float) -> HBoxContainer:
	var line := HBoxContainer.new()
	line.add_theme_constant_override("separation", roundi(_px(gap)))
	return line


func _text(text: String, color: Color = UiStyle.TEXT, units: float = UiStyle.TEXT_PX) -> Label:
	var label := Label.new()
	label.text = text
	label.mouse_filter = Control.MOUSE_FILTER_IGNORE
	label.add_theme_color_override("font_color", color)
	label.add_theme_font_size_override("font_size", roundi(_px(units)))
	return label


func _button(text: String, kind: StringName = &"") -> Button:
	var button := Button.new()
	button.text = text
	button.theme_type_variation = kind
	button.focus_mode = Control.FOCUS_NONE
	return button


func _card(content: Control) -> PanelContainer:
	var card := PanelContainer.new()
	card.add_theme_stylebox_override("panel", UiStyle.box(UiStyle.CARD, _px(10.0), _px(12.0), _px(9.0)))
	card.add_child(content)
	return card


## A picture with its name below; closes the menu and does `action`.
func _tile(picture: String, caption: String, action: Callable, closes: bool = true) -> Button:
	var tile: Button = _button("%s\n%s" % [picture, caption])
	tile.add_theme_font_size_override("font_size", roundi(_px(13.0)))
	tile.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	tile.pressed.connect(_close_and.bind(action) if closes else action)
	return tile


func _name_and_help(title: String, help: String) -> VBoxContainer:
	var words: VBoxContainer = _stack(1.0)
	words.mouse_filter = Control.MOUSE_FILTER_IGNORE
	words.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	words.alignment = BoxContainer.ALIGNMENT_CENTER
	words.add_child(_text(title))
	if help != "":
		var small: Label = _text(help, UiStyle.DIM, UiStyle.SMALL_PX)
		small.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
		words.add_child(small)
	return words


## Name and explanation with `control` at the right.
func _row(title: String, help: String, control: Control) -> PanelContainer:
	var line: HBoxContainer = _line(12.0)
	line.mouse_filter = Control.MOUSE_FILTER_IGNORE
	line.add_child(_name_and_help(title, help))
	line.add_child(control)
	return _card(line)


## Name and explanation with `control` below.
func _block(title: String, help: String, control: Control) -> PanelContainer:
	var stack: VBoxContainer = _stack(6.0)
	stack.add_child(_name_and_help(title, help))
	stack.add_child(control)
	return _card(stack)


## A setting that is on or off; the whole row can be clicked.
func _switch(key: String, title: String, help: String) -> Control:
	var switch := UiSwitch.new(_scale)
	switch.toggled.connect(_on_toggled.bind(key))
	_switches[key] = switch
	var row: PanelContainer = _row(title, help, switch)
	row.gui_input.connect(func(event: InputEvent) -> void:
		var click := event as InputEventMouseButton
		if click != null and click.pressed and click.button_index == MOUSE_BUTTON_LEFT and not switch.disabled:
			switch.button_pressed = not switch.button_pressed)
	_rows[key] = row
	return row


## A setting in percent.
func _slider(key: String, title: String, from: float, to: float, step: float) -> Control:
	var top: HBoxContainer = _line(8.0)
	top.add_child(_name_and_help(title, ""))
	var percent: Label = _text("", UiStyle.DIM)
	top.add_child(percent)
	var slider := HSlider.new()
	slider.min_value = from
	slider.max_value = to
	slider.step = step
	slider.scrollable = false
	slider.focus_mode = Control.FOCUS_NONE
	slider.set_meta(&"label", percent)
	slider.value_changed.connect(_on_slid.bind(key))
	_sliders[key] = slider
	var stack: VBoxContainer = _stack(6.0)
	stack.add_child(top)
	stack.add_child(slider)
	return _card(stack)


## Leads to `page`; `now` shows what is chosen there.
func _link(title: String, now: Label, page: String) -> Control:
	var button: Button = _button("")
	button.pressed.connect(_go.bind(page))
	var line: HBoxContainer = _line(8.0)
	line.mouse_filter = Control.MOUSE_FILTER_IGNORE
	line.set_anchors_and_offsets_preset(Control.PRESET_FULL_RECT)
	line.offset_left = _px(12.0)
	line.offset_right = -_px(12.0)
	line.add_child(_name_and_help(title, ""))
	if now != null:
		line.add_child(now)
	line.add_child(_text("›", UiStyle.DIM, 18.0))
	button.add_child(line)
	button.custom_minimum_size.y = _px(42.0)
	return button


## Removes everything in `parent`. Not at once freed: one of them may be the
## button that is just being pressed.
func _empty(parent: Node) -> void:
	for child: Node in parent.get_children():
		parent.remove_child(child)
		child.queue_free()
