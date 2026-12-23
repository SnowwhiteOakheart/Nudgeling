class_name Meal
extends Label
## The snack in the avatar's hand while it eats: gets smaller with every bite.
## Pure decoration, how it tasted is decided by the daemon (`avatar_fed`).

## Finished eating `food`; not sent if the meal was interrupted.
signal eaten(food: String)

## Food (protocol name) -> picture and German name.
const FOODS := {
	"apple": ["🍎", "Apfel"],
	"cake": ["🍰", "Kuchen"],
	"onigiri": ["🍙", "Onigiri"],
	"tea": ["🍵", "Tee"],
}
## Size compared to the avatar's height.
const SIZE_SHARE := 0.085
## From the wrist to what the fingers hold, compared to the avatar's height.
const IN_HAND := Vector2(0.0, -0.045)

var _avatar: AvatarController
var _space: StageSpace
var _food: String = ""


func _init() -> void:
	mouse_filter = Control.MOUSE_FILTER_IGNORE
	horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
	vertical_alignment = VERTICAL_ALIGNMENT_CENTER
	visible = false


func setup(avatar: AvatarController, space: StageSpace) -> void:
	_avatar = avatar
	_space = space
	avatar.meal_over.connect(_on_meal_over)


## Eats it now, unless the avatar has its hands full.
func serve(food: String) -> void:
	if not FOODS.has(food):
		return
	_avatar.play_gesture(&"eat")
	if not _avatar.is_eating():
		return
	_food = food
	text = FOODS[food][0]
	_follow()
	visible = true


func _on_meal_over(finished: bool) -> void:
	var food: String = _food
	_food = ""
	visible = false
	if finished and food != "":
		eaten.emit(food)


func _process(_delta: float) -> void:
	if visible:
		_follow()


func _follow() -> void:
	var height: float = _avatar.screen_bounds().size.y
	add_theme_font_size_override("font_size", maxi(roundi(height * SIZE_SHARE), 8))
	reset_size()
	pivot_offset = size * 0.5
	scale = Vector2.ONE * GesturePose.food_left(_avatar.gesture_time())
	var hand: Vector2 = _space.to_local_px(_avatar.joint_px(Ragdoll.Joint.R_HAND))
	position = hand + IN_HAND * height - size * 0.5
