extends Node2D
## Nuwa Godot 4 client: renders 3-layer 100x100 snapshots from nuwa-core.
## Automatically connects to / launches nuwa-core-serve.exe on 127.0.0.1:7777.
## No authoritative simulation state is held here (spec ch. 4A).

const TILE := 28.0
const CORE_HOST := "127.0.0.1"
var core_port := 17777
const PANEL_W := 300.0
const TOPBAR_H := 52.0
const BOTTOM_H := 28.0
const MIN_ZOOM := 0.35
const MAX_ZOOM := 3.0
const PAN_SPEED := 520.0

const TERRAIN_COLORS := {
	0: Color(0.24, 0.34, 0.21),  # Grass
	1: Color(0.36, 0.30, 0.22),  # Dirt
	2: Color(0.46, 0.44, 0.40),  # Floor
	3: Color(0.40, 0.39, 0.36),  # Road
	4: Color(0.62, 0.56, 0.40),  # Sand
	5: Color(0.20, 0.36, 0.48),  # ShallowWater
}

const RESOURCE_COLORS := {
	"iron": Color(0.55, 0.58, 0.64),
	"gold": Color(0.88, 0.72, 0.24),
	"coal": Color(0.18, 0.18, 0.20),
	"scrap": Color(0.50, 0.40, 0.32),
	"wreck": Color(0.42, 0.36, 0.34),
	"parts": Color(0.42, 0.66, 0.72),
}

const SPECIES_COLORS := {
	"Human": Color(0.95, 0.80, 0.60),
	"Android": Color(0.60, 0.86, 0.82),
	"Robot": Color(0.72, 0.78, 0.88),
	"Uploaded": Color(0.82, 0.70, 0.96),
	"AI": Color(0.56, 0.88, 0.98),
}

const ACTIONS := [
	{"id": "core:chop", "key": "ui.action.chop"},
	{"id": "core:gather", "key": "ui.action.gather"},
	{"id": "core:eat", "key": "ui.action.eat"},
	{"id": "core:sleep", "key": "ui.action.sleep"},
	{"id": "example.survival_workshop:purify_water", "key": "ui.action.purify_water"},
]

const SPEEDS := [0, 1, 3, 6]
const AI_SETTINGS_PATH := "user://ai_settings.json"
const UI_SETTINGS_PATH := "user://ui_settings.json"
const DEFAULT_FONT_SIZE := 16
const MIN_FONT_SIZE := 12
const MAX_FONT_SIZE := 28
const DEFAULT_CONTENT_FONT_SIZE := 16
const MIN_CONTENT_FONT_SIZE := 10
const MAX_CONTENT_FONT_SIZE := 28

var snap: Dictionary = {}
var locale_dict: Dictionary = {}
var fallback_dict: Dictionary = {}
var ui_font: SystemFont
var ui_theme: Theme

# Camera & interaction
var cam: Camera2D
var centered_once := false
var last_map_size := Vector2i.ZERO
var follow_selected := false
var dragging := false
var drag_last := Vector2.ZERO
var selected := 0
var current_speed := 1
var last_nonzero_speed := 1

# Network & core subprocess
var peer := StreamPeerTCP.new()
var buf := ""
var live_connected := false
var live_snapshot_received := false
var core_spawned := false
var core_pid := -1
var conn_wait_timer := 0.0
var reconnect_timer := 0.0
var elapsed_total := 0.0

# Screenshot automation
var screenshot_requested := false
var screenshot_path := "res://screenshot.png"
var screenshot_countdown := -1
var open_ai_on_start := false
var open_menu_on_start := false
var ui_font_size := DEFAULT_FONT_SIZE
var content_font_size := DEFAULT_CONTENT_FONT_SIZE
var font_size_override := -1
var content_font_override := -1
var _syncing_font_controls := false

# AI settings (persisted to user://ai_settings.json)
var ai_settings: Dictionary = {
	"enabled": false,
	"endpoint": "http://localhost:11434/v1",
	"model": "",
	"api_key": "",
	"timeout_ms": 30000,
	"temperature": 0.7,
}
var ai_settings_loaded := false
var ai_config_synced := false

# HUD nodes
var daynight_rect: ColorRect
var top_panel: PanelContainer
var right_panel: PanelContainer
var bottom_panel: PanelContainer
var hint_label: Label
var lbl_status: Label
var lbl_time: Label
var lbl_tick: Label
var lbl_power: Label
var lbl_stock: Label
var btn_ai: Button
var btn_menu: Button
var btn_follow: Button
var speed_buttons: Dictionary = {}
var lbl_sel_name: Label
var lbl_sel_meta: Label
var lbl_sel_job: Label
var bar_hunger: ProgressBar
var bar_sleep: ProgressBar
var bar_mood: ProgressBar
var lbl_hunger_val: Label
var lbl_sleep_val: Label
var lbl_mood_val: Label
var lbl_sel_dir: Label
var lbl_sel_dir_meta: Label
var btn_ai_pawn: Button
var btn_clear_dir: Button
var action_buttons: Array[Button] = []
var pawn_list_box: VBoxContainer
var pawn_list_buttons: Dictionary = {}
var social_label: Label
var events_label: Label
var hud_dirty := true
var last_hud_tick := -1

# AI modal nodes
var ai_win: PanelContainer
var lbl_ai_title: Label
var chk_ai_enabled: CheckBox
var edt_ai_endpoint: LineEdit
var edt_ai_model: LineEdit
var edt_ai_key: LineEdit
var spin_ai_timeout: SpinBox
var lbl_ai_status: Label
var lbl_ai_info: Label
var lbl_ai_hint: Label

# Display / Menu modal nodes
var menu_win: PanelContainer
var lbl_menu_title: Label
var slider_font_size: HSlider
var spin_font_size: SpinBox
var slider_content_font_size: HSlider
var spin_content_font_size: SpinBox
var lbl_menu_hint: Label

func _ready() -> void:
	_load_locale()
	_load_ai_settings()
	_load_ui_settings()
	_parse_user_args()
	if font_size_override > 0:
		ui_font_size = clampi(font_size_override, MIN_FONT_SIZE, MAX_FONT_SIZE)
	if content_font_override > 0:
		content_font_size = clampi(content_font_override, MIN_CONTENT_FONT_SIZE, MAX_CONTENT_FONT_SIZE)
	_setup_font_and_theme()
	_setup_camera()
	_setup_daynight_overlay()
	_setup_hud()
	_apply_font_size(ui_font_size)
	_apply_content_font_size(content_font_size)
	if open_ai_on_start:
		_open_ai_window(true)
	elif open_menu_on_start:
		_open_menu_window(true)
	_load_fallback_snapshot()
	_try_connect()
	queue_redraw()

func _load_locale() -> void:
	var ff := FileAccess.open("res://locales/en.json", FileAccess.READ)
	if ff:
		var parsed = JSON.parse_string(ff.get_as_text())
		if parsed is Dictionary:
			fallback_dict = parsed
	var raw_loc := OS.get_locale()
	var loc_file := ""
	if raw_loc.begins_with("zh_TW") or raw_loc.begins_with("zh_HK") or raw_loc.begins_with("zh_MO") or raw_loc.begins_with("zh_Hant") or raw_loc.begins_with("zh-Hant"):
		loc_file = "res://locales/zh-Hant.json"
	elif FileAccess.file_exists("res://locales/%s.json" % raw_loc):
		loc_file = "res://locales/%s.json" % raw_loc
	elif FileAccess.file_exists("res://locales/%s.json" % raw_loc.replace("_", "-")):
		loc_file = "res://locales/%s.json" % raw_loc.replace("_", "-")
	if loc_file != "":
		var lf := FileAccess.open(loc_file, FileAccess.READ)
		if lf:
			var parsed = JSON.parse_string(lf.get_as_text())
			if parsed is Dictionary:
				locale_dict = parsed

func tr_key(key: String) -> String:
	return str(locale_dict.get(key, fallback_dict.get(key, key)))

func _setup_font_and_theme() -> void:
	ui_font = SystemFont.new()
	ui_font.font_names = PackedStringArray([
		"Microsoft JhengHei UI",
		"Microsoft JhengHei",
		"Noto Sans TC",
		"PingFang TC",
		"Segoe UI",
		"Arial",
	])
	ui_theme = Theme.new()
	ui_theme.default_font = ui_font
	ui_theme.default_font_size = ui_font_size

func _load_ui_settings() -> void:
	if not FileAccess.file_exists(UI_SETTINGS_PATH):
		return
	var f := FileAccess.open(UI_SETTINGS_PATH, FileAccess.READ)
	if not f:
		return
	var parsed = JSON.parse_string(f.get_as_text())
	if parsed is Dictionary:
		if parsed.has("font_size"):
			ui_font_size = clampi(int(parsed["font_size"]), MIN_FONT_SIZE, MAX_FONT_SIZE)
		if parsed.has("content_font_size"):
			content_font_size = clampi(int(parsed["content_font_size"]), MIN_CONTENT_FONT_SIZE, MAX_CONTENT_FONT_SIZE)

func _save_ui_settings_disk() -> void:
	var f := FileAccess.open(UI_SETTINGS_PATH, FileAccess.WRITE)
	if f:
		f.store_string(JSON.stringify({
			"font_size": ui_font_size,
			"content_font_size": content_font_size,
		}, "  "))

func _set_font_size(sz: int, persist: bool) -> void:
	ui_font_size = clampi(sz, MIN_FONT_SIZE, MAX_FONT_SIZE)
	_apply_font_size(ui_font_size)
	if persist:
		_save_ui_settings_disk()
	queue_redraw()

func _set_content_font_size(sz: int, persist: bool) -> void:
	content_font_size = clampi(sz, MIN_CONTENT_FONT_SIZE, MAX_CONTENT_FONT_SIZE)
	_apply_content_font_size(content_font_size)
	if persist:
		_save_ui_settings_disk()
	queue_redraw()

func _apply_content_font_size(sz: int) -> void:
	if lbl_sel_dir: lbl_sel_dir.add_theme_font_size_override("font_size", sz)
	if lbl_sel_dir_meta: lbl_sel_dir_meta.add_theme_font_size_override("font_size", maxi(10, sz - 1))
	if social_label: social_label.add_theme_font_size_override("font_size", sz)
	if events_label: events_label.add_theme_font_size_override("font_size", sz)
	_syncing_font_controls = true
	if slider_content_font_size: slider_content_font_size.value = sz
	if spin_content_font_size: spin_content_font_size.value = sz
	_syncing_font_controls = false

