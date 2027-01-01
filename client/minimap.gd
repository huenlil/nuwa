class_name NuwaMinimap
extends Control
## Interactive minimap with a 24-hour sun/moon track on top.
## Emits jump_requested(world_tile) when clicked or dragged.

signal jump_requested(world_tile: Vector2)
signal zoom_requested(dir: float)

const ORBIT_H := 26.0
const TERRAIN_PALETTE := {
	0: Color(0.32, 0.42, 0.24),  # Grass
	1: Color(0.36, 0.29, 0.20),  # Dirt
	2: Color(0.62, 0.52, 0.40),  # Floor
	3: Color(0.42, 0.41, 0.38),  # Road
	4: Color(0.66, 0.59, 0.42),  # Sand
	5: Color(0.26, 0.48, 0.66),  # ShallowWater
	6: Color(0.10, 0.22, 0.38),  # DeepWater
	7: Color(0.90, 0.93, 0.96),  # Snow
	8: Color(0.45, 0.40, 0.36),  # Rock mountain (T-CORE-23)
}

var map_w := 100
var map_h := 100
var hour_of_day := 6.0
var phase_str := "dawn"
var pawns_arr: Array = []
var cam_world_rect := Rect2()
var tex: ImageTexture
var img: Image
var dragging := false
var ui_font: Font

func _ready() -> void:
	custom_minimum_size = Vector2(200, 200 + int(ORBIT_H))
	mouse_filter = Control.MOUSE_FILTER_STOP
	_ensure_image(100, 100)

func _ensure_image(w: int, h: int) -> void:
	if img != null and img.get_width() == w and img.get_height() == h:
		return
	map_w = w
	map_h = h
	img = Image.create(w, h, false, Image.FORMAT_RGBA8)
	img.fill(Color(0.32, 0.42, 0.24))
	tex = ImageTexture.create_from_image(img)

func update_from_snapshot(snap: Dictionary, view_rect_tiles: Rect2) -> void:
	cam_world_rect = view_rect_tiles
	if snap.is_empty():
		queue_redraw()
		return
	var w := int(snap.get("w", 100))
	var h := int(snap.get("h", 100))
	if w <= 0 or h <= 0:
		return
	_ensure_image(w, h)

	var t_v = snap.get("time", null)
	if t_v is Dictionary:
		hour_of_day = float(t_v.get("hour", 6.0))
		phase_str = str(t_v.get("phase", "day"))

	var has_terrain := snap.has("terrain") and (snap.get("terrain") is Array)
	var terrain: Array = snap.get("terrain", []) if has_terrain else snap.get("tiles", [])
	for y in range(h):
		var row := y * w
		for x in range(w):
			var idx := row + x
			var code := int(terrain[idx]) if idx < terrain.size() else 0
			var c: Color = TERRAIN_PALETTE.get(code if has_terrain else 0, TERRAIN_PALETTE[0])
			img.set_pixel(x, y, c)

	if snap.has("zones") and (snap.get("zones") is Array):
		for z in snap.get("zones"):
			if not (z is Dictionary): continue
			var zx := clampi(int(z.get("x", 0)), 0, w - 1)
			var zy := clampi(int(z.get("y", 0)), 0, h - 1)
			var zk := int(z.get("kind", 5))
			img.set_pixel(zx, zy, Color(0.86, 0.72, 0.24) if zk == 5 else Color(0.32, 0.78, 0.36))

	if snap.has("objects") and (snap.get("objects") is Array):
		for o in snap.get("objects"):
			if not (o is Dictionary): continue
			var ox := clampi(int(o.get("x", 0)), 0, w - 1)
			var oy := clampi(int(o.get("y", 0)), 0, h - 1)
			var ok := int(o.get("kind", 0))
			var oc := Color(0.14, 0.42, 0.16)
			match ok:
				1: # Tree species colours; big tree darkest
					if int(o.get("footprint", 1)) >= 2:
						oc = Color(0.07, 0.22, 0.09)
					elif str(o.get("species", "")) == "bamboo":
						oc = Color(0.44, 0.64, 0.29)
					elif str(o.get("species", "")) == "dead":
						oc = Color(0.54, 0.51, 0.47)
					elif str(o.get("species", "")) == "cedar":
						oc = Color(0.14, 0.31, 0.23)
					else:
						oc = Color(0.11, 0.30, 0.12)
				2: oc = Color(0.68, 0.62, 0.56)   # Wall
				6: oc = Color(0.28, 0.88, 0.94)   # Terminal
				17: oc = Color(0.62, 0.24, 0.30)  # BerryBush
				18: oc = Color(0.32, 0.78, 1.0)   # Well
				_: oc = Color(0.76, 0.58, 0.36)
			img.set_pixel(ox, oy, oc)

	if snap.has("resources") and (snap.get("resources") is Array):
		for r in snap.get("resources"):
			if not (r is Dictionary): continue
			var rx := clampi(int(floor(float(r.get("x", 0.0)))), 0, w - 1)
			var ry := clampi(int(floor(float(r.get("y", 0.0)))), 0, h - 1)
			var rk := str(r.get("kind", ""))
			img.set_pixel(rx, ry, Color(0.95, 0.95, 0.95) if rk == "stone" else Color(0.98, 0.62, 0.22))

	pawns_arr = snap.get("pawns", []) if snap.get("pawns") is Array else []
	tex.update(img)
	queue_redraw()

