class_name NuwaWindow
extends PanelContainer
## Reusable draggable & resizable floating window / panel for Nuwa Godot client.
## - Drag from the top `drag_bar_h` strip (when not clicking an interactive control).
## - Resize from the bottom-right ("br") or bottom-left ("bl") 18x18 corner grip or edges.
## - Automatically brings itself to front and emits `layout_changed` on release.

signal layout_changed(win_id: String, rect: Rect2)
signal layout_dragging(win_id: String, rect: Rect2)
signal focus_requested(win_id: String)

var win_id := ""
var draggable := true
var resizable := true
var resize_corner := "br"  # "br" | "bl"
var min_win_size := Vector2(180, 90)
var drag_bar_h := 32.0
var has_custom_rect := false

var _mode := ""  # "" | "drag" | "l" | "r" | "b" | "br" | "bl"
var _start_mouse := Vector2.ZERO
var _start_rect := Rect2()
var _anim_tween: Tween

var title_bar: PanelContainer
var header_row: HBoxContainer
var title_label: Label
var close_button: Button
var body_vbox: VBoxContainer

func _ready() -> void:
	mouse_filter = Control.MOUSE_FILTER_STOP

func _make_header_btn_style(bg: Color, border: Color) -> StyleBoxFlat:
	var sb := StyleBoxFlat.new()
	sb.bg_color = bg
	sb.border_color = border
	sb.set_border_width_all(1)
	sb.set_corner_radius_all(4)
	sb.content_margin_left = 4
	sb.content_margin_right = 4
	sb.content_margin_top = 1
	sb.content_margin_bottom = 1
	return sb

func make_header_button(label_txt: String, compact: bool = false) -> Button:
	var b := Button.new()
	b.text = label_txt
	b.focus_mode = Control.FOCUS_NONE
	b.custom_minimum_size = Vector2(22, 20) if compact else Vector2(24, 22)
	b.add_theme_stylebox_override("normal", _make_header_btn_style(Color(0.24, 0.21, 0.18, 0.95), Color(0.42, 0.36, 0.30)))
	b.add_theme_stylebox_override("hover", _make_header_btn_style(Color(0.784, 0.353, 0.267, 0.95), Color(0.90, 0.55, 0.45)))
	b.add_theme_stylebox_override("pressed", _make_header_btn_style(Color(0.68, 0.28, 0.20, 0.98), Color(0.86, 0.50, 0.40)))
	b.add_theme_color_override("font_color", Color(0.941, 0.910, 0.863))
	b.add_theme_color_override("font_hover_color", Color(1.0, 0.98, 0.95))
	b.add_theme_color_override("font_pressed_color", Color(1.0, 0.98, 0.95))
	return b