func _apply_font_size(sz: int) -> void:
	if ui_theme:
		ui_theme.default_font_size = sz
	var scale := float(sz) / 14.0
	var top_h := roundf(sz * 3.8 + 16.0)
	var bottom_h := roundf(sz * 1.9 + 12.0)
	var panel_w := clampf(roundf(295.0 * scale), 295.0, 480.0)
	if top_panel:
		top_panel.offset_bottom = top_h
	if bottom_panel:
		bottom_panel.offset_top = -bottom_h
	if right_panel:
		right_panel.offset_left = -panel_w
		right_panel.offset_top = top_h + 4.0
		right_panel.offset_bottom = -bottom_h - 4.0
	var modal_shift := -panel_w * 0.5
	if ai_win:
		ai_win.custom_minimum_size = Vector2(clampf(roundf(460.0 * scale), 460.0, 680.0), 0.0)
		ai_win.offset_left = modal_shift
		ai_win.offset_right = modal_shift
	if menu_win:
		menu_win.custom_minimum_size = Vector2(clampf(roundf(390.0 * scale), 390.0, 560.0), 0.0)
		menu_win.offset_left = modal_shift
		menu_win.offset_right = modal_shift

	var title_sz := sz + 3
	var sub_sz := maxi(11, sz - 1)
	if lbl_sel_name: lbl_sel_name.add_theme_font_size_override("font_size", title_sz)
	if lbl_ai_title: lbl_ai_title.add_theme_font_size_override("font_size", title_sz)
	if lbl_menu_title: lbl_menu_title.add_theme_font_size_override("font_size", title_sz)
	if hint_label: hint_label.add_theme_font_size_override("font_size", sub_sz)
	if lbl_ai_info: lbl_ai_info.add_theme_font_size_override("font_size", sub_sz)
	if lbl_ai_hint: lbl_ai_hint.add_theme_font_size_override("font_size", sub_sz)
	if lbl_menu_hint: lbl_menu_hint.add_theme_font_size_override("font_size", sub_sz)

	var bar_h := maxf(12.0, roundf(sz * 0.85))
	var val_w := maxf(32.0, roundf(sz * 2.3))
	for bar in [bar_hunger, bar_sleep, bar_mood]:
		if bar: bar.custom_minimum_size = Vector2(0.0, bar_h)
	for vl in [lbl_hunger_val, lbl_sleep_val, lbl_mood_val]:
		if vl: vl.custom_minimum_size = Vector2(val_w, 0.0)

	_syncing_font_controls = true
	if slider_font_size: slider_font_size.value = sz
	if spin_font_size: spin_font_size.value = sz
	_syncing_font_controls = false

func _parse_user_args() -> void:
	for arg in OS.get_cmdline_user_args():
		if arg == "--screenshot":
			screenshot_requested = true
			screenshot_path = "res://screenshot.png"
		elif arg.begins_with("--screenshot="):
			screenshot_requested = true
			screenshot_path = arg.substr(13).replace("\\", "/")
		elif arg == "--open-ai":
			open_ai_on_start = true
		elif arg == "--open-menu":
			open_menu_on_start = true
		elif arg.begins_with("--font-size="):
			var fs := int(arg.substr(12))
			if fs >= MIN_FONT_SIZE and fs <= MAX_FONT_SIZE:
				font_size_override = fs
		elif arg.begins_with("--content-font-size="):
			var cfs := int(arg.substr(20))
			if cfs >= MIN_CONTENT_FONT_SIZE and cfs <= MAX_CONTENT_FONT_SIZE:
				content_font_override = cfs
		elif arg.begins_with("--port="):
			var pv := int(arg.substr(7))
			if pv > 0 and pv <= 65535:
				core_port = pv

func _setup_camera() -> void:
	cam = Camera2D.new()
	cam.enabled = true
	cam.zoom = Vector2(1.0, 1.0)
	cam.position = Vector2(50.0 * TILE, 50.0 * TILE)
	add_child(cam)
	cam.make_current()

func _setup_daynight_overlay() -> void:
	var layer := CanvasLayer.new()
	layer.layer = 5
	add_child(layer)
	daynight_rect = ColorRect.new()
	daynight_rect.set_anchors_preset(Control.PRESET_FULL_RECT)
	daynight_rect.mouse_filter = Control.MOUSE_FILTER_IGNORE
	daynight_rect.color = Color(0.05, 0.09, 0.22, 0.0)
	layer.add_child(daynight_rect)

func _make_panel_style(bg: Color, border: Color = Color(0.32, 0.36, 0.42, 0.9)) -> StyleBoxFlat:
	var sb := StyleBoxFlat.new()
	sb.bg_color = bg
	sb.border_color = border
	sb.set_border_width_all(1)
	sb.set_corner_radius_all(4)
	sb.content_margin_left = 8
	sb.content_margin_right = 8
	sb.content_margin_top = 6
	sb.content_margin_bottom = 6
	return sb

func _make_bar(fill_color: Color) -> ProgressBar:
	var bar := ProgressBar.new()
	bar.min_value = 0.0
	bar.max_value = 100.0
	bar.value = 50.0
	bar.show_percentage = false
	bar.custom_minimum_size = Vector2(0, 12)
	bar.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	var bg := StyleBoxFlat.new()
	bg.bg_color = Color(0.10, 0.12, 0.15)
	bg.set_corner_radius_all(2)
	var fg := StyleBoxFlat.new()
	fg.bg_color = fill_color
	fg.set_corner_radius_all(2)
	bar.add_theme_stylebox_override("background", bg)
	bar.add_theme_stylebox_override("fill", fg)
	return bar

