class_name SpeechBubble
extends PanelContainer
## Speech bubble next to the avatar's head. Shows one text for a while and
## follows the avatar; a click closes it.

const GAP_PX := 10.0
const TEXT_WIDTH_PX := 260.0
const FADE_S := 0.2

var _avatar: AvatarController
var _space: StageSpace
var _label := Label.new()
var _left: float = 0.0


func _ready() -> void:
	visible = false
	mouse_filter = Control.MOUSE_FILTER_STOP
	var style := StyleBoxFlat.new()
	style.bg_color = Color(1.0, 1.0, 1.0, 0.95)
	style.set_corner_radius_all(14)
	style.set_content_margin_all(12.0)
	style.set_border_width_all(2)
	style.border_color = Color(0.35, 0.33, 0.45, 0.9)
	add_theme_stylebox_override("panel", style)
	_label.mouse_filter = Control.MOUSE_FILTER_IGNORE
	_label.add_theme_color_override("font_color", Color(0.15, 0.14, 0.2))
	_label.add_theme_font_size_override("font_size", 17)
	add_child(_label)


func setup(avatar: AvatarController, space: StageSpace) -> void:
	_avatar = avatar
	_space = space


func show_text(text: String, duration_ms: int) -> void:
	if text.strip_edges() == "" or duration_ms <= 0:
		visible = false
		return
	# Short lines stay on one line, long ones wrap at a fixed width.
	_label.autowrap_mode = TextServer.AUTOWRAP_OFF
	_label.custom_minimum_size = Vector2.ZERO
	_label.text = text
	if _label.get_minimum_size().x > TEXT_WIDTH_PX:
		_label.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
		_label.custom_minimum_size = Vector2(TEXT_WIDTH_PX, 0.0)
	_left = duration_ms / 1000.0
	modulate.a = 1.0
	visible = true
	reset_size()
	_follow()


## Top-left corner for a bubble of `bubble` size next to `avatar` that stays
## inside `area` (the monitor, all in overlay pixels): above the head, else beside it.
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
		visible = false
		accept_event()


func _process(delta: float) -> void:
	if not visible:
		return
	_left -= delta
	if _left <= 0.0:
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
	var screen: Rect2 = _space.layout.screen_at(_avatar.anchor_px)
	position = place(size, local, Rect2(_space.to_local_px(screen.position), screen.size))
