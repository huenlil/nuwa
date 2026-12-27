extends Node2D
## MVP client: reads a batched snapshot exported by nuwa-core and draws it.
## Fact layer (tiles/pawns/stock) vs interpretation layer (events) are separate.
const TILE := 22
const COLORS := {
	0: Color(0.16, 0.23, 0.16),  # grass
	1: Color(0.10, 0.35, 0.14),  # tree
	2: Color(0.45, 0.42, 0.40),  # wall
	3: Color(0.25, 0.30, 0.55),  # bed
	4: Color(0.55, 0.35, 0.12),  # workbench
	5: Color(0.50, 0.45, 0.20),  # stockpile
}
var snap: Dictionary = {}
var locale: Dictionary = {}
var fallback: Dictionary = {}
func tr_key(key: String) -> String:
	return str(locale.get(key, fallback.get(key, key)))

func _ready() -> void:
	var lang := OS.get_locale()
	var lf := FileAccess.open("res://locales/%s.json" % lang, FileAccess.READ)
	if lf: locale = JSON.parse_string(lf.get_as_text())
	var ff := FileAccess.open("res://locales/en.json", FileAccess.READ)
	if ff: fallback = JSON.parse_string(ff.get_as_text())
	var f := FileAccess.open("res://snapshot.json", FileAccess.READ)
	if f:
		snap = JSON.parse_string(f.get_as_text())
	queue_redraw()
	_ready_live()

func _draw() -> void:
	if snap.is_empty():
		draw_string(ThemeDB.fallback_font, Vector2(40, 60),
			tr_key("ui.missing_snapshot"),
			HORIZONTAL_ALIGNMENT_LEFT, -1, 18, Color.WHITE)
		return
	var w := int(snap.w)
	var tiles: Array = snap.tiles
	for i in tiles.size():
		var x := i % w
		var y := i / w
		draw_rect(Rect2(x * TILE, y * TILE, TILE - 1, TILE - 1), COLORS.get(int(tiles[i]), Color.MAGENTA))
	for p in snap.pawns:
		var c := Vector2((float(p.x) + 0.5) * TILE, (float(p.y) + 0.5) * TILE)
		draw_circle(c, 8, Color(0.95, 0.85, 0.60) if p.alive else Color(0.4, 0.4, 0.4))
		draw_string(ThemeDB.fallback_font, c + Vector2(-14, -12), str(p.name),
			HORIZONTAL_ALIGNMENT_LEFT, -1, 13, Color.WHITE)
	# HUD: stock + pawn needs + recent events
	var hud_x := w * TILE + 24
	var lines := [tr_key("ui.hud.tick").format({"tick": int(snap.tick)}), ""]
	for k in snap.stock.keys():
		lines.append("%s: %d" % [k, int(snap.stock[k])])
	lines.append("")
	for p in snap.pawns:
		lines.append(tr_key("ui.hud.needs").format({"name": p.name, "hunger": int(p.hunger), "sleep": int(p.sleep), "mood": int(p.mood)}))
		lines.append("  " + tr_key("ui.hud.job").format({"job": str(p.job)}))
	lines.append("")
	lines.append(tr_key("ui.hud.events"))
	for e in snap.events:
		lines.append("  " + str(e))
	for i in lines.size():
		draw_string(ThemeDB.fallback_font, Vector2(hud_x, 36 + i * 20), lines[i],
			HORIZONTAL_ALIGNMENT_LEFT, -1, 15, Color(0.9, 0.9, 0.9))

func _process(_delta: float) -> void:
	peer.poll()
	if peer.get_status() == StreamPeerTCP.STATUS_CONNECTED:
		var n := peer.get_available_bytes()
		if n > 0:
			buf += peer.get_utf8_string(n)
			var lines := buf.split("\n")
			buf = lines[lines.size() - 1]
			for i in lines.size() - 1:
				if lines[i].strip_edges() != "":
					var v = JSON.parse_string(lines[i])
					if v is Dictionary and v.get("type") == "snapshot":
						snap = v
						queue_redraw()
	if OS.has_feature("editor"):
		pass
	if "--screenshot" in OS.get_cmdline_user_args():
		await RenderingServer.frame_post_draw
		get_viewport().get_texture().get_image().save_png("res://screenshot.png")
		get_tree().quit()

# --- live connection to nuwa-core (JSON lines, spec 04A) ---
var peer := StreamPeerTCP.new()
var buf := ""
var selected := 0

func connect_live() -> void:
	peer.connect_to_host("127.0.0.1", 7777)

func _ready_live() -> void:
	connect_live()
	var actions := ["core:chop", "core:gather", "core:eat", "core:sleep", "example.survival_workshop:purify_water"]
	for i in actions.size():
		var b := Button.new()
		b.text = actions[i]
		b.position = Vector2(724, 560 + i * 36)
		b.pressed.connect(func() -> void: send_intent(actions[i]))
		add_child(b)
	for i in [0, 1, 3, 6]:
		var b := Button.new()
		b.text = "⏸" if i == 0 else "%dx" % i
		b.position = Vector2(724 + [0,1,3,6].find(i) * 56, 520)
		b.pressed.connect(func() -> void: send_speed(i))
		add_child(b)

func send_intent(action_id: String) -> void:
	if peer.get_status() == StreamPeerTCP.STATUS_CONNECTED:
		peer.put_data((JSON.stringify({"type": "intent", "pawn_id": selected, "action_id": action_id}) + "\n").to_utf8_buffer())

func send_speed(v: int) -> void:
	if peer.get_status() == StreamPeerTCP.STATUS_CONNECTED:
		peer.put_data((JSON.stringify({"type": "speed", "value": v}) + "\n").to_utf8_buffer())

func _unhandled_input(event: InputEvent) -> void:
	if event is InputEventMouseButton and event.pressed and event.button_index == MOUSE_BUTTON_LEFT:
		var gx := int(event.position.x / TILE)
		var gy := int(event.position.y / TILE)
		for p in snap.get("pawns", []):
			if int(p.x) == gx and int(p.y) == gy:
				selected = int(p.id)
				queue_redraw()