func _setup_hud() -> void:
	var layer := CanvasLayer.new()
	layer.layer = 10
	add_child(layer)

	var root := Control.new()
	root.set_anchors_preset(Control.PRESET_FULL_RECT)
	root.mouse_filter = Control.MOUSE_FILTER_IGNORE
	root.theme = ui_theme
	layer.add_child(root)

	# --- Top bar ---
	top_panel = PanelContainer.new()
	top_panel.anchor_left = 0.0
	top_panel.anchor_right = 1.0
	top_panel.anchor_top = 0.0
	top_panel.anchor_bottom = 0.0
	top_panel.offset_bottom = TOPBAR_H
	top_panel.add_theme_stylebox_override("panel", _make_panel_style(Color(0.08, 0.10, 0.13, 0.92), Color(0.26, 0.30, 0.36, 0.95)))
	root.add_child(top_panel)

	var top_v := VBoxContainer.new()
	top_v.add_theme_constant_override("separation", 2)
	top_panel.add_child(top_v)

	var row1 := HBoxContainer.new()
	row1.add_theme_constant_override("separation", 8)
	top_v.add_child(row1)

	lbl_status = Label.new()
	lbl_status.text = tr_key("ui.status.connecting")
	row1.add_child(lbl_status)

	lbl_time = Label.new()
	lbl_time.text = "--"
	row1.add_child(lbl_time)

	lbl_tick = Label.new()
	lbl_tick.text = tr_key("ui.hud.tick").format({"tick": 0})
	lbl_tick.add_theme_color_override("font_color", Color(0.75, 0.80, 0.88))
	row1.add_child(lbl_tick)

	lbl_power = Label.new()
	lbl_power.text = ""
	lbl_power.add_theme_color_override("font_color", Color(0.95, 0.84, 0.42))
	row1.add_child(lbl_power)

	var spacer := Control.new()
	spacer.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	row1.add_child(spacer)

	btn_ai = Button.new()
	btn_ai.text = tr_key("ui.hud.btn_ai")
	btn_ai.focus_mode = Control.FOCUS_NONE
	btn_ai.pressed.connect(func() -> void: _open_ai_window(not ai_win.visible))
	row1.add_child(btn_ai)

	btn_menu = Button.new()
	btn_menu.text = tr_key("ui.hud.btn_menu")
	btn_menu.focus_mode = Control.FOCUS_NONE
	btn_menu.pressed.connect(func() -> void: _open_menu_window(not menu_win.visible))
	row1.add_child(btn_menu)

	var btn_font_dec := Button.new()
	btn_font_dec.text = "A-"
	btn_font_dec.focus_mode = Control.FOCUS_NONE
	btn_font_dec.pressed.connect(func() -> void:
		_set_font_size(ui_font_size - 2, false)
		_set_content_font_size(content_font_size - 2, true)
	)
	row1.add_child(btn_font_dec)

	var btn_font_inc := Button.new()
	btn_font_inc.text = "A+"
	btn_font_inc.focus_mode = Control.FOCUS_NONE
	btn_font_inc.pressed.connect(func() -> void:
		_set_font_size(ui_font_size + 2, false)
		_set_content_font_size(content_font_size + 2, true)
	)
	row1.add_child(btn_font_inc)

	var btn_center := Button.new()
	btn_center.text = tr_key("ui.hud.btn_center")
	btn_center.focus_mode = Control.FOCUS_NONE
	btn_center.pressed.connect(center_on_camp)
	row1.add_child(btn_center)

	btn_follow = Button.new()
	btn_follow.text = tr_key("ui.hud.btn_follow")
	btn_follow.focus_mode = Control.FOCUS_NONE
	btn_follow.pressed.connect(toggle_follow)
	row1.add_child(btn_follow)

	for s in SPEEDS:
		var b := Button.new()
		b.text = "⏸" if s == 0 else "%dx" % s
		b.custom_minimum_size = Vector2(36, 0)
		b.focus_mode = Control.FOCUS_NONE
		var sp_val: int = s
		b.pressed.connect(func() -> void: send_speed(sp_val))
		row1.add_child(b)
		speed_buttons[sp_val] = b

	lbl_stock = Label.new()
	lbl_stock.text = tr_key("ui.hud.stock_empty")
	lbl_stock.add_theme_color_override("font_color", Color(0.86, 0.90, 0.84))
	lbl_stock.clip_text = true
	top_v.add_child(lbl_stock)

	# --- Right inspector panel ---
	right_panel = PanelContainer.new()
	right_panel.anchor_left = 1.0
	right_panel.anchor_right = 1.0
	right_panel.anchor_top = 0.0
	right_panel.anchor_bottom = 1.0
	right_panel.offset_left = -PANEL_W
	right_panel.offset_top = TOPBAR_H + 4.0
	right_panel.offset_bottom = -BOTTOM_H - 4.0
	right_panel.add_theme_stylebox_override("panel", _make_panel_style(Color(0.08, 0.10, 0.13, 0.90), Color(0.26, 0.30, 0.36, 0.95)))
	root.add_child(right_panel)

	var scroll := ScrollContainer.new()
	scroll.horizontal_scroll_mode = ScrollContainer.SCROLL_MODE_DISABLED
	right_panel.add_child(scroll)

	var col := VBoxContainer.new()
	col.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	col.add_theme_constant_override("separation", 6)
	scroll.add_child(col)

	var sel_header := Label.new()
	sel_header.text = tr_key("ui.hud.selected_title")
	sel_header.add_theme_color_override("font_color", Color(0.95, 0.82, 0.42))
	col.add_child(sel_header)

	lbl_sel_name = Label.new()
	lbl_sel_name.text = tr_key("ui.hud.no_pawn")
	lbl_sel_name.add_theme_font_size_override("font_size", 16)
	col.add_child(lbl_sel_name)

	lbl_sel_meta = Label.new()
	lbl_sel_meta.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
	lbl_sel_meta.add_theme_color_override("font_color", Color(0.70, 0.76, 0.84))
	col.add_child(lbl_sel_meta)

	lbl_sel_job = Label.new()
	lbl_sel_job.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
	col.add_child(lbl_sel_job)

	var needs_grid := GridContainer.new()
	needs_grid.columns = 3
	needs_grid.add_theme_constant_override("h_separation", 6)
	needs_grid.add_theme_constant_override("v_separation", 4)
	col.add_child(needs_grid)

	var l_h := Label.new(); l_h.text = tr_key("ui.hud.need_hunger"); needs_grid.add_child(l_h)
	bar_hunger = _make_bar(Color(0.84, 0.56, 0.28)); needs_grid.add_child(bar_hunger)
	lbl_hunger_val = Label.new(); lbl_hunger_val.custom_minimum_size = Vector2(28, 0); lbl_hunger_val.horizontal_alignment = HORIZONTAL_ALIGNMENT_RIGHT; needs_grid.add_child(lbl_hunger_val)

	var l_s := Label.new(); l_s.text = tr_key("ui.hud.need_sleep"); needs_grid.add_child(l_s)
	bar_sleep = _make_bar(Color(0.38, 0.62, 0.90)); needs_grid.add_child(bar_sleep)
	lbl_sleep_val = Label.new(); lbl_sleep_val.custom_minimum_size = Vector2(28, 0); lbl_sleep_val.horizontal_alignment = HORIZONTAL_ALIGNMENT_RIGHT; needs_grid.add_child(lbl_sleep_val)

	var l_m := Label.new(); l_m.text = tr_key("ui.hud.need_mood"); needs_grid.add_child(l_m)
	bar_mood = _make_bar(Color(0.46, 0.78, 0.48)); needs_grid.add_child(bar_mood)
	lbl_mood_val = Label.new(); lbl_mood_val.custom_minimum_size = Vector2(28, 0); lbl_mood_val.horizontal_alignment = HORIZONTAL_ALIGNMENT_RIGHT; needs_grid.add_child(lbl_mood_val)

	col.add_child(HSeparator.new())

	var dir_header := Label.new()
	dir_header.text = tr_key("ui.hud.direction_title")
	dir_header.add_theme_color_override("font_color", Color(0.76, 0.66, 0.96))
	col.add_child(dir_header)

	lbl_sel_dir = Label.new()
	lbl_sel_dir.text = tr_key("ui.hud.direction_none")
	lbl_sel_dir.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
	lbl_sel_dir.add_theme_font_size_override("font_size", 12)
	col.add_child(lbl_sel_dir)

	lbl_sel_dir_meta = Label.new()
	lbl_sel_dir_meta.text = ""
	lbl_sel_dir_meta.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
	lbl_sel_dir_meta.add_theme_font_size_override("font_size", 11)
	lbl_sel_dir_meta.add_theme_color_override("font_color", Color(0.72, 0.76, 0.84))
	col.add_child(lbl_sel_dir_meta)

	var dir_btns := HBoxContainer.new()
	dir_btns.add_theme_constant_override("separation", 6)
	col.add_child(dir_btns)

	btn_ai_pawn = Button.new()
	btn_ai_pawn.text = tr_key("ui.hud.ai_update_pawn")
	btn_ai_pawn.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	btn_ai_pawn.focus_mode = Control.FOCUS_NONE
	btn_ai_pawn.pressed.connect(func() -> void: _on_ai_manual(false))
	dir_btns.add_child(btn_ai_pawn)

	btn_clear_dir = Button.new()
	btn_clear_dir.text = tr_key("ui.hud.clear_direction")
	btn_clear_dir.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	btn_clear_dir.focus_mode = Control.FOCUS_NONE
	btn_clear_dir.pressed.connect(func() -> void: send_clear_direction(selected))
	dir_btns.add_child(btn_clear_dir)

	col.add_child(HSeparator.new())

	var ord_header := Label.new()
	ord_header.text = tr_key("ui.hud.orders_title")
	ord_header.add_theme_color_override("font_color", Color(0.75, 0.85, 0.95))
	col.add_child(ord_header)

	var act_grid := GridContainer.new()
	act_grid.columns = 2
	act_grid.add_theme_constant_override("h_separation", 6)
	act_grid.add_theme_constant_override("v_separation", 4)
	col.add_child(act_grid)

	for a in ACTIONS:
		var ab := Button.new()
		ab.text = tr_key(a.key)
		ab.tooltip_text = a.id
		ab.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		ab.focus_mode = Control.FOCUS_NONE
		var aid: String = a.id
		ab.pressed.connect(func() -> void: send_intent(aid))
		act_grid.add_child(ab)
		action_buttons.append(ab)

	col.add_child(HSeparator.new())

	var pawns_header := Label.new()
	pawns_header.text = tr_key("ui.hud.pawns_title")
	pawns_header.add_theme_color_override("font_color", Color(0.75, 0.85, 0.95))
	col.add_child(pawns_header)

	pawn_list_box = VBoxContainer.new()
	pawn_list_box.add_theme_constant_override("separation", 3)
	col.add_child(pawn_list_box)

	col.add_child(HSeparator.new())

	var soc_header := Label.new()
	soc_header.text = tr_key("ui.hud.social_title")
	soc_header.add_theme_color_override("font_color", Color(0.68, 0.88, 0.96))
	col.add_child(soc_header)

	social_label = Label.new()
	social_label.text = tr_key("ui.hud.social_empty")
	social_label.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
	social_label.add_theme_color_override("font_color", Color(0.90, 0.94, 0.98))
	col.add_child(social_label)

	col.add_child(HSeparator.new())

	var ev_header := Label.new()
	ev_header.text = tr_key("ui.hud.events")
	ev_header.add_theme_color_override("font_color", Color(0.75, 0.85, 0.95))
	col.add_child(ev_header)

	events_label = Label.new()
	events_label.text = tr_key("ui.hud.events_empty")
	events_label.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
	events_label.add_theme_font_size_override("font_size", 12)
	events_label.add_theme_color_override("font_color", Color(0.82, 0.84, 0.88))
	col.add_child(events_label)

	# --- Bottom controls hint ---
	bottom_panel = PanelContainer.new()
	bottom_panel.anchor_left = 0.0
	bottom_panel.anchor_right = 1.0
	bottom_panel.anchor_top = 1.0
	bottom_panel.anchor_bottom = 1.0
	bottom_panel.offset_top = -BOTTOM_H
	bottom_panel.mouse_filter = Control.MOUSE_FILTER_IGNORE
	bottom_panel.add_theme_stylebox_override("panel", _make_panel_style(Color(0.06, 0.08, 0.11, 0.88), Color(0.22, 0.25, 0.30, 0.9)))
	root.add_child(bottom_panel)

	hint_label = Label.new()
	hint_label.text = tr_key("ui.hud.controls")
	hint_label.add_theme_font_size_override("font_size", 12)
	hint_label.add_theme_color_override("font_color", Color(0.72, 0.78, 0.84))
	hint_label.clip_text = true
	bottom_panel.add_child(hint_label)

	_setup_ai_window(root)
	_setup_menu_window(root)

func _setup_ai_window(root: Control) -> void:
	ai_win = PanelContainer.new()
	ai_win.visible = false
	ai_win.anchor_left = 0.5
	ai_win.anchor_right = 0.5
	ai_win.anchor_top = 0.5
	ai_win.anchor_bottom = 0.5
	ai_win.grow_horizontal = Control.GROW_DIRECTION_BOTH
	ai_win.grow_vertical = Control.GROW_DIRECTION_BOTH
	ai_win.custom_minimum_size = Vector2(510, 0)
	var style := _make_panel_style(Color(0.09, 0.11, 0.15, 0.97), Color(0.45, 0.52, 0.64, 0.98))
	style.content_margin_left = 14
	style.content_margin_right = 14
	style.content_margin_top = 12
	style.content_margin_bottom = 12
	ai_win.add_theme_stylebox_override("panel", style)
	root.add_child(ai_win)

	var v := VBoxContainer.new()
	v.add_theme_constant_override("separation", 8)
	ai_win.add_child(v)

	lbl_ai_title = Label.new()
	lbl_ai_title.text = tr_key("ui.ai.title")
	lbl_ai_title.add_theme_font_size_override("font_size", 16)
	lbl_ai_title.add_theme_color_override("font_color", Color(0.95, 0.84, 0.44))
	v.add_child(lbl_ai_title)

	chk_ai_enabled = CheckBox.new()
	chk_ai_enabled.text = tr_key("ui.ai.enable")
	v.add_child(chk_ai_enabled)

	var grid := GridContainer.new()
	grid.columns = 2
	grid.add_theme_constant_override("h_separation", 10)
	grid.add_theme_constant_override("v_separation", 6)
	v.add_child(grid)

	var l_ep := Label.new(); l_ep.text = tr_key("ui.ai.endpoint"); grid.add_child(l_ep)
	edt_ai_endpoint = LineEdit.new()
	edt_ai_endpoint.placeholder_text = "http://localhost:11434/v1"
	edt_ai_endpoint.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	grid.add_child(edt_ai_endpoint)

	var l_mod := Label.new(); l_mod.text = tr_key("ui.ai.model"); grid.add_child(l_mod)
	edt_ai_model = LineEdit.new()
	edt_ai_model.placeholder_text = tr_key("ui.ai.model_ph")
	edt_ai_model.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	grid.add_child(edt_ai_model)

	var l_key := Label.new(); l_key.text = tr_key("ui.ai.api_key"); grid.add_child(l_key)
	edt_ai_key = LineEdit.new()
	edt_ai_key.secret = true
	edt_ai_key.placeholder_text = tr_key("ui.ai.api_key_ph")
	edt_ai_key.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	grid.add_child(edt_ai_key)

	var l_to := Label.new(); l_to.text = tr_key("ui.ai.timeout"); grid.add_child(l_to)
	spin_ai_timeout = SpinBox.new()
	spin_ai_timeout.min_value = 1000
	spin_ai_timeout.max_value = 120000
	spin_ai_timeout.step = 1000
	spin_ai_timeout.value = 30000
	spin_ai_timeout.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	grid.add_child(spin_ai_timeout)

	var btn_row := HBoxContainer.new()
	btn_row.add_theme_constant_override("separation", 6)
	v.add_child(btn_row)

	var b_save := Button.new()
	b_save.text = tr_key("ui.ai.save")
	b_save.focus_mode = Control.FOCUS_NONE
	b_save.pressed.connect(_on_ai_save)
	btn_row.add_child(b_save)

	var b_test := Button.new()
	b_test.text = tr_key("ui.ai.test")
	b_test.focus_mode = Control.FOCUS_NONE
	b_test.pressed.connect(_on_ai_test)
	btn_row.add_child(b_test)

	var b_sel := Button.new()
	b_sel.text = tr_key("ui.ai.update_sel")
	b_sel.focus_mode = Control.FOCUS_NONE
	b_sel.pressed.connect(func() -> void: _on_ai_manual(false))
	btn_row.add_child(b_sel)

	var b_all := Button.new()
	b_all.text = tr_key("ui.ai.update_all")
	b_all.focus_mode = Control.FOCUS_NONE
	b_all.pressed.connect(func() -> void: _on_ai_manual(true))
	btn_row.add_child(b_all)

	lbl_ai_status = Label.new()
	lbl_ai_status.text = ""
	lbl_ai_status.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
	lbl_ai_status.add_theme_color_override("font_color", Color(0.75, 0.90, 0.80))
	v.add_child(lbl_ai_status)

	lbl_ai_info = Label.new()
	lbl_ai_info.text = tr_key("ui.ai.pending_info").format({"pending": 0, "last": tr_key("ui.ai.none")})
	lbl_ai_info.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
	lbl_ai_info.add_theme_font_size_override("font_size", 12)
	lbl_ai_info.add_theme_color_override("font_color", Color(0.78, 0.82, 0.88))
	v.add_child(lbl_ai_info)

	lbl_ai_hint = Label.new()
	lbl_ai_hint.text = tr_key("ui.ai.hint")
	lbl_ai_hint.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
	lbl_ai_hint.add_theme_font_size_override("font_size", 12)
	lbl_ai_hint.add_theme_color_override("font_color", Color(0.68, 0.74, 0.80))
	v.add_child(lbl_ai_hint)

	var foot := HBoxContainer.new()
	foot.alignment = BoxContainer.ALIGNMENT_END
	v.add_child(foot)

	var b_close := Button.new()
	b_close.text = tr_key("ui.ai.close")
	b_close.focus_mode = Control.FOCUS_NONE
	b_close.pressed.connect(func() -> void: _open_ai_window(false))
	foot.add_child(b_close)

	_fill_ai_form()

