class_name StageSpace
extends RefCounted
## Converts between physical desktop pixels (daemon coordinates) and the 3D
## world of the stage. The avatar lives on the plane z = 0; the camera looks
## down -Z. One overlay window covers all monitors the avatar can use.
##
## On the avatar plane a pixel always belongs to the same world point, no
## matter where the camera is: when it follows the avatar sideways, its
## frustum is shifted the other way. So the avatar is seen from the front on
## every monitor instead of being distorted at the edges of a wide desktop.

## How quickly the camera follows the avatar (1/s).
const CAMERA_FOLLOW := 6.0

var camera: Camera3D
## Overlay window rect in physical desktop pixels.
var overlay_rect: Rect2i
var layout: DesktopLayout

var _pixels_per_meter: float
var _fov: float


func _init(p_camera: Camera3D, pixels_per_meter: float, fov: float) -> void:
	camera = p_camera
	_pixels_per_meter = pixels_per_meter
	_fov = fov


## Uses a new monitor layout; `p_overlay_rect` is what the window covers.
func set_layout(p_layout: DesktopLayout, p_overlay_rect: Rect2i) -> void:
	layout = p_layout
	overlay_rect = p_overlay_rect


## Moves the camera in front of `focus` (desktop pixels), at the middle height
## of its monitor. `delta` < 0 jumps there.
func aim_camera(focus: Vector2, delta: float = -1.0) -> void:
	var screen: Rect2 = layout.screen_at(focus)
	var goal: Vector2 = _plane_point(to_local_px(Vector2(focus.x, screen.get_center().y)))
	# Same view on every monitor: `_fov` spans its height.
	var distance: float = screen.size.y / (2.0 * _pixels_per_meter * tan(deg_to_rad(_fov) * 0.5))
	var to := Vector3(goal.x, goal.y, distance)
	var at: Vector3 = to
	if delta >= 0.0:
		at = camera.position.lerp(to, 1.0 - exp(-CAMERA_FOLLOW * delta))
		if at.distance_squared_to(to) < 0.000001:
			at = to
	if at == camera.position and camera.projection == Camera3D.PROJECTION_FRUSTUM:
		return
	camera.position = at
	var near: float = 0.05
	var scale: float = near / at.z
	var height: float = overlay_rect.size.y / _pixels_per_meter
	camera.set_frustum(height * scale, Vector2(-at.x, -at.y) * scale, near, at.z * 4.0)


## Origin of the daemon's desktop coordinates in Godot's screen coordinates.
## Godot counts from the top-left corner of all monitors together, Win32 from
## the primary monitor. They differ as soon as a monitor sits left of or above
## the primary one.
static func desktop_origin() -> Vector2i:
	if OS.get_name() != "Windows":
		return Vector2i.ZERO
	return DisplayServer.screen_get_position(DisplayServer.get_primary_screen())


## Mouse position in desktop pixels.
static func mouse_px() -> Vector2:
	return Vector2(DisplayServer.mouse_get_position() - desktop_origin())


## Desktop pixel -> overlay-local pixel.
func to_local_px(screen: Vector2) -> Vector2:
	return screen - Vector2(overlay_rect.position)


## Overlay-local pixel -> desktop pixel.
func to_screen_px(local_px: Vector2) -> Vector2:
	return local_px + Vector2(overlay_rect.position)


## Overlay-local pixel -> point on the avatar plane.
func _plane_point(local_px: Vector2) -> Vector2:
	var from_center: Vector2 = local_px - Vector2(overlay_rect.size) * 0.5
	return Vector2(from_center.x, -from_center.y) / _pixels_per_meter


## Desktop pixel -> world point on the plane z = `plane_z`.
func screen_to_world(screen: Vector2, plane_z: float = 0.0) -> Vector3:
	var on_plane: Vector2 = _plane_point(to_local_px(screen))
	var eye: Vector3 = camera.position
	return eye.lerp(Vector3(on_plane.x, on_plane.y, 0.0), (eye.z - plane_z) / eye.z)


## World point -> overlay-local pixel.
func world_to_local(world: Vector3) -> Vector2:
	var eye: Vector3 = camera.position
	var on_plane: Vector3 = eye + (world - eye) * (eye.z / maxf(eye.z - world.z, 0.001))
	return Vector2(on_plane.x, -on_plane.y) * _pixels_per_meter + Vector2(overlay_rect.size) * 0.5


## World point -> desktop pixel.
func world_to_screen(world: Vector3) -> Vector2:
	return to_screen_px(world_to_local(world))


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
