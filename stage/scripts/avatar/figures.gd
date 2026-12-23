class_name Figures
## The models the user can choose from: `.vrm` files in the data directory
## (`avatars/`, read as they are), those that came with the packaged program and
## those imported into the project.

const PROJECT_DIR := "res://avatars"
## godot-vrm's extensions for VRM 1.0, the most important one last: each is
## registered in front of the others.
const EXTENSIONS: PackedStringArray = [
	"res://addons/vrm/1.0/VRMC_materials_mtoon.gd",
	"res://addons/vrm/1.0/VRMC_materials_hdr_emissiveMultiplier.gd",
	"res://addons/vrm/1.0/VRMC_springBone.gd",
	"res://addons/vrm/1.0/VRMC_node_constraint.gd",
	"res://addons/vrm/1.0/VRMC_vrm.gd",
	"res://addons/vrm/vrm_extension.gd",
]
## What `import_vrm.gd` sets: the whole model for one camera.
const STATE := {
	&"vrm/head_hiding_method": 0,
	&"vrm/first_person_layers": 2,
	&"vrm/third_person_layers": 4,
}
## EditorSceneFormatImporter.IMPORT_USE_NAMED_SKIN_BINDS, which only the editor knows.
const NAMED_SKIN_BINDS := 16


## Named by the daemon if it does not use the usual data directory.
static var own_dir_override: String = ""


## Where the user puts own models.
static func own_dir() -> String:
	return own_dir_override if own_dir_override != "" else IpcClient.data_dir().path_join("avatars")


## Models of the packaged program: beside its executable.
static func bundled_dir() -> String:
	return OS.get_executable_path().get_base_dir().path_join("avatars")


## Model to start with if the user has not chosen one, "" if none came along.
static func bundled(dir: String = bundled_dir()) -> String:
	if not DirAccess.dir_exists_absolute(dir):
		return ""
	for file: String in DirAccess.get_files_at(dir):
		if file.get_extension().to_lower() == "vrm":
			return file
	return ""


## File names, sorted.
static func available(own: String = own_dir()) -> PackedStringArray:
	var names: Dictionary[String, bool] = {}
	for dir: String in [own, bundled_dir(), PROJECT_DIR]:
		if not DirAccess.dir_exists_absolute(dir):
			continue
		for file: String in DirAccess.get_files_at(dir):
			if file.get_extension().to_lower() == "vrm" and find(file, own) != "":
				names[file] = true
	var sorted: Array[String] = names.keys()
	sorted.sort_custom(func(a: String, b: String) -> bool: return a.naturalnocasecmp_to(b) < 0)
	return PackedStringArray(sorted)


## Path of the model called `file`, "" if there is none.
static func find(file: String, own: String = own_dir()) -> String:
	if file != file.get_file() or not file.is_valid_filename():
		return ""
	for dir: String in [own, bundled_dir()]:
		if FileAccess.file_exists(dir.path_join(file)):
			return dir.path_join(file)
	var imported: String = PROJECT_DIR.path_join(file)
	return imported if ResourceLoader.exists(imported) else ""


## "mira_falk.vrm" -> "Mira Falk".
static func title(file: String) -> String:
	return file.get_basename().capitalize()


## The model at `path`, or null if it cannot be read.
static func open(path: String) -> Node3D:
	if path.begins_with("res://"):
		var packed: PackedScene = load(path) as PackedScene if ResourceLoader.exists(path) else null
		return packed.instantiate() as Node3D if packed != null else null
	var extensions: Array[GLTFDocumentExtension] = []
	for script: String in EXTENSIONS:
		var extension: GLTFDocumentExtension = load(script).new()
		# First: they need the nodes before Godot turns them into plain meshes.
		GLTFDocument.register_gltf_document_extension(extension, true)
		extensions.append(extension)
	var document := GLTFDocument.new()
	var state := GLTFState.new()
	for key: StringName in STATE:
		state.set_additional_data(key, STATE[key])
	state.handle_binary_image = GLTFState.HANDLE_BINARY_EMBED_AS_UNCOMPRESSED
	var model: Node3D = null
	if document.append_from_file(path, state, NAMED_SKIN_BINDS) == OK:
		model = document.generate_scene(state) as Node3D
	for extension: GLTFDocumentExtension in extensions:
		GLTFDocument.unregister_gltf_document_extension(extension)
	return _as_imported(model) if model != null else null


## An import stores the scene and loads it again. Without that the hair sticks
## out: godot-vrm's spring bones do not start afresh.
static func _as_imported(model: Node3D) -> Node3D:
	var packed := PackedScene.new()
	var stored: bool = packed.pack(model) == OK
	if not stored:
		return model
	model.free()
	return packed.instantiate() as Node3D