func _setup_menu_window(root: Control) -> void:
	menu_win = PanelContainer.new()
	menu_win.visible = false
	menu_win.anchor_left = 0.5
	menu_win.anchor_right = 0.5
	menu_win.anchor_top = 0.5
	menu_win.anchor_bottom = 0.5
	menu_win.grow_horizontal = Control.GROW_DIRECTION_BOTH
	menu_win.grow_vertical = Control.GROW_DIRECTION_BOTH
	menu_win.custom_minimum_size = Vector2(430, 0)
	var style := _make_panel_style(Color(0.09, 0.11, 0.15, 0.97), Color(0.45, 0.52, 0.64, 0.98))
	style.content_margin_left = 14
	style.content_margin_right = 14
	style.content_margin_top = 12
	style.content_margin_bottom = 12
	menu_win.add_theme_stylebox_override("panel", style)
	root.add_child(menu_win)

	var v := VBoxContainer.new()
	v.add_theme_constant_override("separation", 10)
	menu_win.add_child(v)

	lbl_menu_title = Label.new()
	lbl_menu_title.text = tr_key("ui.menu.title")
	lbl_menu_title.add_theme_color_override("font_color", Color(0.95, 0.84, 0.44))
	v.add_child(lbl_menu_title)

	var sz_lbl := Label.new()
	sz_lbl.text = tr_key("ui.menu.font_size")
	v.add_child(sz_lbl)

	var ctrl_row := HBoxContainer.new()
	ctrl_row.add_theme_constant_override("separation", 10)
	v.add_child(ctrl_row)

	slider_font_size = HSlider.new()
	slider_font_size.min_value = MIN_FONT_SIZE
	slider_font_size.max_value = MAX_FONT_SIZE
	slider_font_size.step = 1
	slider_font_size.value = ui_font_size
	slider_font_size.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	slider_font_size.value_changed.connect(func(val: float) -> void:
		if not _syncing_font_controls:
			_set_font_size(int(round(val)), true)
	)
	ctrl_row.add_child(slider_font_size)

	spin_font_size = SpinBox.new()
	spin_font_size.min_value = MIN_FONT_SIZE
	spin_font_size.max_value = MAX_FONT_SIZE
	spin_font_size.step = 1
	spin_font_size.value = ui_font_size
	spin_font_size.value_changed.connect(func(val: float) -> void:
		if not _syncing_font_controls:
			_set_font_size(int(round(val)), true)
	)
	ctrl_row.add_child(spin_font_size)

	var preset_row := HBoxContainer.new()
	preset_row.add_theme_constant_override("separation", 6)
	v.add_child(preset_row)

	var presets := [
		{"key": "ui.menu.preset_sm", "sz": 14},
		{"key": "ui.menu.preset_md", "sz": 16},
		{"key": "ui.menu.preset_lg", "sz": 20},
		{"key": "ui.menu.preset_xl", "sz": 24},
	]
	for pr in presets:
		var pb := Button.new()
		pb.text = tr_key(pr.key)
		pb.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		pb.focus_mode = Control.FOCUS_NONE
		var psz: int = pr.sz
		pb.pressed.connect(func() -> void: _set_font_size(psz, true))
		preset_row.add_child(pb)

	v.add_child(HSeparator.new())

	var csz_lbl := Label.new()
	csz_lbl.text = tr_key("ui.menu.content_font_size")
	v.add_child(csz_lbl)

	var cctrl_row := HBoxContainer.new()
	cctrl_row.add_theme_constant_override("separation", 10)
	v.add_child(cctrl_row)

	slider_content_font_size = HSlider.new()
	slider_content_font_size.min_value = MIN_CONTENT_FONT_SIZE
	slider_content_font_size.max_value = MAX_CONTENT_FONT_SIZE
	slider_content_font_size.step = 1
	slider_content_font_size.value = content_font_size
	slider_content_font_size.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	slider_content_font_size.value_changed.connect(func(val: float) -> void:
		if not _syncing_font_controls:
			_set_content_font_size(int(round(val)), true)
	)
	cctrl_row.add_child(slider_content_font_size)

	spin_content_font_size = SpinBox.new()
	spin_content_font_size.min_value = MIN_CONTENT_FONT_SIZE
	spin_content_font_size.max_value = MAX_CONTENT_FONT_SIZE
	spin_content_font_size.step = 1
	spin_content_font_size.value = content_font_size
	spin_content_font_size.value_changed.connect(func(val: float) -> void:
		if not _syncing_font_controls:
			_set_content_font_size(int(round(val)), true)
	)
	cctrl_row.add_child(spin_content_font_size)

	var cpreset_row := HBoxContainer.new()
	cpreset_row.add_theme_constant_override("separation", 6)
	v.add_child(cpreset_row)

	var cpresets := [
		{"key": "ui.menu.c_preset_sm", "sz": 12},
		{"key": "ui.menu.preset_md", "sz": 16},
		{"key": "ui.menu.preset_lg", "sz": 20},
		{"key": "ui.menu.preset_xl", "sz": 24},
	]
	for pr in cpresets:
		var cpb := Button.new()
		cpb.text = tr_key(pr.key)
		cpb.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		cpb.focus_mode = Control.FOCUS_NONE
		var cpsz: int = pr.sz
		cpb.pressed.connect(func() -> void: _set_content_font_size(cpsz, true))
		cpreset_row.add_child(cpb)

	lbl_menu_hint = Label.new()
	lbl_menu_hint.text = tr_key("ui.menu.hint")
	lbl_menu_hint.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
	lbl_menu_hint.add_theme_color_override("font_color", Color(0.68, 0.74, 0.80))
	v.add_child(lbl_menu_hint)

	var foot := HBoxContainer.new()
	foot.add_theme_constant_override("separation", 8)
	foot.alignment = BoxContainer.ALIGNMENT_END
	v.add_child(foot)

	var b_reset := Button.new()
	b_reset.text = tr_key("ui.menu.reset")
	b_reset.focus_mode = Control.FOCUS_NONE
	b_reset.pressed.connect(func() -> void:
		_set_font_size(DEFAULT_FONT_SIZE, false)
		_set_content_font_size(DEFAULT_CONTENT_FONT_SIZE, true)
	)
	foot.add_child(b_reset)

	var b_close := Button.new()
	b_close.text = tr_key("ui.menu.close")
	b_close.focus_mode = Control.FOCUS_NONE
	b_close.pressed.connect(func() -> void: _open_menu_window(false))
	foot.add_child(b_close)

func _load_ai_settings() -> void:
	if not FileAccess.file_exists(AI_SETTINGS_PATH):
		return
	var f := FileAccess.open(AI_SETTINGS_PATH, FileAccess.READ)
	if not f:
		return
	var parsed = JSON.parse_string(f.get_as_text())
	if parsed is Dictionary:
		for k in ["enabled", "endpoint", "model", "api_key", "timeout_ms", "temperature"]:
			if parsed.has(k):
				ai_settings[k] = parsed[k]
		ai_settings_loaded = true

func _save_ai_settings_disk() -> void:
	var f := FileAccess.open(AI_SETTINGS_PATH, FileAccess.WRITE)
	if f:
		f.store_string(JSON.stringify(ai_settings, "  "))

func _fill_ai_form() -> void:
	if not chk_ai_enabled:
		return
	chk_ai_enabled.button_pressed = bool(ai_settings.get("enabled", false))
	edt_ai_endpoint.text = str(ai_settings.get("endpoint", "http://localhost:11434/v1"))
	edt_ai_model.text = str(ai_settings.get("model", ""))
	edt_ai_key.text = str(ai_settings.get("api_key", ""))
	spin_ai_timeout.value = clampf(float(ai_settings.get("timeout_ms", 30000)), 1000.0, 120000.0)

func _read_ai_form() -> Dictionary:
	ai_settings = {
		"enabled": chk_ai_enabled.button_pressed,
		"endpoint": edt_ai_endpoint.text.strip_edges(),
		"model": edt_ai_model.text.strip_edges(),
		"api_key": edt_ai_key.text,
		"timeout_ms": clampi(int(spin_ai_timeout.value), 1000, 120000),
		"temperature": 0.7,
	}
	return ai_settings

