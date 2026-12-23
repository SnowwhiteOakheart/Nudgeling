class_name StageSpace
extends RefCounted
## Converts between physical desktop pixels (daemon coordinates) and the 3D
## world of the stage. The avatar lives on the plane z = 0; the camera looks
## down -Z.
##
## The overlay window is only as large as the avatar needs and moves along with
## it, so the avatar keeps its place inside the window. Without a window to
## move (Wayland) the window covers the whole area.
##
## On the avatar plane a pixel always belongs to the same world point, no
## matter where the camera is: when it follows the avatar sideways, its
## frustum is shifted the other way. So the avatar is seen from the front on
## every monitor instead of being distorted at the edges of a wide desktop.

## How quickly the camera follows the avatar (1/s).
const CAMERA_FOLLOW := 6.0

var camera: Camera3D
## Area the avatar can use in physical desktop pixels: all its monitors.
var overlay_rect: Rect2i
## Part of it the window shows. Not rounded, unlike the real window: so the
## picture does not tremble inside the window while the avatar moves.
var window_rect: Rect2
var layout: DesktopLayout

var _pixels_per_meter: float
var _fov: float
var _window: Window
## Where the feet are inside the window.
var _feet_in_window: Vector2
var _window_size: Vector2
## Additional room above and below, for something longer than the avatar.
var _more_room := Vector2.ZERO


func _init(p_camera: Camera3D, pixels_per_meter: float, fov: float) -> void:
	camera = p_camera
	_pixels_per_meter = pixels_per_meter
	_fov = fov


## Uses a new monitor layout; `p_overlay_rect` is the area it covers.
func set_layout(p_layout: DesktopLayout, p_overlay_rect: Rect2i) -> void:
	layout = p_layout
	overlay_rect = p_overlay_rect
	if _window == null:
		window_rect = Rect2(overlay_rect)


## Another size for the avatar. Afterwards window and camera have to be set anew.
func set_pixels_per_meter(value: float) -> void:
	_pixels_per_meter = value


## From now on `window` (null = none) follows the avatar, whose feet stay at
## `feet` in it.
func follow_with(window: Window, feet: Vector2) -> void:
	_window = window
	_feet_in_window = feet
	_more_room = Vector2.ZERO
	if window != null:
		_window_size = Vector2(window.size)
		window_rect.size = _window_size


## The window shows at least this much above and below the feet (pixels);
## 0 = the usual size.
func make_room(above: float, below: float) -> void:
	if _window == null:
		return
	_more_room = Vector2(maxf(above - _feet_in_window.y, 0.0),
		maxf(below - (_window_size.y - _feet_in_window.y), 0.0)).ceil()
	window_rect.size = _window_size + Vector2(0.0, _more_room.x + _more_room.y)


## Moves window and camera to `focus` (the feet, desktop pixels). The camera
## stays at the middle height of the monitor. `delta` < 0 jumps there.
func aim_camera(focus: Vector2, delta: float = -1.0) -> void:
	if _window != null:
		_move_window(focus)
	var screen: Rect2 = layout.screen_at(focus)
	var goal: Vector2 = _plane_point(Vector2(focus.x, screen.get_center().y))
	# Same view on every monitor: `_fov` spans its height.
	var distance: float = screen.size.y / (2.0 * _pixels_per_meter * tan(deg_to_rad(_fov) * 0.5))
	var to := Vector3(goal.x, goal.y, distance)
	var at: Vector3 = to
	if delta >= 0.0:
		at = camera.position.lerp(to, 1.0 - exp(-CAMERA_FOLLOW * delta))
		if at.distance_squared_to(to) < 0.000001:
			at = to
	camera.position = at
	var near: float = 0.05
	var scale: float = near / at.z
	var height: float = window_rect.size.y / _pixels_per_meter
	var center: Vector2 = _plane_point(window_rect.get_center())
	camera.set_frustum(height * scale, (center - Vector2(at.x, at.y)) * scale, near, at.z * 4.0)


