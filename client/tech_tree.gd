extends Control
## Research tree (Godot_spec.md 6.2): horizontal scroll, era columns by
## tier (ADR-15), deep-wood cubic Bezier links (never right-angle polylines),
## node states unlocked/current/available/locked with progress + stamp.

signal tech_chosen(tech_id: String)

var font_size: int = 15
var node_w: float = 224.0
var node_h: float = 98.0
var col_gap: float = 58.0
var row_gap: float = 18.0
var top_y: float = 44.0

var defs: Array = []
var points := 0.0
var name_fn: Callable
var unlock_name_fn: Callable
var _rects: Dictionary = {}  # tech_id -> Rect2
var _hover_id: String = ""

func _ready() -> void:
	_update_metrics()
	mouse_exited.connect(func() -> void:
		if _hover_id != "":
			_hover_id = ""
			mouse_default_cursor_shape = Control.CURSOR_ARROW
			queue_redraw())

func _update_metrics() -> void:
	var sc := clampf(float(font_size) / 15.0, 0.85, 1.65)
	node_w = roundf(224.0 * sc)
	node_h = roundf(98.0 * sc)
	col_gap = roundf(58.0 * sc)
	row_gap = roundf(18.0 * sc)
	var era_sz := maxi(14, font_size - 1)
	top_y = roundf(float(era_sz) * 1.9 + 14.0)

func set_font_size(sz: int) -> void:
	font_size = clampi(sz, 11, 28)
	_update_metrics()
	_layout()
	queue_redraw()

func set_data(p_defs: Array, p_points: float) -> void:
	defs = p_defs
	points = p_points
	_layout()
	queue_redraw()

func _layout() -> void:
	_rects.clear()
	var rows_by_tier: Dictionary = {}
	var max_tier := 1
	var max_rows := 1
	for d in defs:
		if not (d is Dictionary):
			continue
		var tier := int(d.get("tier", 1))
		max_tier = maxi(max_tier, tier)
		var row := int(rows_by_tier.get(tier, 0))
		rows_by_tier[tier] = row + 1
		max_rows = maxi(max_rows, row + 1)
		var x := 16.0 + float(tier - 1) * (node_w + col_gap)
		var y := top_y + float(row) * (node_h + row_gap)
		_rects[str(d.get("id", ""))] = Rect2(x, y, node_w, node_h)
	custom_minimum_size = Vector2(
		32.0 + float(max_tier) * node_w + float(maxi(0, max_tier - 1)) * col_gap,
		top_y + float(max_rows) * node_h + float(maxi(0, max_rows - 1)) * row_gap + 20.0)
	size = custom_minimum_size

func _tech_label(d: Dictionary) -> String:
	var tid := str(d.get("id", ""))
	if name_fn.is_valid():
		var n := str(name_fn.call(tid))
		if n != "":
			return n
	return tid

func _unlock_label(u: String) -> String:
	if unlock_name_fn.is_valid():
		var n := str(unlock_name_fn.call(u))
		if n != "" and n != u:
			return n
	return u

func _wrap_lines(font: Font, text: String, sz: int, max_w: float, max_lines: int) -> Array[String]:
	var lines: Array[String] = []
	if text == "" or max_lines <= 0:
		return lines
	var cur := ""
	var length := text.length()
	var i := 0
	while i < length:
		var ch := text.substr(i, 1)
		var candidate := cur + ch
		var w := font.get_string_size(candidate, HORIZONTAL_ALIGNMENT_LEFT, -1, sz).x
		if w <= max_w or cur == "":
			cur = candidate
			i += 1
		else:
			if lines.size() + 1 >= max_lines:
				# Trim cur to fit ellipsis
				var trimmed := cur
				while trimmed.length() > 0 and font.get_string_size(trimmed + "…", HORIZONTAL_ALIGNMENT_LEFT, -1, sz).x > max_w:
					trimmed = trimmed.substr(0, trimmed.length() - 1)
				lines.append(trimmed + "…")
				return lines
			lines.append(cur)
			cur = ch
			i += 1
	if cur != "":
		lines.append(cur)
	return lines