func _open_ai_window(show_win: bool) -> void:
	if not ai_win:
		return
	if show_win and menu_win:
		menu_win.visible = false
	ai_win.visible = show_win
	if show_win:
		_fill_ai_form()
		hud_dirty = true
	else:
		var fo := get_viewport().gui_get_focus_owner()
		if fo:
			fo.release_focus()

func _open_menu_window(show_win: bool) -> void:
	if not menu_win:
		return
	if show_win and ai_win:
		ai_win.visible = false
	menu_win.visible = show_win
	if not show_win:
		var fo := get_viewport().gui_get_focus_owner()
		if fo:
			fo.release_focus()

func _is_typing_focus() -> bool:
	if (ai_win and ai_win.visible) or (menu_win and menu_win.visible):
		return true
	var fo := get_viewport().gui_get_focus_owner()
	return (fo is LineEdit) or (fo is TextEdit) or (fo is SpinBox)

func _send_json_line(d: Dictionary) -> bool:
	if peer.get_status() != StreamPeerTCP.STATUS_CONNECTED:
		return false
	var payload := JSON.stringify(d) + "\n"
	peer.put_data(payload.to_utf8_buffer())
	return true

func _on_ai_save() -> void:
	var cfg := _read_ai_form()
	_save_ai_settings_disk()
	ai_settings_loaded = true
	if not _send_json_line({"type": "ai_config", "config": cfg}):
		lbl_ai_status.text = tr_key("ui.ai.offline")
		lbl_ai_status.add_theme_color_override("font_color", Color(0.95, 0.55, 0.45))
		return
	lbl_ai_status.text = tr_key("ui.ai.saving")
	lbl_ai_status.add_theme_color_override("font_color", Color(0.95, 0.84, 0.42))

func _on_ai_test() -> void:
	var cfg := _read_ai_form()
	if not _send_json_line({"type": "ai_test", "config": cfg}):
		lbl_ai_status.text = tr_key("ui.ai.offline")
		lbl_ai_status.add_theme_color_override("font_color", Color(0.95, 0.55, 0.45))
		return
	lbl_ai_status.text = tr_key("ui.ai.testing")
	lbl_ai_status.add_theme_color_override("font_color", Color(0.95, 0.84, 0.42))

func _on_ai_manual(update_all: bool) -> void:
	if not update_all and _find_pawn(selected).is_empty():
		lbl_ai_status.text = tr_key("ui.ai.select_first")
		return
	var cfg := _read_ai_form()
	_save_ai_settings_disk()
	ai_settings_loaded = true
	if not _send_json_line({"type": "ai_config", "config": cfg}):
		lbl_ai_status.text = tr_key("ui.ai.offline")
		lbl_ai_status.add_theme_color_override("font_color", Color(0.95, 0.55, 0.45))
		return
	var target = null if update_all else selected
	_send_json_line({"type": "ai_manual", "pawn_id": target})

func send_clear_direction(pid: int) -> void:
	_send_json_line({"type": "clear_direction", "pawn_id": pid})

func _handle_ai_reply(v: Dictionary) -> void:
	var op := str(v.get("op", ""))
	var ok := bool(v.get("ok", false))
	var err := str(v.get("error", "unknown"))
	if not lbl_ai_status:
		return
	match op:
		"config":
			if ok:
				var res = v.get("result", {})
				var en := bool(res.get("enabled", ai_settings.get("enabled", false))) if res is Dictionary else bool(ai_settings.get("enabled", false))
				var ep := str(res.get("endpoint", ai_settings.get("endpoint", ""))) if res is Dictionary else str(ai_settings.get("endpoint", ""))
				var md := str(res.get("model", ai_settings.get("model", ""))) if res is Dictionary else str(ai_settings.get("model", ""))
				if md == "": md = tr_key("ui.ai.no_model")
				lbl_ai_status.text = tr_key("ui.ai.saved").format({
					"state": tr_key("ui.ai.state_on" if en else "ui.ai.state_off"),
					"endpoint": ep,
					"model": md,
				})
				lbl_ai_status.add_theme_color_override("font_color", Color(0.50, 0.90, 0.58))
			else:
				lbl_ai_status.text = tr_key("ui.ai.save_fail").format({"error": err})
				lbl_ai_status.add_theme_color_override("font_color", Color(0.95, 0.50, 0.45))
		"test":
			if ok:
				var models_v = v.get("models", [])
				var names: Array[String] = []
				if models_v is Array:
					for m in models_v:
						names.append(str(m))
				var joined := ", ".join(names) if not names.is_empty() else tr_key("ui.ai.test_empty")
				lbl_ai_status.text = tr_key("ui.ai.test_ok").format({"models": joined})
				lbl_ai_status.add_theme_color_override("font_color", Color(0.50, 0.90, 0.58))
			else:
				lbl_ai_status.text = tr_key("ui.ai.test_fail").format({"error": err})
				lbl_ai_status.add_theme_color_override("font_color", Color(0.95, 0.50, 0.45))
		"manual":
			if ok:
				var res = v.get("result", {})
				var cnt := int(res.get("queued", 1)) if res is Dictionary else 1
				lbl_ai_status.text = tr_key("ui.ai.queued").format({"count": cnt})
				lbl_ai_status.add_theme_color_override("font_color", Color(0.50, 0.90, 0.58))
			else:
				lbl_ai_status.text = tr_key("ui.ai.queue_fail").format({"error": err})
				lbl_ai_status.add_theme_color_override("font_color", Color(0.95, 0.50, 0.45))
	hud_dirty = true

func _load_fallback_snapshot() -> void:
	var f := FileAccess.open("res://snapshot.json", FileAccess.READ)
	if f:
		var parsed = JSON.parse_string(f.get_as_text())
		if parsed is Dictionary:
			_apply_snapshot(parsed, false)

func _apply_snapshot(v: Dictionary, is_live: bool) -> void:
	snap = v
	if is_live:
		live_snapshot_received = true
		if v.has("speed"):
			current_speed = int(v.speed)
			if current_speed > 0:
				last_nonzero_speed = current_speed
	var w := int(snap.get("w", 0))
	var h := int(snap.get("h", 0))
	if w > 0 and h > 0:
		var sz := Vector2i(w, h)
		if (not centered_once) or (sz != last_map_size):
			last_map_size = sz
			centered_once = true
			center_on_camp()
	var pawns: Array = snap.get("pawns", [])
	if not pawns.is_empty():
		var found := false
		for p in pawns:
			if int(p.get("id", -1)) == selected:
				found = true
				break
		if not found:
			selected = int(pawns[0].get("id", 0))
	hud_dirty = true
	queue_redraw()

func center_on_camp() -> void:
	var pawns: Array = snap.get("pawns", [])
	if not pawns.is_empty():
		var sum := Vector2.ZERO
		var cnt := 0
		for p in pawns:
			sum += Vector2(float(p.get("x", 0)) + 0.5, float(p.get("y", 0)) + 0.5) * TILE
			cnt += 1
		if cnt > 0:
			cam.position = sum / float(cnt)
			queue_redraw()
			return
	var w := float(snap.get("w", 100))
	var h := float(snap.get("h", 100))
	cam.position = Vector2(w * 0.5, h * 0.5) * TILE
	queue_redraw()

func toggle_follow() -> void:
	follow_selected = not follow_selected
	hud_dirty = true

func _try_connect() -> void:
	if peer.get_status() != StreamPeerTCP.STATUS_NONE:
		peer.disconnect_from_host()
	var err := peer.connect_to_host(CORE_HOST, core_port)
	if err != OK:
		live_connected = false

func _pick_free_port() -> int:
	var ports: Array[int] = [core_port, 17778, 17779, 17780, 17781, 17782, 27777, 27778]
	for p in ports:
		var srv := TCPServer.new()
		if srv.listen(p, CORE_HOST) == OK:
			srv.stop()
			return p
	return core_port

func _maybe_spawn_core() -> void:
	if core_spawned:
		return
	core_spawned = true
	var candidates: Array[String] = []
	var exe_dir := OS.get_executable_path().get_base_dir()
	candidates.append(exe_dir.path_join("nuwa-core-serve.exe"))
	var proj_dir := ProjectSettings.globalize_path("res://")
	candidates.append(proj_dir.path_join("../core/target/release/serve.exe").simplify_path())
	candidates.append(proj_dir.path_join("../core/target/debug/serve.exe").simplify_path())
	for c in candidates:
		if FileAccess.file_exists(c):
			core_port = _pick_free_port()
			var pid := OS.create_process(c, PackedStringArray([str(core_port)]), false)
			if pid > 0:
				core_pid = pid
				print("Launched nuwa-core server (pid %d) on %s:%d: %s" % [core_pid, CORE_HOST, core_port, c])
				return

func _cleanup_core() -> void:
	if core_pid > 0:
		OS.kill(core_pid)
		core_pid = -1

func _notification(what: int) -> void:
	if what == NOTIFICATION_WM_CLOSE_REQUEST:
		_cleanup_core()
		get_tree().quit()

func _exit_tree() -> void:
	_cleanup_core()

func send_intent(action_id: String) -> void:
	if peer.get_status() == StreamPeerTCP.STATUS_CONNECTED:
		var payload := JSON.stringify({"type": "intent", "pawn_id": selected, "action_id": action_id}) + "\n"
		peer.put_data(payload.to_utf8_buffer())

func send_speed(v: int) -> void:
	current_speed = v
	if v > 0:
		last_nonzero_speed = v
	hud_dirty = true
	if peer.get_status() == StreamPeerTCP.STATUS_CONNECTED:
		var payload := JSON.stringify({"type": "speed", "value": v}) + "\n"
		peer.put_data(payload.to_utf8_buffer())

