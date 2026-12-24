class_name SpeechBubble
extends PanelContainer
## Speech bubble next to the avatar's head. Shows one text for a while and
## follows the avatar; a click closes it. Can also ask a question with a yes
## and a no button.

## The user pressed a button.
signal answered(id: int, accepted: bool)

const GAP_PX := 10.0
const TEXT_WIDTH_PX := 270.0
const TEXT_PX := 15.0
const BUTTON_PX := Vector2(76.0, 34.0)
const PAPER := Color("fffffff5")
const INK := Color("26233a")
const FADE_S := 0.2
## Buttons only work after this time, so that a click meant for the window
## below does not hit a bubble that just popped up.
const GUARD_S := 0.7
const NO_QUESTION := -1

var _avatar: AvatarController
var _space: StageSpace
var _scale: float = 1.0
var _label := Label.new()
var _buttons := HBoxContainer.new()
var _left: float = 0.0
var _question: int = NO_QUESTION
var _guard: float = 0.0


func _ready() -> void:
	visible = false
	mouse_filter = Control.MOUSE_FILTER_STOP
	_label.mouse_filter = Control.MOUSE_FILTER_IGNORE
	_label.add_theme_color_override("font_color", INK)
	var rows := VBoxContainer.new()
	rows.mouse_filter = Control.MOUSE_FILTER_IGNORE
	rows.add_theme_constant_override("separation", 10)
	add_child(rows)
	rows.add_child(_label)
	_buttons.alignment = BoxContainer.ALIGNMENT_END
	_buttons.visible = false
	rows.add_child(_buttons)
	_add_button(false)
	_add_button(true)
	_dress(1.0)


## Everything `scale` times as large.
func _dress(scale_now: float) -> void:
	_scale = scale_now
	theme = UiStyle.theme(_scale)
	var style: StyleBoxFlat = UiStyle.box(PAPER, 16.0 * _scale, 14.0 * _scale, 10.0 * _scale)
	style.set_border_width_all(1)
	style.border_color = Color(INK, 0.25)
	add_theme_stylebox_override("panel", style)
	_label.add_theme_font_size_override("font_size", roundi(TEXT_PX * _scale))
	for button: Button in _buttons.get_children():
		button.custom_minimum_size = BUTTON_PX * _scale


func _add_button(accepts: bool) -> void:
	var button := Button.new()
	# Only the mouse: a key meant for something else must not answer.
	button.focus_mode = Control.FOCUS_NONE
	if accepts:
		button.theme_type_variation = &"Accent"
	button.pressed.connect(_answer.bind(accepts))
	_buttons.add_child(button)


func setup(avatar: AvatarController, space: StageSpace) -> void:
	_avatar = avatar
	_space = space


## Asks for permission. Nothing else is shown until it is answered or void.
func ask(id: int, text: String, timeout_ms: int) -> void:
	close_any_question()
	show_text(text, timeout_ms)
	if not visible:
		return
	_question = id
	(_buttons.get_child(0) as Button).text = UiText.of("Nein")
	(_buttons.get_child(1) as Button).text = UiText.of("Ja")
	_guard = GUARD_S
	_set_buttons_disabled(true)
	_buttons.visible = true
	_follow()


## Takes the question `id` off the screen.
func close_question(id: int) -> void:
	if id == _question:
		close_any_question()


func is_asking() -> bool:
	return _question != NO_QUESTION


## Takes back whatever is asked.
func close_any_question() -> void:
	if not is_asking():
		return
	_question = NO_QUESTION
	_buttons.visible = false
	visible = false


func _answer(accepted: bool) -> void:
	var id: int = _question
	if id == NO_QUESTION or _guard > 0.0:
		return
	close_any_question()
	answered.emit(id, accepted)


func _set_buttons_disabled(disabled: bool) -> void:
	for button: Button in _buttons.get_children():
		button.disabled = disabled


func show_text(text: String, duration_ms: int) -> void:
	if is_asking():
		return
	if text.strip_edges() == "" or duration_ms <= 0:
		visible = false
		return
	if _avatar != null and not is_equal_approx(UiStyle.scale_at(_avatar.anchor_px), _scale):
		_dress(UiStyle.scale_at(_avatar.anchor_px))
	# Short lines stay on one line, long ones wrap at a fixed width.
	_label.autowrap_mode = TextServer.AUTOWRAP_OFF
	_label.custom_minimum_size = Vector2.ZERO
	_label.text = text
	if _label.get_minimum_size().x > TEXT_WIDTH_PX * _scale:
		_label.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
		_label.custom_minimum_size = Vector2(TEXT_WIDTH_PX * _scale, 0.0)
	_left = duration_ms / 1000.0
	modulate.a = 1.0
	visible = true
	reset_size()
	_follow()


## Top-left corner for a bubble of `bubble` size next to `avatar` that stays
## inside `area` (all in overlay pixels): above the head, else beside it.
static func place(bubble: Vector2, avatar: Rect2, area: Rect2) -> Vector2:
	var at := Vector2(avatar.get_center().x - bubble.x * 0.5, avatar.position.y - bubble.y - GAP_PX)
	if at.y < area.position.y:
		at.y = avatar.position.y
		at.x = avatar.end.x + GAP_PX
		if at.x + bubble.x > area.end.x:
			at.x = avatar.position.x - bubble.x - GAP_PX
	return at.clamp(area.position, (area.end - bubble).max(area.position))


func _gui_input(event: InputEvent) -> void:
	var mb := event as InputEventMouseButton
	if mb != null and mb.pressed:
		if not is_asking():
			visible = false
		accept_event()


func _process(delta: float) -> void:
	if not visible:
		return
	_left -= delta
	if _guard > 0.0:
		_guard -= delta
		if _guard <= 0.0:
			_set_buttons_disabled(false)
	if _left <= 0.0:
		close_any_question()
		visible = false
		return
	modulate.a = clampf(_left / FADE_S, 0.0, 1.0)
	_follow()


func _follow() -> void:
	if _avatar == null or _space == null:
		return
	# Wrapped labels learn their height one frame late.
	reset_size()
	var bounds: Rect2i = _avatar.screen_bounds()
	var local := Rect2(_space.to_local_px(Vector2(bounds.position)), Vector2(bounds.size))
	position = place(size, local, _space.visible_area(_avatar.anchor_px))