func _draw() -> void:
	var font := get_theme_default_font()
	if font == null:
		return
	var sc := clampf(float(font_size) / 15.0, 0.85, 1.65)
	var pad_x := roundf(12.0 * sc)
	var era_sz := maxi(14, font_size - 1)
	var title_sz := font_size
	var sub_sz := maxi(12, font_size - 2)
	var unlock_sz := maxi(11, font_size - 3)
	var stamp_r := roundf(12.5 * sc)
	var stamp_sz := maxi(13, font_size - 1)

	# Era headers
	var tiers: Dictionary = {}
	for d in defs:
		if d is Dictionary:
			tiers[int(d.get("tier", 1))] = true
	for tier in tiers.keys():
		var x := 16.0 + float(int(tier) - 1) * (node_w + col_gap)
		draw_string(font, Vector2(x, top_y - roundf(12.0 * sc)),
			NuwaI18n.era_name(int(tier)),
			HORIZONTAL_ALIGNMENT_LEFT, node_w + col_gap * 0.5, era_sz, Color(0.353, 0.290, 0.227))

	# Bezier links first (under nodes)
	for d in defs:
		if not (d is Dictionary):
			continue
		var tid := str(d.get("id", ""))
		if not _rects.has(tid):
			continue
		var to_r: Rect2 = _rects[tid]
		var to_p := Vector2(to_r.position.x, to_r.position.y + node_h * 0.5)
		var state := str(d.get("state", "locked"))
		var prereqs = d.get("prereqs", [])
		if not (prereqs is Array):
			continue
		for pre in prereqs:
			var pid := str(pre)
			if not _rects.has(pid):
				continue
			var from_r: Rect2 = _rects[pid]
			var from_p := Vector2(from_r.end.x, from_r.position.y + node_h * 0.5)
			var bend := maxf(28.0 * sc, (to_p.x - from_p.x) * 0.45)
			var curve := Curve2D.new()
			curve.add_point(from_p, Vector2.ZERO, Vector2(bend, 0))
			curve.add_point(to_p, Vector2(-bend, 0), Vector2.ZERO)
			var pts := curve.tessellate(5, 4.0)
			var col := Color(0.353, 0.290, 0.227, 0.85)
			if state == "locked":
				col = Color(0.55, 0.50, 0.44, 0.45)
			elif state == "unlocked" or state == "current":
				col = Color(0.420, 0.557, 0.388, 0.95)
			draw_polyline(pts, col, 2.2, true)

	# Nodes
	for d in defs:
		if not (d is Dictionary):
			continue
		var tid := str(d.get("id", ""))
		if not _rects.has(tid):
			continue
		var r: Rect2 = _rects[tid]
		var state := str(d.get("state", "locked"))
		var is_hover_avail := (state == "available" and tid == _hover_id)
		var bg := Color(0.953, 0.925, 0.882, 0.97)
		var border := Color(0.353, 0.290, 0.227)
		var ink := Color(0.231, 0.196, 0.165)
		var border_w := 2
		match state:
			"unlocked":
				border = Color(0.420, 0.557, 0.388)
				bg = Color(0.90, 0.94, 0.86, 0.97)
			"current":
				border = Color(0.85, 0.62, 0.20)
				bg = Color(0.98, 0.94, 0.82, 0.98)
			"locked":
				bg = Color(0.82, 0.80, 0.76, 0.72)
				border = Color(0.55, 0.50, 0.44, 0.8)
				ink = Color(0.45, 0.42, 0.38)
		if is_hover_avail:
			bg = Color(0.985, 0.955, 0.905, 0.99)
			border = Color(0.784, 0.353, 0.267)
			border_w = 3
		var sb := StyleBoxFlat.new()
		sb.bg_color = bg
		sb.border_color = border
		sb.set_border_width_all(border_w)
		sb.set_corner_radius_all(10)
		sb.shadow_color = Color(0.1, 0.08, 0.05, 0.22)
		sb.shadow_size = 5
		sb.shadow_offset = Vector2(0, 2)
		draw_style_box(sb, r)

		var title_w := node_w - pad_x * 2.0 - (stamp_r * 2.3 if state == "unlocked" else 0.0)
		var title_y := r.position.y + roundf(title_sz * 1.15 + 6.0 * sc)
		draw_string(font, Vector2(r.position.x + pad_x, title_y), _tech_label(d),
			HORIZONTAL_ALIGNMENT_LEFT, title_w, title_sz, ink)

		var cost := int(d.get("cost", 0))
		var sub := ""
		match state:
			"unlocked": sub = NuwaI18n.t("ui.research.completed")
			"current": sub = NuwaI18n.t("ui.research.researching_fmt", {"points": "%.0f" % points, "cost": cost})
			"available": sub = NuwaI18n.t("ui.research.available_fmt", {"cost": cost})
			_: sub = NuwaI18n.t("ui.research.locked_fmt", {"cost": cost})
		var sub_y := title_y + roundf(sub_sz * 1.35 + 3.0 * sc)
		draw_string(font, Vector2(r.position.x + pad_x, sub_y), sub,
			HORIZONTAL_ALIGNMENT_LEFT, node_w - pad_x * 2.0, sub_sz, ink.lightened(0.18))

		var unlocks = d.get("unlocks", [])
		if unlocks is Array and not unlocks.is_empty():
			var names: Array[String] = []
			for u in unlocks:
				names.append(_unlock_label(str(u)))
			var u_lines := _wrap_lines(font, NuwaI18n.t("ui.research.unlocks_prefix") + NuwaI18n.t("ui.research.list_sep").join(names), unlock_sz, node_w - pad_x * 2.0, 2)
			var u_step := roundf(unlock_sz * 1.25)
			var u_y := sub_y + roundf(unlock_sz * 1.25 + 2.0 * sc)
			for li in range(u_lines.size()):
				draw_string(font, Vector2(r.position.x + pad_x, u_y + float(li) * u_step), u_lines[li],
					HORIZONTAL_ALIGNMENT_LEFT, node_w - pad_x * 2.0, unlock_sz, ink.lightened(0.25))

		if state == "unlocked":
			# Vermilion 完 stamp
			var c := Vector2(r.end.x - pad_x - stamp_r * 0.75, r.position.y + pad_x + stamp_r * 0.75)
			draw_circle(c, stamp_r, Color(0.784, 0.353, 0.267, 0.92))
			var stamp_txt := NuwaI18n.t("ui.research.done_stamp")
			var g_sz := font.get_string_size(stamp_txt, HORIZONTAL_ALIGNMENT_LEFT, -1, stamp_sz)
			var ascent := font.get_ascent(stamp_sz)
			var descent := font.get_descent(stamp_sz)
			var glyph_pos := Vector2(c.x - g_sz.x * 0.5, c.y + (ascent - descent) * 0.5)
			draw_string(font, glyph_pos, stamp_txt,
				HORIZONTAL_ALIGNMENT_LEFT, -1, stamp_sz, Color(0.98, 0.95, 0.90))

		if state == "current":
			var prog := clampf(float(d.get("progress", 0.0)), 0.0, 1.0)
			var bar_h := roundf(5.0 * sc)
			var bar := Rect2(r.position.x + pad_x, r.end.y - roundf(9.0 * sc), node_w - pad_x * 2.0, bar_h)
			draw_rect(bar, Color(0.18, 0.16, 0.14, 0.30))
			draw_rect(Rect2(bar.position, Vector2(bar.size.x * prog, bar.size.y)),
				Color(0.85, 0.62, 0.20))