func _process(delta: float) -> void:
	elapsed_total += delta

	# Poll TCP stream
	peer.poll()
	var st := peer.get_status()
	if st == StreamPeerTCP.STATUS_CONNECTED:
		if not live_connected:
			live_connected = true
			hud_dirty = true
			if ai_settings_loaded and not ai_config_synced:
				ai_config_synced = true
				_send_json_line({"type": "ai_config", "config": ai_settings})
		var n := peer.get_available_bytes()
		if n > 0:
			buf += peer.get_utf8_string(n)
			var lines := buf.split("\n")
			buf = lines[lines.size() - 1]
			var latest: Dictionary = {}
			for i in range(lines.size() - 1):
				var line := lines[i].strip_edges()
				if line != "":
					var v = JSON.parse_string(line)
					if v is Dictionary:
						var msg_t := str(v.get("type", ""))
						if msg_t == "snapshot":
							latest = v
						elif msg_t == "ai_reply":
							_handle_ai_reply(v)
			if not latest.is_empty():
				_apply_snapshot(latest, true)
	else:
		if live_connected:
			live_connected = false
			ai_config_synced = false
			hud_dirty = true
		if not core_spawned:
			conn_wait_timer += delta
			if conn_wait_timer >= 0.4:
				_maybe_spawn_core()
				reconnect_timer = 0.0
		reconnect_timer += delta
		if st == StreamPeerTCP.STATUS_NONE or st == StreamPeerTCP.STATUS_ERROR:
			if reconnect_timer >= 0.5:
				reconnect_timer = 0.0
				_try_connect()

	# Keyboard camera pan (disabled while typing or AI modal open)
	var move := Vector2.ZERO
	if not _is_typing_focus():
		if Input.is_key_pressed(KEY_W) or Input.is_key_pressed(KEY_UP):
			move.y -= 1.0
		if Input.is_key_pressed(KEY_S) or Input.is_key_pressed(KEY_DOWN):
			move.y += 1.0
		if Input.is_key_pressed(KEY_A) or Input.is_key_pressed(KEY_LEFT):
			move.x -= 1.0
		if Input.is_key_pressed(KEY_D) or Input.is_key_pressed(KEY_RIGHT):
			move.x += 1.0
	if move != Vector2.ZERO:
		follow_selected = false
		cam.position += move.normalized() * PAN_SPEED * delta / cam.zoom.x
		queue_redraw()
		hud_dirty = true
	elif follow_selected:
		var sp := _find_pawn(selected)
		if not sp.is_empty():
			var target := Vector2(float(sp.get("x", 0)) + 0.5, float(sp.get("y", 0)) + 0.5) * TILE
			cam.position = cam.position.lerp(target, clampf(delta * 8.0, 0.0, 1.0))
			queue_redraw()

	# Keep camera inside reasonable bounds around map
	var mw := float(snap.get("w", 100)) * TILE
	var mh := float(snap.get("h", 100)) * TILE
	cam.position.x = clampf(cam.position.x, -TILE * 4.0, mw + TILE * 4.0)
	cam.position.y = clampf(cam.position.y, -TILE * 4.0, mh + TILE * 4.0)

	# Day/night tint overlay
	var t = snap.get("time", null)
	if t is Dictionary:
		var dl := clampf(float(t.get("daylight", 1.0)), 0.0, 1.0)
		daynight_rect.color = Color(0.05, 0.09, 0.24, (1.0 - dl) * 0.42)
	else:
		daynight_rect.color = Color(0.05, 0.09, 0.24, 0.0)

	if hud_dirty or int(snap.get("tick", -1)) != last_hud_tick:
		_refresh_hud()
		hud_dirty = false
		last_hud_tick = int(snap.get("tick", -1))

	# Automated screenshot verification
	if screenshot_requested:
		if screenshot_countdown < 0 and (live_snapshot_received or elapsed_total >= 4.0):
			screenshot_countdown = 2
		elif screenshot_countdown > 0:
			screenshot_countdown -= 1
			if screenshot_countdown == 0:
				await RenderingServer.frame_post_draw
				get_viewport().get_texture().get_image().save_png(screenshot_path)
				_cleanup_core()
				get_tree().quit()

func _find_pawn(pid: int) -> Dictionary:
	for p in snap.get("pawns", []):
		if p is Dictionary and int(p.get("id", -1)) == pid:
			return p
	return {}

func _refresh_hud() -> void:
	# Status
	if live_connected:
		lbl_status.text = tr_key("ui.status.connected")
		lbl_status.add_theme_color_override("font_color", Color(0.45, 0.90, 0.55))
	elif not core_spawned or peer.get_status() == StreamPeerTCP.STATUS_CONNECTING:
		lbl_status.text = tr_key("ui.status.connecting")
		lbl_status.add_theme_color_override("font_color", Color(0.95, 0.80, 0.38))
	else:
		lbl_status.text = tr_key("ui.status.offline")
		lbl_status.add_theme_color_override("font_color", Color(0.85, 0.55, 0.45))

	# Time / tick / power
	var t = snap.get("time", null)
	if t is Dictionary:
		var phase_raw := str(t.get("phase", "day"))
		var phase_label := tr_key("ui.phase." + phase_raw)
		if phase_label == "ui.phase." + phase_raw:
			phase_label = phase_raw
		lbl_time.text = tr_key("ui.hud.time").format({
			"day": int(t.get("day", 1)),
			"hour": "%02d" % int(t.get("hour", 6)),
			"phase": phase_label,
		})
	else:
		lbl_time.text = ""
	lbl_tick.text = tr_key("ui.hud.tick").format({"tick": int(snap.get("tick", 0))})

	var pw = snap.get("power", null)
	if pw is Dictionary:
		lbl_power.text = tr_key("ui.hud.power").format({
			"gen": int(pw.get("gen", 0)),
			"use": int(pw.get("use", 0)),
			"stored": int(pw.get("stored", 0)),
			"cap": int(pw.get("cap", 200)),
		})
	else:
		lbl_power.text = ""

	# Stock summary
	var stock = snap.get("stock", {})
	if stock is Dictionary and not stock.is_empty():
		var parts: Array[String] = []
		var keys: Array = stock.keys()
		keys.sort()
		for k in keys:
			parts.append("%s: %d" % [str(k), int(stock[k])])
		lbl_stock.text = tr_key("ui.hud.stock_title") + " " + "  |  ".join(parts)
	else:
		lbl_stock.text = tr_key("ui.hud.stock_empty")

	# Follow, AI & speed buttons
	btn_follow.text = tr_key("ui.hud.btn_following" if follow_selected else "ui.hud.btn_follow")
	var ai_obj = snap.get("ai", null)
	var ai_enabled_now := false
	if ai_obj is Dictionary:
		var ai_cfg = ai_obj.get("config", null)
		if ai_cfg is Dictionary:
			ai_enabled_now = bool(ai_cfg.get("enabled", false))
	if btn_ai:
		btn_ai.text = tr_key("ui.hud.btn_ai_on" if ai_enabled_now else "ui.hud.btn_ai")
		if ai_enabled_now:
			btn_ai.add_theme_color_override("font_color", Color(0.45, 0.92, 0.56))
		else:
			btn_ai.remove_theme_color_override("font_color")
	if lbl_ai_info and ai_obj is Dictionary:
		var pending := int(ai_obj.get("pending", 0))
		var audit_v = ai_obj.get("audit", [])
		var last_txt := tr_key("ui.ai.none")
		if audit_v is Array and not audit_v.is_empty() and audit_v[0] is Dictionary:
			var a0: Dictionary = audit_v[0]
			last_txt = "%s %s %s" % [str(a0.get("status", "")), str(a0.get("reason", "")), str(a0.get("goal", ""))]
		lbl_ai_info.text = tr_key("ui.ai.pending_info").format({"pending": pending, "last": last_txt})
	for sp_val in speed_buttons.keys():
		var b: Button = speed_buttons[sp_val]
		if sp_val == current_speed:
			b.add_theme_color_override("font_color", Color(1.0, 0.88, 0.35))
		else:
			b.remove_theme_color_override("font_color")

	# Action buttons enabled state
	for ab in action_buttons:
		ab.disabled = not live_connected
	if btn_ai_pawn: btn_ai_pawn.disabled = not live_connected
	if btn_clear_dir: btn_clear_dir.disabled = not live_connected

	# Selected pawn inspector
	var sel_p := _find_pawn(selected)
	if sel_p.is_empty():
		lbl_sel_name.text = tr_key("ui.hud.no_pawn")
		lbl_sel_meta.text = ""
		lbl_sel_job.text = ""
		if lbl_sel_dir: lbl_sel_dir.text = tr_key("ui.hud.direction_none")
		if lbl_sel_dir_meta: lbl_sel_dir_meta.text = ""
		bar_hunger.value = 0; lbl_hunger_val.text = "--"
		bar_sleep.value = 0; lbl_sleep_val.text = "--"
		bar_mood.value = 0; lbl_mood_val.text = "--"
	else:
		lbl_sel_name.text = str(sel_p.get("name", "?"))
		var sp_str := str(sel_p.get("species", ""))
		var bg_str := str(sel_p.get("background", ""))
		var pers_str := str(sel_p.get("personality", ""))
		var meta_parts: Array[String] = []
		if sp_str != "" and sp_str != "<null>": meta_parts.append(sp_str)
		if bg_str != "" and bg_str != "<null>": meta_parts.append(bg_str)
		if pers_str != "" and pers_str != "<null>": meta_parts.append(pers_str)
		lbl_sel_meta.text = " · ".join(meta_parts)

		var job_v = sel_p.get("job", null)
		var job_str := tr_key("ui.hud.idle") if (job_v == null or str(job_v) == "") else str(job_v)
		lbl_sel_job.text = tr_key("ui.hud.job").format({"job": job_str})

		var dir_v = sel_p.get("direction", null)
		if dir_v is Dictionary and lbl_sel_dir:
			var d_goal := str(dir_v.get("goal", ""))
			var d_src := str(dir_v.get("source", ""))
			lbl_sel_dir.text = "🧭 %s [%s]" % [d_goal, d_src]
			var d_meta: Array[String] = []
			var eff_v = sel_p.get("direction_effect", null)
			if eff_v is Dictionary:
				d_meta.append(tr_key("ui.hud.direction_status").format({"status": str(eff_v.get("status", "none"))}))
			var rat := str(dir_v.get("rationale", ""))
			if rat != "" and rat != "<null>":
				d_meta.append(tr_key("ui.hud.direction_rationale").format({"rationale": rat}))
			lbl_sel_dir_meta.text = "\n".join(d_meta)
		elif lbl_sel_dir:
			lbl_sel_dir.text = tr_key("ui.hud.direction_none")
			lbl_sel_dir_meta.text = ""

		var hv := float(sel_p.get("hunger", 0.0))
		var sv := float(sel_p.get("sleep", 0.0))
		var mv := float(sel_p.get("mood", 0.0))
		bar_hunger.value = hv; lbl_hunger_val.text = str(int(hv))
		bar_sleep.value = sv; lbl_sleep_val.text = str(int(sv))
		bar_mood.value = mv; lbl_mood_val.text = str(int(mv))

	# Pawn list buttons
	var pawns: Array = snap.get("pawns", [])
	var seen_ids: Dictionary = {}
	for p in pawns:
		if not (p is Dictionary):
			continue
		var pid := int(p.get("id", -1))
		seen_ids[pid] = true
		var b: Button
		if pawn_list_buttons.has(pid):
			b = pawn_list_buttons[pid]
		else:
			b = Button.new()
			b.alignment = HORIZONTAL_ALIGNMENT_LEFT
			b.focus_mode = Control.FOCUS_NONE
			var target_pid := pid
			b.pressed.connect(func() -> void:
				selected = target_pid
				var tp := _find_pawn(target_pid)
				if not tp.is_empty():
					cam.position = Vector2(float(tp.get("x", 0)) + 0.5, float(tp.get("y", 0)) + 0.5) * TILE
				hud_dirty = true
				queue_redraw()
			)
			pawn_list_box.add_child(b)
			pawn_list_buttons[pid] = b
		var jv = p.get("job", null)
		var jtxt := tr_key("ui.hud.idle") if (jv == null or str(jv) == "") else str(jv).get_slice(":", 1)
		if jtxt == "": jtxt = str(jv)
		var prefix := "▶ " if pid == selected else "  "
		b.text = "%s%s  [%s]" % [prefix, str(p.get("name", "?")), jtxt]
		if pid == selected:
			b.add_theme_color_override("font_color", Color(1.0, 0.88, 0.35))
		else:
			b.remove_theme_color_override("font_color")
	for old_id in pawn_list_buttons.keys():
		if not seen_ids.has(old_id):
			var ob: Button = pawn_list_buttons[old_id]
			ob.queue_free()
			pawn_list_buttons.erase(old_id)

	# Social chat log (latest 4 lines for selected pawn)
	if social_label:
		var slog_v = snap.get("social_log", [])
		var s_lines: Array[String] = []
		if slog_v is Array:
			for entry in slog_v:
				if entry is Dictionary and int(entry.get("pawn_id", -1)) == selected:
					var prefix := "🤖 " if str(entry.get("source", "")) == "ai" else "💬 "
					s_lines.append(prefix + str(entry.get("text", "")))
					if s_lines.size() >= 4:
						break
		social_label.text = tr_key("ui.hud.social_empty") if s_lines.is_empty() else "\n".join(s_lines)

	# Events (latest 8)
	var evs: Array = snap.get("events", [])
	if evs.is_empty():
		events_label.text = tr_key("ui.hud.events_empty")
	else:
		var lines: Array[String] = []
		var count := mini(evs.size(), 8)
		for i in range(count):
			lines.append("• " + str(evs[i]))
		events_label.text = "\n".join(lines)

