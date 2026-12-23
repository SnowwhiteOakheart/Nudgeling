class_name TicTacToe
extends RefCounted
## A game of tic-tac-toe against the user. The avatar sees what is in front of
## it, but not further, and sometimes overlooks even that: it can be beaten.

enum { NOBODY, USER, AVATAR }
enum Result { OPEN, USER_WON, AVATAR_WON, DRAW }

const LINES: Array[Vector3i] = [
	Vector3i(0, 1, 2), Vector3i(3, 4, 5), Vector3i(6, 7, 8), Vector3i(0, 3, 6),
	Vector3i(1, 4, 7), Vector3i(2, 5, 8), Vector3i(0, 4, 8), Vector3i(2, 4, 6),
]
## How often it overlooks that the user is about to win.
const OVERLOOKS := 0.2

## Owner of each field, row by row.
var fields: Array[int] = [0, 0, 0, 0, 0, 0, 0, 0, 0]


func result() -> Result:
	for line: Vector3i in LINES:
		var owner: int = fields[line.x]
		if owner != NOBODY and owner == fields[line.y] and owner == fields[line.z]:
			return Result.USER_WON if owner == USER else Result.AVATAR_WON
	return Result.OPEN if fields.has(NOBODY) else Result.DRAW


## Puts the sign of `who` on `field`; false if that is not possible.
func put(field: int, who: int) -> bool:
	if result() != Result.OPEN or fields[field] != NOBODY:
		return false
	fields[field] = who
	return true


## Where the avatar wants to go. `luck` 0..1 decides whether it pays attention.
func choose(luck: float) -> int:
	var win: int = _third(AVATAR)
	if win >= 0:
		return win
	var threat: int = _third(USER)
	if threat >= 0 and luck >= OVERLOOKS:
		return threat
	var free: Array = range(9).filter(func(i: int) -> bool: return fields[i] == NOBODY and i != threat)
	if free.is_empty():
		return threat
	return 4 if free.has(4) and luck >= 0.5 else free.pick_random()


## The free field that completes a line of `who`, or -1.
func _third(who: int) -> int:
	for line: Vector3i in LINES:
		var three: Array[int] = [line.x, line.y, line.z]
		var own: Array = three.filter(func(i: int) -> bool: return fields[i] == who)
		var free: Array = three.filter(func(i: int) -> bool: return fields[i] == NOBODY)
		if own.size() == 2 and free.size() == 1:
			return free[0]
	return -1
