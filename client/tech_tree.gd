extends Control
## Research tree (Godot_spec.md 6.2): horizontal scroll, era columns by
## tier, deep-wood cubic Bezier links (never right-angle polylines),
## node states unlocked/current/available/locked with progress + stamp.

signal tech_chosen(tech_id: String)

const NODE_W := 168.0
const NODE_H := 74.0
const COL_GAP := 92.0
const ROW_GAP := 22.0
const ERA_NAMES := {1: "草創期", 2: "農耕與木作", 3: "鍛冶與水利", 4: "機關與電氣", 5: "舊世界遺產"}

var defs: Array = []
var points := 0.0
var name_fn: Callable
var unlock_name_fn: Callable
var _rects: Dictionary = {}  # tech_id -> Rect2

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
		var x := 16.0 + float(tier - 1) * (NODE_W + COL_GAP)
		var y := 44.0 + float(row) * (NODE_H + ROW_GAP)
		_rects[str(d.get("id", ""))] = Rect2(x, y, NODE_W, NODE_H)
	custom_minimum_size = Vector2(
		32.0 + float(max_tier) * NODE_W + float(max_tier - 1) * COL_GAP,
		60.0 + float(max_rows) * (NODE_H + ROW_GAP))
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

func _draw() -> void:
	var font := get_theme_default_font()
	if font == null:
		return
	# Era headers
	var tiers: Dictionary = {}
	for d in defs:
		if d is Dictionary:
			tiers[int(d.get("tier", 1))] = true
	for tier in tiers.keys():
		var x := 16.0 + float(int(tier) - 1) * (NODE_W + COL_GAP)
		draw_string(font, Vector2(x, 26), str(ERA_NAMES.get(int(tier), "第 %d 階" % int(tier))),
			HORIZONTAL_ALIGNMENT_LEFT, NODE_W, 15, Color(0.353, 0.290, 0.227))
	# Bezier links first (under nodes)
	for d in defs:
		if not (d is Dictionary):
			continue
		var tid := str(d.get("id", ""))
		if not _rects.has(tid):
			continue
		var to_r: Rect2 = _rects[tid]
		var to_p := Vector2(to_r.position.x, to_r.position.y + NODE_H * 0.5)
		var state := str(d.get("state", "locked"))
		var prereqs = d.get("prereqs", [])
		if not (prereqs is Array):
			continue
		for pre in prereqs:
			var pid := str(pre)
			if not _rects.has(pid):
				continue
			var from_r: Rect2 = _rects[pid]
			var from_p := Vector2(from_r.end.x, from_r.position.y + NODE_H * 0.5)
			var bend := maxf(36.0, (to_p.x - from_p.x) * 0.45)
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
		var bg := Color(0.953, 0.925, 0.882, 0.97)
		var border := Color(0.353, 0.290, 0.227)
		var ink := Color(0.231, 0.196, 0.165)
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
		var sb := StyleBoxFlat.new()
		sb.bg_color = bg
		sb.border_color = border
		sb.set_border_width_all(2)
		sb.set_corner_radius_all(10)
		sb.shadow_color = Color(0.1, 0.08, 0.05, 0.22)
		sb.shadow_size = 5
		sb.shadow_offset = Vector2(0, 2)
		draw_style_box(sb, r)
		draw_string(font, r.position + Vector2(10, 22), _tech_label(d),
			HORIZONTAL_ALIGNMENT_LEFT, NODE_W - 44, 15, ink)
		var cost := int(d.get("cost", 0))
		var sub := ""
		match state:
			"unlocked": sub = "已完成"
			"current": sub = "研究中 %.0f / %d" % [points, cost]
			"available": sub = "可研究 · %d 點" % cost
			_: sub = "未解鎖 · %d 點" % cost
		draw_string(font, r.position + Vector2(10, 42), sub,
			HORIZONTAL_ALIGNMENT_LEFT, NODE_W - 20, 12, ink.lightened(0.18))
		var unlocks = d.get("unlocks", [])
		if unlocks is Array and not unlocks.is_empty():
			var names: Array[String] = []
			for u in unlocks:
				names.append(_unlock_label(str(u)))
			draw_string(font, r.position + Vector2(10, 60), "解鎖：" + "、".join(names),
				HORIZONTAL_ALIGNMENT_LEFT, NODE_W - 20, 11, ink.lightened(0.25))
		if state == "unlocked":
			# Vermilion 完 stamp
			var c := Vector2(r.end.x - 20, r.position.y + 20)
			draw_circle(c, 13.0, Color(0.784, 0.353, 0.267, 0.92))
			draw_string(font, c + Vector2(-8, 6), "完",
				HORIZONTAL_ALIGNMENT_LEFT, -1, 15, Color(0.98, 0.95, 0.90))
		if state == "current":
			var prog := clampf(float(d.get("progress", 0.0)), 0.0, 1.0)
			var bar := Rect2(r.position.x + 8, r.end.y - 10, NODE_W - 16, 5)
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
		for d in defs:
			if not (d is Dictionary):
				continue
			var tid := str(d.get("id", ""))
			if _rects.has(tid) and (_rects[tid] as Rect2).has_point(event.position):
				var parts: Array[String] = [_tech_label(d)]
				var pre = d.get("missing_prereqs", [])
				if pre is Array and not pre.is_empty():
					var names: Array[String] = []
					for p in pre:
						names.append(_tech_label({"id": str(p)}))
					parts.append("前置：" + "、".join(names))
				var unlocks = d.get("unlocks", [])
				if unlocks is Array and not unlocks.is_empty():
					var unames: Array[String] = []
					for u in unlocks:
						unames.append(_unlock_label(str(u)))
					parts.append("解鎖：" + "、".join(unames))
				tip = "\n".join(parts)
				break
		tooltip_text = tip