func _move_window(focus: Vector2) -> void:
	window_rect.position = focus - _feet_in_window - Vector2(0.0, _more_room.x)
	var at: Vector2i = Vector2i(window_rect.position.round()) + desktop_origin()
	if _window.position != at:
		_window.position = at
	# Windows resizes it on a monitor with another scale; it must not change.
	var size := Vector2i(window_rect.size)
	if _window.size != size:
		_window.size = size


## Origin of the daemon's desktop coordinates in Godot's screen coordinates.
## Godot counts from the top-left corner of all monitors together, Win32 from
## the primary monitor. They differ as soon as a monitor sits left of or above
## the primary one.
static func desktop_origin() -> Vector2i:
	if OS.get_name() != "Windows":
		return Vector2i.ZERO
	return DisplayServer.screen_get_position(DisplayServer.get_primary_screen())


## Mouse position the daemon reports where windows cannot see it (Wayland);
## INF = not reported.
static var streamed_mouse := Vector2.INF


## Mouse position in desktop pixels.
static func mouse_px() -> Vector2:
	if streamed_mouse.is_finite():
		return streamed_mouse
	return Vector2(DisplayServer.mouse_get_position() - desktop_origin())


## Desktop pixel -> overlay-local pixel.
func to_local_px(screen: Vector2) -> Vector2:
	return screen - window_rect.position


## Part of the window on the monitor at `at` (desktop pixels), overlay-local.
func visible_area(at: Vector2) -> Rect2:
	var area: Rect2 = window_rect.intersection(layout.screen_at(at))
	return Rect2(to_local_px(area.position), area.size)


## Overlay-local pixel -> desktop pixel.
func to_screen_px(local_px: Vector2) -> Vector2:
	return local_px + window_rect.position


## Desktop pixel -> point on the avatar plane.
func _plane_point(screen: Vector2) -> Vector2:
	var from_center: Vector2 = screen - Rect2(overlay_rect).get_center()
	return Vector2(from_center.x, -from_center.y) / _pixels_per_meter


## Desktop pixel -> world point on the plane z = `plane_z`.
func screen_to_world(screen: Vector2, plane_z: float = 0.0) -> Vector3:
	var on_plane: Vector2 = _plane_point(screen)
	var eye: Vector3 = camera.position
	return eye.lerp(Vector3(on_plane.x, on_plane.y, 0.0), (eye.z - plane_z) / eye.z)


## World point -> overlay-local pixel.
func world_to_local(world: Vector3) -> Vector2:
	return to_local_px(world_to_screen(world))


## World -> overlay-local pixels (y down) for everything about as deep as
## `plane_z`.
func to_local_near(plane_z: float) -> Transform3D:
	var eye: Vector3 = camera.position
	var nearer: float = eye.z / maxf(eye.z - plane_z, 0.001)
	var scale: float = nearer * _pixels_per_meter
	var origin: Vector2 = Rect2(overlay_rect).get_center() - window_rect.position \
			+ Vector2(eye.x, -eye.y) * (1.0 - nearer) * _pixels_per_meter
	return Transform3D(Basis.from_scale(Vector3(scale, -scale, 1.0)), Vector3(origin.x, origin.y, 0.0))


## World point -> desktop pixel.
func world_to_screen(world: Vector3) -> Vector2:
	var eye: Vector3 = camera.position
	var on_plane: Vector3 = eye + (world - eye) * (eye.z / maxf(eye.z - world.z, 0.001))
	return Vector2(on_plane.x, -on_plane.y) * _pixels_per_meter + Rect2(overlay_rect).get_center()


## Pixels per world meter on the avatar plane.
func pixels_per_meter() -> float:
	return _pixels_per_meter


static func rect_from_dict(d: Dictionary) -> Rect2i:
	return Rect2i(int(d.get("x", 0)), int(d.get("y", 0)), int(d.get("width", 0)), int(d.get("height", 0)))


static func point_from_dict(d: Dictionary) -> Vector2:
	return Vector2(float(d.get("x", 0)), float(d.get("y", 0)))


static func rect_to_dict(r: Rect2i) -> Dictionary:
	return {"x": r.position.x, "y": r.position.y, "width": r.size.x, "height": r.size.y}


static func point_to_dict(p: Vector2) -> Dictionary:
	return {"x": roundi(p.x), "y": roundi(p.y)}
