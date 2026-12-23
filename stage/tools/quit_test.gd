extends SceneTree
## Connects to a running daemon and presses "Nudgeling beenden" in the menu.
## Exit code 0 if the daemon ends the connection, 1 otherwise.
## godot --headless --path stage --script res://tools/quit_test.gd -- --port=47990

const PATIENCE_S := 15.0


func _initialize() -> void:
	var stage: Node = (load("res://scenes/MainStage.tscn") as PackedScene).instantiate()
	root.add_child(stage)
	await process_frame
	await process_frame
	var ipc: IpcClient = stage.get("ipc")
	var menu: StageMenu = stage.get("menu")
	create_timer(PATIENCE_S).timeout.connect(func() -> void: quit(1))
	while not ipc.is_ready():
		await process_frame
	# Not the stage's own way out, which would also hide a daemon that stays.
	menu.quit_wanted.disconnect(Callable(stage, "_quit"))
	ipc.disconnected.connect(func() -> void: quit(0))
	menu.quit_wanted.connect(func() -> void: ipc.send("quit_requested"))
	menu._on_quit()