func setup_chrome(title_text: String, show_close: bool = true, body_pad: int = 10,
		on_close: Callable = Callable(),
		body_bg: Color = Color(0.953, 0.925, 0.882, 0.96),
		border_col: Color = Color(0.353, 0.290, 0.227),
		compact_bar: bool = false) -> VBoxContainer:
	var outer := StyleBoxFlat.new()
	outer.bg_color = body_bg
	outer.border_color = border_col
	outer.set_border_width_all(2)
	outer.set_corner_radius_all(8)
	outer.set_content_margin_all(0)
	outer.shadow_color = Color(0.18, 0.16, 0.14, 0.28)
	outer.shadow_size = 7
	outer.shadow_offset = Vector2(0, 3)
	add_theme_stylebox_override("panel", outer)

	var root_v := VBoxContainer.new()
	root_v.add_theme_constant_override("separation", 0)
	root_v.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	root_v.size_flags_vertical = Control.SIZE_EXPAND_FILL
	add_child(root_v)

	title_bar = PanelContainer.new()
	var bar_sb := StyleBoxFlat.new()
	bar_sb.bg_color = Color(0.180, 0.161, 0.141, 0.98)  # #2E2924
	bar_sb.corner_radius_top_left = 6
	bar_sb.corner_radius_top_right = 6
	bar_sb.corner_radius_bottom_left = 0
	bar_sb.corner_radius_bottom_right = 0
	bar_sb.border_width_bottom = 1
	bar_sb.border_color = Color(0.353, 0.290, 0.227)
	bar_sb.content_margin_left = 10 if compact_bar else 12
	bar_sb.content_margin_top = 4 if compact_bar else 6
	bar_sb.content_margin_right = 6 if compact_bar else 8
	bar_sb.content_margin_bottom = 4 if compact_bar else 6
	title_bar.add_theme_stylebox_override("panel", bar_sb)
	root_v.add_child(title_bar)

	header_row = HBoxContainer.new()
	header_row.add_theme_constant_override("separation", 6)
	header_row.alignment = BoxContainer.ALIGNMENT_CENTER
	title_bar.add_child(header_row)

	title_label = Label.new()
	title_label.text = title_text
	title_label.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	title_label.clip_text = true
	title_label.text_overrun_behavior = TextServer.OVERRUN_TRIM_ELLIPSIS
	title_label.add_theme_color_override("font_color", Color(0.941, 0.910, 0.863))  # #F0E8DC
	header_row.add_child(title_label)

	if show_close:
		close_button = make_header_button("✕", compact_bar)
		if on_close.is_valid():
			close_button.pressed.connect(on_close)
		header_row.add_child(close_button)

	var body_margin := MarginContainer.new()
	body_margin.add_theme_constant_override("margin_left", body_pad)
	body_margin.add_theme_constant_override("margin_right", body_pad)
	body_margin.add_theme_constant_override("margin_top", body_pad)
	body_margin.add_theme_constant_override("margin_bottom", body_pad)
	body_margin.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	body_margin.size_flags_vertical = Control.SIZE_EXPAND_FILL
	root_v.add_child(body_margin)

	body_vbox = VBoxContainer.new()
	body_vbox.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	body_vbox.size_flags_vertical = Control.SIZE_EXPAND_FILL
	body_vbox.add_theme_constant_override("separation", 6)
	body_margin.add_child(body_vbox)

	drag_bar_h = 28.0 if compact_bar else 36.0
	return body_vbox

func set_title(t: String) -> void:
	if title_label:
		title_label.text = t

func set_title_font_size(sz: int) -> void:
	if title_label:
		title_label.add_theme_font_size_override("font_size", sz)
	if close_button:
		close_button.add_theme_font_size_override("font_size", maxi(11, sz - 2))

func _convert_to_pixel_rect() -> Rect2:
	var r := Rect2(global_position, size)
	anchor_left = 0.0
	anchor_top = 0.0
	anchor_right = 0.0
	anchor_bottom = 0.0
	grow_horizontal = Control.GROW_DIRECTION_END
	grow_vertical = Control.GROW_DIRECTION_END
	offset_left = r.position.x
	offset_top = r.position.y
	offset_right = r.position.x + r.size.x
	offset_bottom = r.position.y + r.size.y
	custom_minimum_size = Vector2.ZERO
	return r

func apply_saved_rect(rect: Rect2) -> void:
	has_custom_rect = true
	anchor_left = 0.0
	anchor_top = 0.0
	anchor_right = 0.0
	anchor_bottom = 0.0
	grow_horizontal = Control.GROW_DIRECTION_END
	grow_vertical = Control.GROW_DIRECTION_END
	var vp := get_viewport_rect().size
	var w := clampf(rect.size.x, min_win_size.x, maxf(min_win_size.x, vp.x - 8.0))
	var h := clampf(rect.size.y, min_win_size.y, maxf(min_win_size.y, vp.y - 8.0))
	var x := clampf(rect.position.x, 0.0, maxf(0.0, vp.x - w))
	var y := clampf(rect.position.y, 0.0, maxf(0.0, vp.y - h))
	offset_left = x
	offset_top = y
	offset_right = x + w
	offset_bottom = y + h
	custom_minimum_size = Vector2.ZERO
	queue_redraw()

func clear_custom_rect() -> void:
	has_custom_rect = false
	_mode = ""

