class_name StageSpace
extends RefCounted
## Converts between physical desktop pixels (daemon coordinates) and the 3D
## world of the stage. The avatar lives on the plane z = 0; the camera looks
## down -Z. One overlay window covers one monitor.

var camera: Camera3D
## Overlay window rect in physical desktop pixels.
var overlay_rect: Rect2i
## Desktop "floor" (top edge of the taskbar) in desktop pixels.
var floor_y: int


func _init(p_camera: Camera3D, p_overlay_rect: Rect2i, p_floor_y: int) -> void:
	camera = p_camera
	overlay_rect = p_overlay_rect
	floor_y = p_floor_y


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


## Desktop pixel -> world point on the plane z = `plane_z`.
func screen_to_world(screen: Vector2, plane_z: float = 0.0) -> Vector3:
	var depth: float = camera.global_position.z - plane_z
	return camera.project_position(to_local_px(screen), depth)


## World point -> desktop pixel.
func world_to_screen(world: Vector3) -> Vector2:
	return to_screen_px(camera.unproject_position(world))


## Pixels per world meter on the avatar plane.
func pixels_per_meter() -> float:
	var a: Vector2 = camera.unproject_position(Vector3.ZERO)
	var b: Vector2 = camera.unproject_position(Vector3(1.0, 0.0, 0.0))
	return maxf(a.distance_to(b), 0.001)


static func rect_from_dict(d: Dictionary) -> Rect2i:
	return Rect2i(int(d.get("x", 0)), int(d.get("y", 0)), int(d.get("width", 0)), int(d.get("height", 0)))


static func point_from_dict(d: Dictionary) -> Vector2:
	return Vector2(float(d.get("x", 0)), float(d.get("y", 0)))


static func rect_to_dict(r: Rect2i) -> Dictionary:
	return {"x": r.position.x, "y": r.position.y, "width": r.size.x, "height": r.size.y}


static func point_to_dict(p: Vector2) -> Dictionary:
	return {"x": roundi(p.x), "y": roundi(p.y)}