func _draw() -> void:
	if snap.is_empty():
		draw_string(ui_font, cam.position + Vector2(-220, 0), tr_key("ui.missing_snapshot"),
			HORIZONTAL_ALIGNMENT_LEFT, -1, 18, Color.WHITE)
		return

	var w := int(snap.get("w", 0))
	var h := int(snap.get("h", 0))
	if w <= 0 or h <= 0:
		return

	# Visible world tile bounds for culling
	var vp_size := get_viewport_rect().size
	var half_world := vp_size * 0.5 / cam.zoom.x
	var x0 := clampi(int(floor((cam.position.x - half_world.x) / TILE)) - 1, 0, w - 1)
	var y0 := clampi(int(floor((cam.position.y - half_world.y) / TILE)) - 1, 0, h - 1)
	var x1 := clampi(int(ceil((cam.position.x + half_world.x) / TILE)) + 1, 0, w - 1)
	var y1 := clampi(int(ceil((cam.position.y + half_world.y) / TILE)) + 1, 0, h - 1)

	# --- Layer 1: Terrain (fallback to legacy tiles) ---
	var has_terrain := snap.has("terrain") and (snap.get("terrain") is Array)
	var terrain: Array = snap.get("terrain", []) if has_terrain else snap.get("tiles", [])
	for y in range(y0, y1 + 1):
		var row_off := y * w
		for x in range(x0, x1 + 1):
			var idx := row_off + x
			if idx >= terrain.size():
				continue
			var code := int(terrain[idx])
			var base_col: Color = TERRAIN_COLORS.get(code if has_terrain else 0, TERRAIN_COLORS[0])
			# Subtle checkerboard variation for grid readability
			if ((x + y) & 1) == 1:
				base_col = base_col.darkened(0.04)
			var rect := Rect2(x * TILE, y * TILE, TILE, TILE)
			draw_rect(rect, base_col)

	# --- Layer 2: Zones ---
	if snap.has("zones") and (snap.get("zones") is Array):
		for z in snap.get("zones"):
			if not (z is Dictionary): continue
			var zx := int(z.get("x", 0))
			var zy := int(z.get("y", 0))
			if zx < x0 or zx > x1 or zy < y0 or zy > y1: continue
			var zkind := int(z.get("kind", 5))
			var r := Rect2(zx * TILE + 1.0, zy * TILE + 1.0, TILE - 2.0, TILE - 2.0)
			if zkind == 5: # Stockpile
				draw_rect(r, Color(0.85, 0.72, 0.25, 0.22))
				draw_rect(r, Color(0.92, 0.78, 0.30, 0.65), false, 1.0)
			elif zkind == 7: # Growing
				draw_rect(r, Color(0.28, 0.76, 0.34, 0.22))
				draw_rect(r, Color(0.36, 0.85, 0.42, 0.65), false, 1.0)

	# --- Layer 3a: Resources ---
	if snap.has("resources") and (snap.get("resources") is Array):
		for res_node in snap.get("resources"):
			if not (res_node is Dictionary): continue
			var rx := float(res_node.get("x", 0.0))
			var ry := float(res_node.get("y", 0.0))
			if rx < x0 - 1 or rx > x1 + 1 or ry < y0 - 1 or ry > y1 + 1: continue
			var kind := str(res_node.get("kind", "scrap"))
			var col: Color = RESOURCE_COLORS.get(kind, Color(0.6, 0.6, 0.6))
			var c := Vector2(rx + 0.5, ry + 0.5) * TILE
			draw_circle(c, TILE * 0.30, col)
			draw_arc(c, TILE * 0.30, 0.0, TAU, 14, col.darkened(0.35), 1.5)
			if cam.zoom.x >= 0.85:
				draw_string(ui_font, c + Vector2(-12, TILE * 0.55), kind, HORIZONTAL_ALIGNMENT_LEFT, -1, clampi(content_font_size - 3, 9, 22), Color(0.9, 0.9, 0.9, 0.85))

	# --- Layer 3b: Objects ---
	if snap.has("objects") and (snap.get("objects") is Array):
		for obj in snap.get("objects"):
			if not (obj is Dictionary): continue
			var ox := int(obj.get("x", 0))
			var oy := int(obj.get("y", 0))
			if ox < x0 - 1 or ox > x1 + 1 or oy < y0 - 1 or oy > y1 + 1: continue
			_draw_object(ox, oy, int(obj.get("kind", 0)))
	elif not has_terrain:
		# Legacy tile fallback for old snapshot.json
		for y in range(y0, y1 + 1):
			for x in range(x0, x1 + 1):
				var code := int(terrain[y * w + x])
				if code > 0:
					_draw_object(x, y, code)

	# --- Layer 4a: Blueprints ---
	if snap.has("blueprints") and (snap.get("blueprints") is Array):
		for bp in snap.get("blueprints"):
			if not (bp is Dictionary): continue
			if bool(bp.get("done", false)) or bool(bp.get("cancelled", false)): continue
			var bx := int(bp.get("x", 0))
			var by := int(bp.get("y", 0))
			if bx < x0 - 1 or bx > x1 + 1 or by < y0 - 1 or by > y1 + 1: continue
			var r := Rect2(bx * TILE + 2.0, by * TILE + 2.0, TILE - 4.0, TILE - 4.0)
			draw_rect(r, Color(0.25, 0.72, 0.98, 0.25))
			draw_rect(r, Color(0.45, 0.86, 1.0, 0.92), false, 1.5)
			var total := float(bp.get("work_total", 0))
			var left := float(bp.get("work_left", 0))
			if total > 0.0:
				var prog := clampf(1.0 - left / total, 0.0, 1.0)
				draw_rect(Rect2(bx * TILE + 3.0, (by + 1) * TILE - 6.0, (TILE - 6.0) * prog, 3.0), Color(0.45, 0.92, 1.0))

	# --- Layer 4b: Ground Items ---
	if snap.has("items") and (snap.get("items") is Array):
		for it in snap.get("items"):
			if not (it is Dictionary): continue
			var ix := int(it.get("x", 0))
			var iy := int(it.get("y", 0))
			if ix < x0 or ix > x1 or iy < y0 or iy > y1: continue
			var c := Vector2(ix + 0.5, iy + 0.5) * TILE
			var iname := str(it.get("item", ""))
			var icnt := int(it.get("count", 1))
			var icol := Color(0.86, 0.66, 0.36)
			if iname == "food" or iname == "preserved_food": icol = Color(0.86, 0.42, 0.36)
			elif iname == "wood": icol = Color(0.60, 0.40, 0.22)
			elif iname == "plank": icol = Color(0.76, 0.56, 0.32)
			elif iname.contains("water"): icol = Color(0.36, 0.68, 0.92)
			draw_rect(Rect2(c - Vector2(6, 6), Vector2(12, 12)), icol)
			draw_rect(Rect2(c - Vector2(6, 6), Vector2(12, 12)), Color(0.1, 0.1, 0.1, 0.7), false, 1.0)
			if cam.zoom.x >= 0.75:
				draw_string(ui_font, c + Vector2(-4, 4), str(icnt), HORIZONTAL_ALIGNMENT_LEFT, -1, clampi(content_font_size - 3, 9, 22), Color.WHITE)

	# --- Layer 5a: Selected pawn job target line ---
	var sel_p := _find_pawn(selected)
	if not sel_p.is_empty():
		var jt = sel_p.get("job_target", null)
		if jt is Dictionary:
			var ppos := Vector2(float(sel_p.get("x", 0)) + 0.5, float(sel_p.get("y", 0)) + 0.5) * TILE
			var tpos := Vector2(float(jt.get("x", 0)) + 0.5, float(jt.get("y", 0)) + 0.5) * TILE
			draw_line(ppos, tpos, Color(1.0, 0.88, 0.30, 0.88), 2.0, true)
			draw_arc(tpos, 6.0, 0.0, TAU, 14, Color(1.0, 0.88, 0.30, 0.95), 2.0)
			var nxt = jt.get("then", null)
			if nxt is Dictionary and nxt.has("x") and nxt.has("y"):
				var npos := Vector2(float(nxt.get("x", 0)) + 0.5, float(nxt.get("y", 0)) + 0.5) * TILE
				draw_dashed_line(tpos, npos, Color(0.50, 0.92, 1.0, 0.78), 1.5, 6.0)
				draw_arc(npos, 5.0, 0.0, TAU, 12, Color(0.50, 0.92, 1.0, 0.85), 1.5)

	# --- Layer 5b: Pawns ---
	for p in snap.get("pawns", []):
		if not (p is Dictionary): continue
		var pid := int(p.get("id", -1))
		var alive := bool(p.get("alive", true))
		var c := Vector2(float(p.get("x", 0)) + 0.5, float(p.get("y", 0)) + 0.5) * TILE
		var sp := str(p.get("species", "Human"))
		var pcol: Color = SPECIES_COLORS.get(sp, Color(0.95, 0.85, 0.60)) if alive else Color(0.45, 0.45, 0.45)

		# Shadow
		draw_circle(c + Vector2(0, 3), 9.0, Color(0.0, 0.0, 0.0, 0.35))
		# Selection halo
		if pid == selected:
			draw_arc(c, 13.0, 0.0, TAU, 24, Color(1.0, 0.90, 0.28), 2.5)
		# Body
		draw_circle(c, 8.5, pcol)
		draw_arc(c, 8.5, 0.0, TAU, 18, Color(0.12, 0.14, 0.18), 1.5)

		# Name label & mood bar
		var nm := str(p.get("name", "?"))
		draw_string(ui_font, c + Vector2(-18, -14), nm, HORIZONTAL_ALIGNMENT_LEFT, -1, content_font_size, Color(0.98, 0.98, 0.95))
		var mood := clampf(float(p.get("mood", 50.0)) / 100.0, 0.0, 1.0)
		var bar_col := Color(0.35, 0.85, 0.45) if mood >= 0.55 else (Color(0.92, 0.72, 0.25) if mood >= 0.3 else Color(0.90, 0.32, 0.28))
		draw_rect(Rect2(c.x - 10, c.y + 11, 20, 3), Color(0.08, 0.08, 0.10, 0.8))
		draw_rect(Rect2(c.x - 10, c.y + 11, 20 * mood, 3), bar_col)
		# Speech bubble (if active)
		var sp_v = p.get("speech", null)
		if sp_v is Dictionary:
			var sp_text := str(sp_v.get("text", ""))
			if sp_text != "":
				_draw_speech_bubble(sp_text, str(sp_v.get("source", "")), c + Vector2(0, -18 - content_font_size), content_font_size)