func _hit_mode(local_pos: Vector2) -> String:
	var w := size.x
	var h := size.y
	if local_pos.x < -3.0 or local_pos.y < -3.0 or local_pos.x > w + 3.0 or local_pos.y > h + 3.0:
		return ""
	if resizable:
		if resize_corner == "bl":
			if local_pos.x <= 18.0 and local_pos.y >= h - 18.0:
				return "bl"
			if local_pos.x <= 6.0 and local_pos.y >= 10.0:
				return "l"
			if local_pos.y >= h - 6.0 and local_pos.x >= 18.0:
				return "b"
		else:
			if local_pos.x >= w - 18.0 and local_pos.y >= h - 18.0:
				return "br"
			if local_pos.x >= w - 6.0 and local_pos.y >= 10.0:
				return "r"
			if local_pos.y >= h - 6.0 and local_pos.x <= w - 18.0:
				return "b"
	var bar_h := maxf(drag_bar_h, title_bar.size.y) if title_bar != null else drag_bar_h
	if draggable and local_pos.y >= 0.0 and local_pos.y <= bar_h and local_pos.x >= 0.0 and local_pos.x <= w:
		return "drag"
	return ""

func _is_over_interactive_child(node: Node, gpos: Vector2) -> bool:
	for ch in node.get_children():
		if not (ch is Control):
			continue
		var c: Control = ch
		if not c.visible:
			continue
		if c.get_global_rect().has_point(gpos):
			if (c is Button) or (c is LineEdit) or (c is TextEdit) or (c is SpinBox) or (c is HSlider) or (c is CheckBox) or (c is OptionButton) or (c is ScrollBar):
				return true
			if _is_over_interactive_child(c, gpos):
				return true
	return false

func _is_over_scrollbar(node: Node, gpos: Vector2) -> bool:
	for ch in node.get_children():
		if not (ch is Control):
			continue
		var c: Control = ch
		if not c.visible:
			continue
		if (c is ScrollBar) and c.get_global_rect().has_point(gpos):
			return true
		if _is_over_scrollbar(c, gpos):
			return true
	return false

func _is_topmost_at(gpos: Vector2) -> bool:
	var par := get_parent()
	if not par:
		return true
	var my_idx := get_index()
	for i in range(my_idx + 1, par.get_child_count()):
		var sib := par.get_child(i)
		if sib is PanelContainer and (sib as Control).visible:
			var sc := sib as Control
			if sc.get_global_rect().grow(3.0).has_point(gpos):
				return false
	return true

