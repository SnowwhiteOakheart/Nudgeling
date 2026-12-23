class_name UiStyle
## Look of everything the user reads or clicks: colours, font and controls.
## Sizes are given for a screen at 100 % and multiplied by the scale the user
## has set for the monitor, as other programs do.

const BACK := Color("1b1924f7")
const CARD := Color("2a2737")
const CARD_HOVER := Color("363247")
const CARD_PRESSED := Color("474160")
const INNER_HOVER := Color("565070")
const EDGE := Color("ffffff1c")
const TEXT := Color("f4f2fb")
const DIM := Color("aba6c0")
const ACCENT := Color("8b7bff")
const ACCENT_HOVER := Color("a093ff")
const HEART := Color("ff8db4")
const GOOD := Color("67d99a")
const WAITING := Color("ffc861")
const BAD := Color("ff7d7d")

const FONTS: PackedStringArray = ["Segoe UI Variable Text", "Segoe UI", "Inter", "Noto Sans", "Cantarell", "Ubuntu"]
const TEXT_PX := 14.0
const SMALL_PX := 12.0
const TITLE_PX := 17.0


## Scale of monitor `screen` (Godot's index), 1.0 = 100 %.
static func scale_of(screen: int) -> float:
	var scale: float = DisplayServer.screen_get_dpi(screen) / 96.0 if OS.get_name() == "Windows" \
			else DisplayServer.screen_get_scale(screen)
	return clampf(snappedf(scale, 0.05), 1.0, 3.0)


## Scale of the monitor at `at` (desktop pixels).
static func scale_at(at: Vector2) -> float:
	var spot := Rect2(at + Vector2(StageSpace.desktop_origin()) - Vector2(0.0, 2.0), Vector2.ONE)
	return scale_of(DisplayServer.get_screen_from_rect(spot))


static func largest_scale() -> float:
	var largest: float = 1.0
	for i: int in DisplayServer.get_screen_count():
		largest = maxf(largest, scale_of(i))
	return largest


static func box(color: Color, radius: float, margin_x: float = 0.0, margin_y: float = 0.0) -> StyleBoxFlat:
	var style := StyleBoxFlat.new()
	style.bg_color = color
	style.set_corner_radius_all(roundi(radius))
	style.corner_detail = 12
	style.content_margin_left = margin_x
	style.content_margin_right = margin_x
	style.content_margin_top = margin_y
	style.content_margin_bottom = margin_y
	return style


static func font(weight: int = 400) -> SystemFont:
	var found := SystemFont.new()
	found.font_names = FONTS
	found.font_weight = weight
	return found


## Everything for controls below a panel, `scale` times as large.
static func theme(scale: float) -> Theme:
	var look := Theme.new()
	look.default_font = font()
	look.default_font_size = roundi(TEXT_PX * scale)
	look.set_color("font_color", "Label", TEXT)
	_buttons(look, "Button", scale, [CARD, CARD_HOVER, CARD_PRESSED])
	look.set_type_variation("Accent", "Button")
	_buttons(look, "Accent", scale, [ACCENT, ACCENT_HOVER, ACCENT])
	# On a card.
	look.set_type_variation("Inner", "Button")
	_buttons(look, "Inner", scale, [CARD_PRESSED, INNER_HOVER, CARD_HOVER])
	look.set_type_variation("Flat", "Button")
	_buttons(look, "Flat", scale, [Color.TRANSPARENT, CARD_HOVER, CARD_PRESSED])
	# Which one is chosen: pressed stays.
	look.set_type_variation("Choice", "Button")
	_buttons(look, "Choice", scale, [Color.TRANSPARENT, CARD_HOVER, ACCENT])
	look.set_color("font_color", "Choice", DIM)
	var line: StyleBoxFlat = box(CARD, 9.0 * scale, 12.0 * scale, 8.0 * scale)
	look.set_stylebox("normal", "LineEdit", line)
	var focused: StyleBoxFlat = line.duplicate()
	focused.border_color = ACCENT
	focused.set_border_width_all(maxi(roundi(1.5 * scale), 1))
	look.set_stylebox("focus", "LineEdit", focused)
	look.set_color("font_color", "LineEdit", TEXT)
	look.set_color("font_placeholder_color", "LineEdit", DIM)
	look.set_color("caret_color", "LineEdit", TEXT)
	look.set_color("selection_color", "LineEdit", Color(ACCENT, 0.5))
	look.set_stylebox("background", "ProgressBar", box(Color(1.0, 1.0, 1.0, 0.1), 3.0 * scale))
	look.set_stylebox("fill", "ProgressBar", box(HEART, 3.0 * scale))
	_slider(look, scale)
	var bar: StyleBoxFlat = box(Color(1.0, 1.0, 1.0, 0.22), 3.0 * scale, 3.0 * scale)
	for state: String in ["grabber", "grabber_highlight", "grabber_pressed"]:
		look.set_stylebox(state, "VScrollBar", bar)
	look.set_stylebox("scroll", "VScrollBar", box(Color.TRANSPARENT, 0.0, 3.0 * scale))
	return look


static func _buttons(look: Theme, type: String, scale: float, colors: Array[Color]) -> void:
	var states: Dictionary[String, Color] = {
		"normal": colors[0], "hover": colors[1], "pressed": colors[2], "hover_pressed": colors[2],
		"disabled": Color(colors[0], colors[0].a * 0.4),
	}
	for state: String in states:
		look.set_stylebox(state, type, box(states[state], 9.0 * scale, 10.0 * scale, 6.0 * scale))
	look.set_stylebox("focus", type, StyleBoxEmpty.new())
	for state: String in ["font_color", "font_hover_color", "font_pressed_color", "font_hover_pressed_color", "font_focus_color"]:
		look.set_color(state, type, TEXT)
	look.set_color("font_disabled_color", type, Color(DIM, 0.5))


static func _slider(look: Theme, scale: float) -> void:
	var groove: StyleBoxFlat = box(Color(1.0, 1.0, 1.0, 0.14), 2.0 * scale, 0.0, 2.0 * scale)
	var filled: StyleBoxFlat = box(ACCENT, 2.0 * scale, 0.0, 2.0 * scale)
	look.set_stylebox("slider", "HSlider", groove)
	look.set_stylebox("grabber_area", "HSlider", filled)
	look.set_stylebox("grabber_area_highlight", "HSlider", filled)
	look.set_icon("grabber", "HSlider", _disc(roundi(16.0 * scale), TEXT))
	look.set_icon("grabber_highlight", "HSlider", _disc(roundi(16.0 * scale), Color.WHITE))
	look.set_icon("grabber_disabled", "HSlider", _disc(roundi(16.0 * scale), DIM))


static func _disc(size: int, color: Color) -> ImageTexture:
	var image := Image.create_empty(size, size, false, Image.FORMAT_RGBA8)
	var middle := Vector2.ONE * (size - 1) * 0.5
	for y: int in size:
		for x: int in size:
			var inside: float = clampf(size * 0.5 - middle.distance_to(Vector2(x, y)), 0.0, 1.0)
			image.set_pixel(x, y, Color(color, inside))
	return ImageTexture.create_from_image(image)