func _gui_input(event: InputEvent) -> void:
	if event is InputEventMouseButton and event.pressed \
			and event.button_index == MOUSE_BUTTON_LEFT:
		for d in defs:
			if not (d is Dictionary):
				continue
			var tid := str(d.get("id", ""))
			if _rects.has(tid) and (_rects[tid] as Rect2).has_point(event.position):
				if str(d.get("state", "")) == "available":
					tech_chosen.emit(tid)
				accept_event()
				return
	if event is InputEventMouseMotion:
		var tip := ""
		var new_hover := ""
		var new_cursor := Control.CURSOR_ARROW
		for d in defs:
			if not (d is Dictionary):
				continue
			var tid := str(d.get("id", ""))
			if _rects.has(tid) and (_rects[tid] as Rect2).has_point(event.position):
				new_hover = tid
				if str(d.get("state", "")) == "available":
					new_cursor = Control.CURSOR_POINTING_HAND
				var parts: Array[String] = [_tech_label(d)]
				var pre = d.get("missing_prereqs", [])
				if pre is Array and not pre.is_empty():
					var names: Array[String] = []
					for p in pre:
						names.append(_tech_label({"id": str(p)}))
					parts.append(NuwaI18n.t("ui.research.prereq_prefix") + NuwaI18n.t("ui.research.list_sep").join(names))
				var unlocks = d.get("unlocks", [])
				if unlocks is Array and not unlocks.is_empty():
					var unames: Array[String] = []
					for u in unlocks:
						unames.append(_unlock_label(str(u)))
					parts.append(NuwaI18n.t("ui.research.unlocks_prefix") + NuwaI18n.t("ui.research.list_sep").join(unames))
				tip = "\n".join(parts)
				break
		tooltip_text = tip
		mouse_default_cursor_shape = new_cursor
		if new_hover != _hover_id:
			_hover_id = new_hover
			queue_redraw()