func _draw_speech_bubble(text: String, source: String, center_top: Vector2, font_sz: int) -> void:
	var prefix := "🤖 " if source == "ai" else "💬 "
	var full := prefix + text
	var max_chars := maxi(10, int(round(220.0 / float(maxi(font_sz, 10)))))
	var lines: Array[String] = []
	var cur := ""
	for i in range(full.length()):
		cur += full[i]
		if cur.length() >= max_chars or full[i] == "\n":
			lines.append(cur.strip_edges())
			cur = ""
	if not cur.strip_edges().is_empty():
		lines.append(cur.strip_edges())
	if lines.is_empty():
		return
	var line_h := float(font_sz) * 1.32
	var max_w := 0.0
	for ln in lines:
		var m := ui_font.get_string_size(ln, HORIZONTAL_ALIGNMENT_LEFT, -1, font_sz)
		if m.x > max_w:
			max_w = m.x
	var pad_x := 8.0
	var pad_y := 5.0
	var bw := max_w + pad_x * 2.0
	var bh := float(lines.size()) * line_h + pad_y * 2.0
	var rect := Rect2(center_top.x - bw * 0.5, center_top.y - bh, bw, bh)
	var bg := Color(0.08, 0.14, 0.22, 0.90) if source == "ai" else Color(0.10, 0.12, 0.14, 0.86)
	var border := Color(0.42, 0.78, 0.96, 0.90) if source == "ai" else Color(0.76, 0.80, 0.86, 0.75)
	draw_rect(rect, bg, true)
	draw_rect(rect, border, false, 1.2)
	for i in range(lines.size()):
		var pos := Vector2(rect.position.x + pad_x, rect.position.y + pad_y + float(i + 1) * line_h - line_h * 0.22)
		draw_string(ui_font, pos, lines[i], HORIZONTAL_ALIGNMENT_LEFT, -1, font_sz, Color(0.98, 0.98, 0.96))

func _draw_object(ox: int, oy: int, kind: int) -> void:
	var r := Rect2(ox * TILE, oy * TILE, TILE, TILE)
	var c := r.position + r.size * 0.5
	match kind:
		1: # Tree
			draw_circle(c + Vector2(2, 3), TILE * 0.42, Color(0.0, 0.0, 0.0, 0.28))
			draw_rect(Rect2(c.x - 2.5, c.y + 1, 5, 9), Color(0.36, 0.24, 0.14))
			draw_circle(c + Vector2(0, -2), TILE * 0.40, Color(0.14, 0.38, 0.16))
			draw_circle(c + Vector2(-3, -5), TILE * 0.24, Color(0.22, 0.48, 0.22))
		2: # Wall
			draw_rect(r.grow(-0.5), Color(0.46, 0.42, 0.38))
			draw_rect(r.grow(-0.5), Color(0.26, 0.23, 0.20), false, 1.0)
		3: # Bed
			draw_rect(r.grow(-3.0), Color(0.32, 0.38, 0.62))
			draw_rect(Rect2(r.position.x + 5, r.position.y + 5, r.size.x - 10, 7), Color(0.86, 0.88, 0.92))
		4: # Workbench
			draw_rect(r.grow(-2.5), Color(0.56, 0.36, 0.16))
			draw_rect(r.grow(-2.5), Color(0.28, 0.18, 0.08), false, 1.0)
		5: # Legacy Stockpile
			draw_rect(r.grow(-1.0), Color(0.85, 0.72, 0.25, 0.25))
		6: # Terminal
			draw_rect(r.grow(-4.0), Color(0.22, 0.28, 0.34))
			draw_rect(Rect2(c - Vector2(6, 6), Vector2(12, 8)), Color(0.28, 0.86, 0.92))
		8: # Door
			draw_rect(Rect2(r.position.x + 2, c.y - 4, r.size.x - 4, 8), Color(0.62, 0.44, 0.24))
			draw_rect(Rect2(r.position.x + 2, c.y - 4, r.size.x - 4, 8), Color(0.25, 0.18, 0.10), false, 1.0)
		9: # Table
			draw_rect(r.grow(-3.0), Color(0.58, 0.42, 0.26))
		10: # Chair
			draw_rect(r.grow(-7.0), Color(0.50, 0.36, 0.22))
		11: # Lamp
			draw_circle(c, TILE * 1.15, Color(1.0, 0.90, 0.50, 0.14))
			draw_circle(c, 5.5, Color(1.0, 0.92, 0.56))
		12: # Heater
			draw_rect(r.grow(-5.0), Color(0.76, 0.36, 0.20))
			draw_circle(c, 4.0, Color(1.0, 0.65, 0.25))
		13: # WaterTank
			draw_circle(c, TILE * 0.38, Color(0.28, 0.54, 0.72))
			draw_arc(c, TILE * 0.38, 0.0, TAU, 16, Color(0.72, 0.86, 0.96), 1.5)
		14: # ResearchBench
			draw_rect(r.grow(-2.5), Color(0.28, 0.34, 0.54))
			draw_rect(r.grow(-2.5), Color(0.18, 0.22, 0.34), false, 1.0)
			draw_rect(Rect2(r.position.x + 6, r.position.y + 6, r.size.x - 12, 8), Color(0.42, 0.80, 0.96))
		15: # Stove
			draw_rect(r.grow(-2.5), Color(0.36, 0.38, 0.42))
			draw_rect(r.grow(-2.5), Color(0.20, 0.22, 0.25), false, 1.0)
			draw_circle(c + Vector2(0, 1), 5.0, Color(0.96, 0.46, 0.20))
			draw_circle(c + Vector2(0, 1), 2.5, Color(1.0, 0.82, 0.34))
		16: # CraftingBench
			draw_rect(r.grow(-2.5), Color(0.58, 0.40, 0.20))
			draw_rect(r.grow(-2.5), Color(0.30, 0.20, 0.10), false, 1.0)
			draw_rect(Rect2(r.position.x + 5, c.y - 2, r.size.x - 10, 4), Color(0.74, 0.78, 0.82))
		_:
			draw_rect(r.grow(-4.0), Color(0.85, 0.30, 0.75))

func _unhandled_input(event: InputEvent) -> void:
	if event is InputEventKey and event.pressed and not event.echo:
		if event.keycode == KEY_ESCAPE:
			if ai_win and ai_win.visible:
				_open_ai_window(false)
				return
			if menu_win and menu_win.visible:
				_open_menu_window(false)
				return
		if _is_typing_focus():
			return
		match event.keycode:
			KEY_SPACE:
				send_speed(last_nonzero_speed if current_speed == 0 else 0)
			KEY_1:
				send_speed(1)
			KEY_2:
				send_speed(3)
			KEY_3:
				send_speed(6)
			KEY_C, KEY_HOME:
				follow_selected = false
				center_on_camp()
				hud_dirty = true
			KEY_F:
				toggle_follow()

	elif event is InputEventMouseButton:
		if event.button_index == MOUSE_BUTTON_WHEEL_UP and event.pressed:
			var before := get_global_mouse_position()
			cam.zoom = Vector2.ONE * clampf(cam.zoom.x * 1.12, MIN_ZOOM, MAX_ZOOM)
			var after := get_global_mouse_position()
			cam.position += (before - after)
			queue_redraw()
		elif event.button_index == MOUSE_BUTTON_WHEEL_DOWN and event.pressed:
			var before := get_global_mouse_position()
			cam.zoom = Vector2.ONE * clampf(cam.zoom.x / 1.12, MIN_ZOOM, MAX_ZOOM)
			var after := get_global_mouse_position()
			cam.position += (before - after)
			queue_redraw()
		elif event.button_index == MOUSE_BUTTON_MIDDLE or event.button_index == MOUSE_BUTTON_RIGHT:
			dragging = event.pressed
			drag_last = event.position
		elif event.button_index == MOUSE_BUTTON_LEFT and event.pressed:
			var wpos := get_global_mouse_position()
			var best_id := -1
			var best_dist := TILE * 0.85
			for p in snap.get("pawns", []):
				if not (p is Dictionary): continue
				var pc := Vector2(float(p.get("x", 0)) + 0.5, float(p.get("y", 0)) + 0.5) * TILE
				var d := wpos.distance_to(pc)
				if d < best_dist:
					best_dist = d
					best_id = int(p.get("id", -1))
			if best_id >= 0:
				selected = best_id
				hud_dirty = true
				queue_redraw()

	elif event is InputEventMouseMotion and dragging:
		var delta_px: Vector2 = event.position - drag_last
		drag_last = event.position
		follow_selected = false
		cam.position -= delta_px / cam.zoom.x
		queue_redraw()
		hud_dirty = true