# Cheap per-tick update: pawn dots / viewport / clock only.
# The 100x100 texture rebuild (set_pixel x10k + GPU upload) is
# throttled by the caller to ~0.5Hz / count changes.
func update_dynamic(snap: Dictionary, view_rect_tiles: Rect2) -> void:
	cam_world_rect = view_rect_tiles
	var t_v = snap.get("time", null)
	if t_v is Dictionary:
		hour_of_day = float(t_v.get("hour", 6.0))
		phase_str = str(t_v.get("phase", "day"))
	pawns_arr = snap.get("pawns", []) if snap.get("pawns") is Array else []
	queue_redraw()

func _map_rect() -> Rect2:
	return Rect2(0.0, ORBIT_H + 2.0, size.x, maxf(10.0, size.y - ORBIT_H - 2.0))

func _draw() -> void:
	# 24-hour sun/moon track
	var orbit_bg := Rect2(0.0, 0.0, size.x, ORBIT_H)
	draw_rect(orbit_bg, Color(0.180, 0.161, 0.141, 0.95))
	draw_rect(orbit_bg, Color(0.353, 0.290, 0.227, 0.95), false, 1.0)
	var line_y := ORBIT_H * 0.62
	draw_line(Vector2(8.0, line_y), Vector2(size.x - 8.0, line_y), Color(0.55, 0.47, 0.38), 1.5)
	for tick_h in [6, 12, 18]:
		var tx := 8.0 + (size.x - 16.0) * (float(tick_h) / 24.0)
		draw_line(Vector2(tx, line_y - 3.0), Vector2(tx, line_y + 3.0), Color(0.75, 0.68, 0.58), 1.0)
	var h_norm := fposmod(hour_of_day, 24.0) / 24.0
	var marker_x := 8.0 + (size.x - 16.0) * h_norm
	var icon := "🌙"
	if hour_of_day >= 5.0 and hour_of_day < 8.0: icon = "🌅"
	elif hour_of_day >= 8.0 and hour_of_day < 17.0: icon = "☀️"
	elif hour_of_day >= 17.0 and hour_of_day < 20.0: icon = "🌇"
	var fnt: Font = ui_font if ui_font else ThemeDB.fallback_font
	draw_string(fnt, Vector2(marker_x - 8.0, ORBIT_H * 0.68), icon, HORIZONTAL_ALIGNMENT_LEFT, -1, 13, Color.WHITE)

	# Minimap texture
	var mr := _map_rect()
	if tex:
		draw_texture_rect(tex, mr, false)
	draw_rect(mr, Color(0.353, 0.290, 0.227, 0.95), false, 1.5)

	# Pawns
	for p in pawns_arr:
		if not (p is Dictionary): continue
		var px := mr.position.x + (float(p.get("x", 0)) + 0.5) / float(map_w) * mr.size.x
		var py := mr.position.y + (float(p.get("y", 0)) + 0.5) / float(map_h) * mr.size.y
		draw_circle(Vector2(px, py), clampf(mr.size.x / 110.0, 2.5, 4.5), Color(0.941, 0.910, 0.863))
		draw_circle(Vector2(px, py), clampf(mr.size.x / 150.0, 1.8, 3.4), Color(0.420, 0.557, 0.388))

	# Camera viewport rectangle
	if cam_world_rect.size.x > 0.0 and cam_world_rect.size.y > 0.0:
		var rx := mr.position.x + cam_world_rect.position.x / float(map_w) * mr.size.x
		var ry := mr.position.y + cam_world_rect.position.y / float(map_h) * mr.size.y
		var rw := cam_world_rect.size.x / float(map_w) * mr.size.x
		var rh := cam_world_rect.size.y / float(map_h) * mr.size.y
		var vr := Rect2(rx, ry, rw, rh).intersection(mr)
		if vr.size.x > 0.0 and vr.size.y > 0.0:
			draw_rect(vr, Color(0.784, 0.353, 0.267, 0.95), false, 1.5)

func _emit_jump(local_pos: Vector2) -> void:
	var mr := _map_rect()
	if mr.size.x <= 0.0 or mr.size.y <= 0.0:
		return
	var tx := clampf((local_pos.x - mr.position.x) / mr.size.x, 0.0, 1.0) * float(map_w)
	var ty := clampf((local_pos.y - mr.position.y) / mr.size.y, 0.0, 1.0) * float(map_h)
	jump_requested.emit(Vector2(tx, ty))

func _gui_input(event: InputEvent) -> void:
	if event is InputEventMouseButton and event.pressed and event.button_index in [MOUSE_BUTTON_WHEEL_UP, MOUSE_BUTTON_WHEEL_DOWN]:
		zoom_requested.emit(1.0 if event.button_index == MOUSE_BUTTON_WHEEL_UP else -1.0)
		accept_event()
	elif event is InputEventMouseButton and event.button_index == MOUSE_BUTTON_LEFT:
		var mr := _map_rect()
		if event.pressed and mr.has_point(event.position):
			dragging = true
			_emit_jump(event.position)
			accept_event()
		elif not event.pressed:
			dragging = false
	elif event is InputEventMouseMotion and dragging:
		_emit_jump(event.position)
		accept_event()
