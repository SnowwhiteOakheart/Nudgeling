class_name ClickMask
extends RefCounted
## A coarse picture of what the avatar covers in the stage window: one bit per
## cell. Rows are whole 64-bit words in the order `BitMap` uses, so it can be
## widened and outlined by Godot.

const CELL := 8.0

var columns: int
var rows: int
var bits := PackedInt64Array()

var _words: int


func _init(size: Vector2) -> void:
	_words = ceili(size.x / CELL / 64.0)
	columns = _words * 64
	rows = ceili(size.y / CELL)
	bits.resize(_words * rows)


func is_empty() -> bool:
	return bits.count(0) == bits.size()


func fits(other: ClickMask) -> bool:
	return other != null and columns == other.columns and rows == other.rows


func has_point(at: Vector2) -> bool:
	var x: int = floori(at.x / CELL)
	var y: int = floori(at.y / CELL)
	if x < 0 or y < 0 or x >= columns or y >= rows:
		return false
	return (bits[y * _words + x / 64] >> (x % 64)) & 1 == 1


func duplicate() -> ClickMask:
	var copy := ClickMask.new(Vector2(columns, rows) * CELL)
	copy.bits = bits.duplicate()
	return copy


func add(other: ClickMask) -> void:
	for i: int in bits.size():
		bits[i] |= other.bits[i]


## Is everything of `other` in here?
func covers(other: ClickMask) -> bool:
	for i: int in bits.size():
		if other.bits[i] & ~bits[i] != 0:
			return false
	return true


func add_rect(rect: Rect2) -> void:
	var from: int = maxi(floori(rect.position.y / CELL), 0)
	for y: int in range(from, mini(ceili(rect.end.y / CELL), rows)):
		_add_span(y, rect.position.x, rect.end.x)


## Every cell that the convex hull of `points` touches.
func add_hull(points: PackedVector2Array) -> void:
	var hull: PackedVector2Array = Geometry2D.convex_hull(points)
	if hull.size() < 2:
		return
	var top: float = INF
	var bottom: float = -INF
	for p: Vector2 in hull:
		top = minf(top, p.y)
		bottom = maxf(bottom, p.y)
	var first: int = clampi(floori(top / CELL), 0, rows - 1)
	var last: int = clampi(floori(bottom / CELL), 0, rows - 1)
	if bottom < 0.0 or top >= rows * CELL:
		return
	var left := PackedFloat32Array()
	var right := PackedFloat32Array()
	left.resize(last - first + 1)
	right.resize(last - first + 1)
	left.fill(INF)
	right.fill(-INF)
	for i: int in hull.size():
		var a: Vector2 = hull[i]
		var b: Vector2 = hull[(i + 1) % hull.size()]
		if a.y > b.y:
			var c: Vector2 = a
			a = b
			b = c
		var slope: float = (b.x - a.x) / (b.y - a.y) if b.y - a.y > 0.001 else 0.0
		for y: int in range(maxi(floori(a.y / CELL), first), mini(floori(b.y / CELL), last) + 1):
			var x1: float = a.x + (maxf(y * CELL, a.y) - a.y) * slope
			var x2: float = a.x + (minf((y + 1) * CELL, b.y) - a.y) * slope
			if slope == 0.0:
				x2 = b.x
			left[y - first] = minf(left[y - first], minf(x1, x2))
			right[y - first] = maxf(right[y - first], maxf(x1, x2))
	for y: int in left.size():
		if left[y] <= right[y]:
			_add_span(first + y, left[y], right[y])


func _add_span(y: int, from_px: float, to_px: float) -> void:
	var from: int = maxi(floori(from_px / CELL), 0)
	var to: int = mini(floori(to_px / CELL), columns - 1)
	if to < from:
		return
	for word: int in range(from / 64, to / 64 + 1):
		var start: int = maxi(from - word * 64, 0)
		var count: int = mini(to - word * 64, 63) - start + 1
		bits[y * _words + word] |= -1 if count == 64 else ((1 << count) - 1) << start


## The same with `cells` more on every side.
func grown(cells: int) -> ClickMask:
	var map: BitMap = _bit_map()
	map.grow_mask(cells, Rect2i(0, 0, columns, rows))
	var wider := ClickMask.new(Vector2(columns, rows) * CELL)
	wider.bits = ((map.get("data") as Dictionary)["data"] as PackedByteArray).to_int64_array()
	return wider


## Outlines of all separate parts in pixels; holes are filled.
func outlines() -> Array[PackedVector2Array]:
	var parts: Array[PackedVector2Array] = []
	for part: PackedVector2Array in _bit_map().opaque_to_polygons(Rect2i(0, 0, columns, rows), 0.7):
		parts.append(Transform2D(0.0, Vector2.ONE * CELL, 0.0, Vector2.ZERO) * part)
	return parts


func _bit_map() -> BitMap:
	var map := BitMap.new()
	map.set("data", {"size": Vector2i(columns, rows), "data": bits.to_byte_array()})
	return map