func _input(event: InputEvent) -> void:
	if not is_visible_in_tree():
		return
	if event is InputEventMouseButton and event.button_index == MOUSE_BUTTON_LEFT:
		var gpos := get_viewport().get_mouse_position()
		if event.pressed:
			var lp := gpos - global_position
			var mode := _hit_mode(lp)
			if mode == "" or not _is_topmost_at(gpos):
				return
			if _is_over_scrollbar(self, gpos):
				return
			if mode == "drag" and _is_over_interactive_child(self, gpos):
				return
			_mode = mode
			focus_requested.emit(win_id)
			_start_mouse = gpos
			_start_rect = _convert_to_pixel_rect()
			move_to_front()
			get_viewport().set_input_as_handled()
		elif _mode != "":
			_mode = ""
			has_custom_rect = true
			var final_rect := Rect2(offset_left, offset_top, offset_right - offset_left, offset_bottom - offset_top)
			layout_changed.emit(win_id, final_rect)
			get_viewport().set_input_as_handled()
	elif event is InputEventMouseMotion:
		var gpos := get_viewport().get_mouse_position()
		if _mode != "":
			var delta := gpos - _start_mouse
			var vp := get_viewport_rect().size
			var nx := _start_rect.position.x
			var ny := _start_rect.position.y
			var nw := _start_rect.size.x
			var nh := _start_rect.size.y
			if _mode == "drag":
				nx = clampf(_start_rect.position.x + delta.x, 0.0, maxf(0.0, vp.x - 80.0))
				ny = clampf(_start_rect.position.y + delta.y, 0.0, maxf(0.0, vp.y - 48.0))
			else:
				if _mode == "l" or _mode == "bl":
					var cand_w := clampf(_start_rect.size.x - delta.x, min_win_size.x, vp.x - 8.0)
					nx = _start_rect.position.x + (_start_rect.size.x - cand_w)
					nw = cand_w
				elif _mode == "r" or _mode == "br":
					nw = clampf(_start_rect.size.x + delta.x, min_win_size.x, maxf(min_win_size.x, vp.x - _start_rect.position.x - 4.0))
				if _mode == "b" or _mode == "bl" or _mode == "br":
					nh = clampf(_start_rect.size.y + delta.y, min_win_size.y, maxf(min_win_size.y, vp.y - _start_rect.position.y - 4.0))
			offset_left = nx
			offset_top = ny
			offset_right = nx + nw
			offset_bottom = ny + nh
			has_custom_rect = true
			queue_redraw()
			layout_dragging.emit(win_id, Rect2(nx, ny, nw, nh))
			get_viewport().set_input_as_handled()
		elif _is_topmost_at(gpos):
			if _is_over_scrollbar(self, gpos):
				mouse_default_cursor_shape = Control.CURSOR_ARROW
				return
			var hm := _hit_mode(gpos - global_position)
			match hm:
				"br": mouse_default_cursor_shape = Control.CURSOR_FDIAGSIZE
				"bl": mouse_default_cursor_shape = Control.CURSOR_BDIAGSIZE
				"l", "r": mouse_default_cursor_shape = Control.CURSOR_HSIZE
				"b": mouse_default_cursor_shape = Control.CURSOR_VSIZE
				"drag":
					mouse_default_cursor_shape = Control.CURSOR_ARROW if _is_over_interactive_child(self, gpos) else Control.CURSOR_MOVE
				_: mouse_default_cursor_shape = Control.CURSOR_ARROW

func _draw() -> void:
	if not resizable:
		return
	var c := Color(0.353, 0.290, 0.227, 0.85)
	var w := size.x
	var h := size.y
	if resize_corner == "bl":
		draw_line(Vector2(3, h - 14), Vector2(14, h - 3), c, 1.5)
		draw_line(Vector2(3, h - 9), Vector2(9, h - 3), c, 1.5)
		draw_line(Vector2(3, h - 4), Vector2(4, h - 3), c, 1.5)
	else:
		draw_line(Vector2(w - 3, h - 14), Vector2(w - 14, h - 3), c, 1.5)
		draw_line(Vector2(w - 3, h - 9), Vector2(w - 9, h - 3), c, 1.5)
		draw_line(Vector2(w - 3, h - 4), Vector2(w - 4, h - 3), c, 1.5)


# Spec 6.1 tween juice: 0.12-0.18s scale 0.95->1 + fade. Pivot is the
# window centre; layout offsets themselves never change.
func animate_show() -> void:
	if _anim_tween and _anim_tween.is_valid():
		_anim_tween.kill()
	visible = true
	move_to_front()
	focus_requested.emit(win_id)
	await get_tree().process_frame
	if not visible:
		return
	pivot_offset = size * 0.5
	modulate.a = 0.0
	scale = Vector2(0.95, 0.95)
	_anim_tween = create_tween().set_parallel(true)
	_anim_tween.tween_property(self, "modulate:a", 1.0, 0.15)
	_anim_tween.tween_property(self, "scale", Vector2.ONE, 0.15) \
		.set_trans(Tween.TRANS_CUBIC).set_ease(Tween.EASE_OUT)

func animate_hide() -> void:
	if not visible:
		return
	if _anim_tween and _anim_tween.is_valid():
		_anim_tween.kill()
	pivot_offset = size * 0.5
	_anim_tween = create_tween().set_parallel(true)
	_anim_tween.tween_property(self, "modulate:a", 0.0, 0.12)
	_anim_tween.tween_property(self, "scale", Vector2(0.95, 0.95), 0.12) \
		.set_trans(Tween.TRANS_CUBIC).set_ease(Tween.EASE_IN)
	_anim_tween.chain().tween_callback(func() -> void:
		visible = false
		modulate.a = 1.0
		scale = Vector2.ONE)
