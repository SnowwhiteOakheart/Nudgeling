class_name UiSwitch
extends BaseButton
## An on/off switch with a sliding knob.

const SIZE := Vector2(38.0, 22.0)
const GAP := 3.0
## How long the knob slides (s).
const SLIDE_S := 0.12

var _scale: float
## Where the knob is, 0 = off, 1 = on.
var _knob: float = 0.0


func _init(scale: float = 1.0) -> void:
	_scale = scale
	toggle_mode = true
	focus_mode = Control.FOCUS_NONE
	custom_minimum_size = SIZE * scale
	size_flags_vertical = Control.SIZE_SHRINK_CENTER


func _process(delta: float) -> void:
	var goal: float = 1.0 if button_pressed else 0.0
	if is_equal_approx(_knob, goal):
		return
	_knob = move_toward(_knob, goal, delta / SLIDE_S)
	queue_redraw()


func _notification(what: int) -> void:
	if what in [NOTIFICATION_MOUSE_ENTER, NOTIFICATION_MOUSE_EXIT]:
		queue_redraw()


func _draw() -> void:
	var area := Rect2(Vector2((size - custom_minimum_size) * 0.5), custom_minimum_size)
	var off: Color = UiStyle.INNER_HOVER if is_hovered() else UiStyle.CARD_PRESSED
	var on: Color = UiStyle.ACCENT_HOVER if is_hovered() else UiStyle.ACCENT
	var color: Color = off.lerp(on, _knob)
	if disabled:
		color.a = 0.4
	draw_style_box(UiStyle.box(color, area.size.y * 0.5), area)
	var side: float = area.size.y - GAP * 2.0 * _scale
	var travel: float = area.size.x - side - GAP * 2.0 * _scale
	var at := area.position + Vector2(GAP * _scale + travel * _knob, GAP * _scale)
	draw_style_box(UiStyle.box(Color(UiStyle.TEXT, 0.4 if disabled else 1.0), side * 0.5), Rect2(at, Vector2(side, side)))
