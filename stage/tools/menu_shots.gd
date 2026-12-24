extends SceneTree
## Pictures of every page of the menu and of the speech bubble, for a look at
## the design. Draws into a texture; its own window stays outside the screen:
##   godot --path stage --position -9000,-9000 --resolution 64x64 --script res://tools/menu_shots.gd -- --out=C:/path [--scale=1.25] [--language=en]

const SIZE := Vector2i(560, 760)


func _initialize() -> void:
	var out: String = ""
	var scale: float = 1.0
	for arg: String in OS.get_cmdline_user_args():
		if arg.begins_with("--out="):
			out = arg.trim_prefix("--out=")
		elif arg.begins_with("--language="):
			UiText.language = arg.trim_prefix("--language=")
		elif arg.begins_with("--scale="):
			scale = arg.trim_prefix("--scale=").to_float()
	if out == "":
		printerr("missing --out=<folder>")
		quit(1)
		return
	DirAccess.make_dir_recursive_absolute(out)
	var view := SubViewport.new()
	view.size = Vector2i(Vector2(SIZE) * scale)
	view.render_target_update_mode = SubViewport.UPDATE_ALWAYS
	root.add_child(view)
	var desk := ColorRect.new()
	desk.color = Color("5b7a94")
	desk.size = view.size
	view.add_child(desk)
	var menu := StageMenu.new()
	menu.position = Vector2(20.0, 20.0)
	view.add_child(menu)
	await process_frame
	# It would close itself without a pointer above it.
	menu.set_process(false)
	menu._scale = scale
	menu._build()
	menu.show_settings({
		"microphone": true, "barge_in": true, "remembers_talks": true, "volume": 80, "figure_size": 100,
		"blossom": true, "blossom_color": "white", "quiet_hours": {"from": 1320, "to": 480}, "figure_language": "en",
	})
	menu.show_bond({"title": "good friends" if UiText.language == "en" else "gute Freunde", "days": 12, "progress": 0.6})
	menu.show_voice({"state": "ready", "can_listen": true})
	menu.show_mood("cheerful")
	menu.offer_dances(true)
	menu.visible = true
	menu._list_figures(["mira_falk.vrm", "seed_san.vrm", "thorin_eisenbart.vrm"], "seed_san.vrm")
	menu.show_memories([
		{"id": 1, "text": "Trinkt am liebsten Tee."},
		{"id": 2, "text": "Hat eine Monstera, die viel Licht braucht, und einen Bruder namens Max."},
	])
	menu._figure_name.text = "Seed San"
	menu._game.fields.assign([1, 0, 2, 0, 1, 0, 0, 0, 2])
	for page: String in menu._pages:
		menu._go(page)
		menu._figure_name.text = "Seed San"
		await _settle(menu, scale)
		await _shoot(view, out.path_join("menu_%s.png" % page))
	menu.show_voice({"state": "failed"})
	menu._go("voice")
	await _settle(menu, scale)
	await _shoot(view, out.path_join("menu_voice_failed.png"))
	menu.set_online(false)
	await _settle(menu, scale)
	await _shoot(view, out.path_join("menu_offline.png"))
	menu.visible = false
	var bubble := SpeechBubble.new()
	bubble.position = Vector2(20.0, 20.0)
	view.add_child(bubble)
	bubble._dress(scale)
	bubble.ask(1, "Darf ich mir das Fenster „Urlaubsplanung“ einmal ansehen?", 60_000)
	bubble._process(1.0)
	await process_frame
	bubble.reset_size()
	await _shoot(view, out.path_join("bubble.png"))
	quit()


## Without an avatar nobody sizes the page.
func _settle(menu: StageMenu, scale: float) -> void:
	for i: int in 3:
		await process_frame
		var page: Control = menu._pages[menu._page]
		menu._scroll.custom_minimum_size.y = StageMenu.page_height(page.get_combined_minimum_size().y, INF, scale)
		menu.reset_size()
	await create_timer(StageMenu.SURE_S / 10.0).timeout


func _shoot(view: SubViewport, path: String) -> void:
	await process_frame
	await RenderingServer.frame_post_draw
	if view.get_texture().get_image().save_png(path) != OK:
		printerr("cannot write ", path)
