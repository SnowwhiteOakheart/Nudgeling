class_name IpcClient
extends Node
## WebSocket link to the Rust daemon (protocol: daemon/crates/nudgeling-protocol).
##
## Every message is a JSON object with a snake_case "type" field.
## Reconnects automatically with exponential backoff.
##
## IMPORTANT: Godot's JSON parser returns every number as float. All integer
## fields sent back to the daemon (ids, pixels) MUST be cast with int(),
## otherwise serde rejects "1234.0" for u64 fields.

signal connected
signal disconnected
signal message_received(type: String, msg: Dictionary)

const PROTOCOL_VERSION := 2
const MIN_BACKOFF := 0.5
const MAX_BACKOFF := 5.0

@export var url: String = "ws://127.0.0.1:47800"

## Returns the Dictionary sent as "hello" after connecting.
var hello_provider: Callable = func() -> Dictionary: return {}

var _peer: WebSocketPeer = WebSocketPeer.new()
var _was_open: bool = false
var _handshake_done: bool = false
var _backoff: float = MIN_BACKOFF
var _retry_in: float = 0.0


func _ready() -> void:
	# In the first frame: the scene's root still sets `url`.
	_retry_in = 0.001


func is_ready() -> bool:
	return _handshake_done and _peer.get_ready_state() == WebSocketPeer.STATE_OPEN


## Sends a message. `fields` must already contain int() casts for integers.
func send(type: String, fields: Dictionary = {}) -> void:
	if _peer.get_ready_state() != WebSocketPeer.STATE_OPEN:
		return
	var payload: Dictionary = fields.duplicate()
	payload["type"] = type
	var err: Error = _peer.send_text(JSON.stringify(payload))
	if err != OK:
		# A send can race with the daemon closing the socket; that is a
		# normal disconnect (handled in _process), not worth a warning.
		_peer.poll()
		if _peer.get_ready_state() == WebSocketPeer.STATE_OPEN:
			push_warning("IPC send failed: %s" % error_string(err))


## Introduces the stage; again whenever the monitors changed.
func send_hello() -> void:
	var hello: Dictionary = hello_provider.call()
	hello["protocol_version"] = PROTOCOL_VERSION
	hello["token"] = _read_token()
	send("hello", hello)


## Secret of the running daemon; proves that this stage belongs to the user.
func _read_token() -> String:
	return FileAccess.get_file_as_string(token_file(url)).strip_edges()


## The daemon writes it there (daemon/crates/nudgeling-daemon/src/session_token.rs).
static func token_file(daemon_url: String) -> String:
	return data_dir().path_join("session-%d.token" % daemon_url.get_slice(":", 2).to_int())


## The daemon's data directory (daemon/crates/nudgeling-daemon/src/paths.rs).
static func data_dir() -> String:
	var home: String = OS.get_environment("HOME")
	match OS.get_name():
		"Windows":
			return OS.get_environment("LOCALAPPDATA").path_join("Nudgeling")
		"macOS":
			return home.path_join("Library/Application Support/Nudgeling")
	var data: String = OS.get_environment("XDG_DATA_HOME")
	return (data if not data.is_empty() else home.path_join(".local/share")).path_join("nudgeling")


func _connect() -> void:
	_peer = WebSocketPeer.new()
	_handshake_done = false
	var err: Error = _peer.connect_to_url(url)
	if err != OK:
		_schedule_retry()


func _schedule_retry() -> void:
	_retry_in = _backoff
	_backoff = minf(_backoff * 2.0, MAX_BACKOFF)


func _process(delta: float) -> void:
	if _retry_in > 0.0:
		_retry_in -= delta
		if _retry_in <= 0.0:
			_connect()
		return

	_peer.poll()
	match _peer.get_ready_state():
		WebSocketPeer.STATE_OPEN:
			if not _was_open:
				_was_open = true
				_backoff = MIN_BACKOFF
				send_hello()
			while _peer.get_available_packet_count() > 0:
				_handle_packet(_peer.get_packet().get_string_from_utf8())
		WebSocketPeer.STATE_CLOSED:
			if _was_open:
				_was_open = false
				_handshake_done = false
				disconnected.emit()
			_schedule_retry()
		_:
			pass


func _handle_packet(text: String) -> void:
	var parsed: Variant = JSON.parse_string(text)
	if typeof(parsed) != TYPE_DICTIONARY:
		push_warning("IPC: ignoring non-object message")
		return
	var msg: Dictionary = parsed
	var type: String = str(msg.get("type", ""))
	if type == "hello":
		var version: int = int(msg.get("protocol_version", -1))
		if version != PROTOCOL_VERSION:
			push_error("IPC protocol mismatch: daemon %d, stage %d" % [version, PROTOCOL_VERSION])
			_peer.close(4000, "protocol mismatch")
			return
		_handshake_done = true
		connected.emit()
		return
	message_received.emit(type, msg)


func _exit_tree() -> void:
	if _peer.get_ready_state() == WebSocketPeer.STATE_OPEN:
		_peer.close(1000, "stage shutdown")
