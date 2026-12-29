extends Node2D
## Nuwa Godot 4 client — RimWorld-style basic GUI aligned with docs/ui-spec.md.
## Auto-connects to / launches nuwa-core-serve.exe on a free local port.
## No authoritative simulation state is held in the client (spec ch. 4A).

const I18n := preload("res://i18n_data.gd")
const MinimapScript := preload("res://minimap.gd")
const NuwaWindowScript := preload("res://nuwa_window.gd")

const TILE := 28.0
const CORE_HOST := "127.0.0.1"
const MIN_ZOOM := 0.35
const MAX_ZOOM := 3.0
const PAN_SPEED := 520.0
const AI_SETTINGS_PATH := "user://ai_settings.json"
const UI_SETTINGS_PATH := "user://ui_settings.json"
const DEFAULT_FONT_SIZE := 16
const MIN_FONT_SIZE := 12
const MAX_FONT_SIZE := 28
const DEFAULT_CONTENT_FONT_SIZE := 16
const MIN_CONTENT_FONT_SIZE := 10
const MAX_CONTENT_FONT_SIZE := 28
const MAX_DEBUG_ENTRIES := 500
const SURVIVAL_KEYS := ["food", "preserved_food", "clean_water", "dirty_water", "wood", "plank"]

const TERRAIN_COLORS := {
	0: Color(0.24, 0.35, 0.21),  # Grass
	1: Color(0.38, 0.30, 0.21),  # Dirt
	2: Color(0.49, 0.46, 0.40),  # Floor
	3: Color(0.42, 0.41, 0.38),  # Road
	4: Color(0.66, 0.59, 0.42),  # Sand
	5: Color(0.24, 0.46, 0.62),  # ShallowWater
	6: Color(0.10, 0.22, 0.38),  # DeepWater
}

const RESOURCE_COLORS := {
	"iron": Color(0.55, 0.58, 0.64),
	"gold": Color(0.88, 0.72, 0.24),
	"coal": Color(0.18, 0.18, 0.20),
	"scrap": Color(0.50, 0.40, 0.32),
	"wreck": Color(0.42, 0.36, 0.34),
	"parts": Color(0.42, 0.66, 0.72),
	"stone": Color(0.68, 0.68, 0.70),
}

const SPECIES_COLORS := {
	"Human": Color(0.95, 0.80, 0.60),
	"Android": Color(0.60, 0.86, 0.82),
	"Robot": Color(0.72, 0.78, 0.88),
	"Uploaded": Color(0.82, 0.70, 0.96),
	"AI": Color(0.56, 0.88, 0.98),
}

const QUICK_ACTIONS := [
	"core:chop", "core:gather", "core:eat", "core:sleep",
	"core:fetch_water", "example.survival_workshop:purify_water",
]

const SPEEDS := [0, 1, 3, 6]
const SPEED_LABELS := ["⏸", "▶", "⏩", "⏭"]

const DESIGNATION_ICONS := {
	"chop": "🪓",
	"gather": "🧺",
	"mine": "⛏",
	"haul": "📦",
	"demolish": "✖",
	"build": "🔨",
	"fetch_water": "🪣",
	"sow": "🌱",
	"harvest": "🌾",
}

# Day/night color temperature keyframes (hour, Color)
const TINT_KEYS := [
	[0.0, Color(0.04, 0.08, 0.22, 0.48)],
	[5.0, Color(0.10, 0.10, 0.28, 0.36)],
	[7.0, Color(1.00, 0.59, 0.31, 0.16)],
	[9.0, Color(1.00, 0.96, 0.90, 0.00)],
	[16.5, Color(1.00, 0.95, 0.88, 0.00)],
	[18.5, Color(1.00, 0.43, 0.24, 0.20)],
	[20.5, Color(0.08, 0.10, 0.26, 0.38)],
	[24.0, Color(0.04, 0.08, 0.22, 0.48)],
]

var core_port := 17777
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
var inspect_cell := Vector2i(-1, -1)  # >= 0 shows cell/object card instead of pawn card
var hover_cell := Vector2i(-1, -1)
var current_speed := 1
var last_nonzero_speed := 1

# Placement / tool modes: "" | "blueprint" | "prefab" | "erase" | "designate"
var tool_mode := ""
var tool_structure := ""
var tool_prefab := ""
var tool_prefab_rot := 0
var tool_designate_kind := ""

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

# Font & UI settings
var ui_font_size := DEFAULT_FONT_SIZE
var content_font_size := DEFAULT_CONTENT_FONT_SIZE
var font_size_override := -1
var content_font_override := -1
var _syncing_font_controls := false

# AI settings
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

# Draggable / resizable window layout persistence
var all_windows: Array = []
var saved_win_rects: Dictionary = {}

# Automation / CLI flags
var screenshot_requested := false
var screenshot_path := "res://screenshot.png"
var screenshot_countdown := -1
var open_ai_on_start := false
var open_menu_on_start := false
var open_work_on_start := false
var open_debug_on_start := false

# Inspector collapsible states
var skills_open := false
var traits_open := false

# Debug console log cache (deduped)
var debug_entries: Array[Dictionary] = []
var debug_seen: Dictionary = {}
var debug_cleared_before_tick := -1

# Fast per-snapshot lookup maps (rebuilt on _apply_snapshot)
var obj_map: Dictionary = {}       # Vector2i -> Dictionary
var zone_map: Dictionary = {}      # Vector2i -> int
var bp_map: Dictionary = {}        # Vector2i -> Dictionary (pending)

# Toast
var toast_timer := 0.0

# HUD root & major regions
var daynight_rect: ColorRect
var speech_overlay: Control
var pawn_vis_pos: Dictionary = {}   # int pawn_id -> Vector2 interpolated world pos
var top_panel: PanelContainer
var other_stock_panel: PanelContainer
var pawn_bar_scroll: ScrollContainer
var pawn_bar_box: HBoxContainer
var alerts_panel: PanelContainer
var minimap_panel: PanelContainer
var minimap_ctrl: Control
var tile_info_panel: PanelContainer
var inspector_panel: PanelContainer
var clock_panel: PanelContainer
var bottom_bar_panel: PanelContainer
var tool_banner: PanelContainer
var tool_banner_label: Label
var toast_panel: PanelContainer
var toast_label: Label

# Top survival bar widgets
var lbl_status: Label
var surv_labels: Dictionary = {}
var lbl_surv_power: Label
var lbl_surv_pop: Label
var lbl_surv_season: Label

# Side/corner widgets
var lbl_other_stock: Label
var lbl_alerts: Label
var lbl_events: Label
var lbl_tile_info: Label
var lbl_clock_time: Label
var lbl_clock_sub: Label
var btn_follow: Button
var speed_buttons: Dictionary = {}
var pawn_cards: Dictionary = {}  # id -> Dictionary of card nodes
var menu_buttons: Dictionary = {}

# Inspector widgets
var insp_scroll: ScrollContainer
var insp_pawn_box: VBoxContainer
var insp_cell_box: VBoxContainer
var lbl_sel_name: Label
var lbl_sel_meta: Label
var lbl_sel_job: Label
var need_bars: Dictionary = {}
var need_vals: Dictionary = {}
var lbl_sel_dir: Label
var lbl_sel_dir_meta: Label
var btn_ai_pawn: Button
var btn_clear_dir: Button
var btn_cancel_job: Button
var btn_skills_toggle: Button
var lbl_skills_body: Label
var btn_traits_toggle: Button
var lbl_traits_body: Label
var lbl_social: Label
var action_buttons: Array[Button] = []
var lbl_cell_title: Label
var lbl_cell_body: Label
var cell_actions_box: VBoxContainer

# Modals
var all_modals: Array[PanelContainer] = []
var ai_win: PanelContainer
var menu_win: PanelContainer
var arch_win: PanelContainer
var prefab_win: PanelContainer
var work_win: PanelContainer
var research_win: PanelContainer
var debug_win: PanelContainer

# AI modal nodes
var lbl_ai_title: Label
var chk_ai_enabled: CheckBox
var edt_ai_endpoint: LineEdit
var edt_ai_model: LineEdit
var edt_ai_key: LineEdit
var spin_ai_timeout: SpinBox
var lbl_ai_status: Label
var lbl_ai_info: Label
var lbl_ai_hint: Label

# Menu modal nodes
var lbl_menu_title: Label
var slider_font_size: HSlider
var spin_font_size: SpinBox
var slider_content_font_size: HSlider
var spin_content_font_size: SpinBox
var lbl_menu_hint: Label

# Architect / Prefab / Work / Research / Debug nodes
var arch_content: VBoxContainer
var arch_built_sig := ""
var prefab_content: VBoxContainer
var prefab_built_sig := ""
var work_grid: GridContainer
var work_built_sig := ""
var lbl_res_points: Label
var lbl_res_current: Label
var res_list_box: VBoxContainer
var opt_dbg_pawn: OptionButton
var opt_dbg_src: OptionButton
var txt_dbg_log: Label
var dbg_last_sig := ""

var hud_dirty := true
var last_hud_tick := -1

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
	_setup_speech_overlay()
	_setup_hud()
	_apply_font_size(ui_font_size)
	_apply_content_font_size(content_font_size)
	_apply_saved_window_rects()
	_load_fallback_snapshot()
	if open_ai_on_start:
		_toggle_modal(ai_win)
	elif open_menu_on_start:
		_toggle_modal(menu_win)
	elif open_work_on_start:
		_toggle_modal(work_win)
	elif open_debug_on_start:
		_toggle_modal(debug_win)
	_try_connect()
	queue_redraw()

# ---- Locale & Fonts ----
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
		if parsed.has("windows") and parsed["windows"] is Dictionary:
			saved_win_rects = (parsed["windows"] as Dictionary).duplicate(true)
		elif parsed.has("alerts_w") and parsed.has("alerts_h"):
			var aw := float(parsed["alerts_w"])
			var ah := float(parsed["alerts_h"])
			if aw >= 200.0 and ah >= 110.0:
				saved_win_rects["alerts_legacy_sz"] = {"w": aw, "h": ah}

func _save_ui_settings_disk() -> void:
	var f := FileAccess.open(UI_SETTINGS_PATH, FileAccess.WRITE)
	if f:
		var clean_wins: Dictionary = {}
		for k in saved_win_rects.keys():
			if k != "alerts_legacy_sz":
				clean_wins[k] = saved_win_rects[k]
		var data := {
			"font_size": ui_font_size,
			"content_font_size": content_font_size,
			"windows": clean_wins,
		}
		f.store_string(JSON.stringify(data, "  "))

func _win_has_custom(w: PanelContainer) -> bool:
	return w != null and bool(w.get("has_custom_rect"))

func _make_nuwa_window(win_id: String, corner: String, min_sz: Vector2, is_resizable: bool = true) -> PanelContainer:
	var w: PanelContainer = NuwaWindowScript.new()
	w.win_id = win_id
	w.resize_corner = corner
	w.min_win_size = min_sz
	w.resizable = is_resizable
	w.layout_changed.connect(_on_win_layout_changed)
	w.layout_dragging.connect(_on_win_layout_dragging)
	all_windows.append(w)
	return w

func _on_win_layout_dragging(win_id: String, rect: Rect2) -> void:
	if win_id == "alerts" and pawn_bar_scroll:
		var vp_w := get_viewport_rect().size.x
		var right_edge := rect.position.x + rect.size.x
		if right_edge > vp_w - 80.0 and rect.position.y < 220.0:
			pawn_bar_scroll.offset_right = -(vp_w - rect.position.x + 8.0)

func _on_win_layout_changed(win_id: String, rect: Rect2) -> void:
	saved_win_rects[win_id] = {
		"x": int(round(rect.position.x)),
		"y": int(round(rect.position.y)),
		"w": int(round(rect.size.x)),
		"h": int(round(rect.size.y)),
	}
	_save_ui_settings_disk()

func _apply_saved_window_rects() -> void:
	for w in all_windows:
		var wid := str(w.get("win_id"))
		if saved_win_rects.has(wid) and saved_win_rects[wid] is Dictionary:
			var d: Dictionary = saved_win_rects[wid]
			if d.has("x") and d.has("y") and d.has("w") and d.has("h"):
				w.apply_saved_rect(Rect2(float(d["x"]), float(d["y"]), float(d["w"]), float(d["h"])))
				if wid == "alerts":
					_on_win_layout_dragging(wid, Rect2(float(d["x"]), float(d["y"]), float(d["w"]), float(d["h"])))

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
	var detail_sz := maxi(10, sz - 1)
	if lbl_sel_dir: lbl_sel_dir.add_theme_font_size_override("font_size", sz)
	if lbl_sel_dir_meta: lbl_sel_dir_meta.add_theme_font_size_override("font_size", detail_sz)
	if lbl_social: lbl_social.add_theme_font_size_override("font_size", sz)
	if lbl_events: lbl_events.add_theme_font_size_override("font_size", sz)
	if lbl_alerts: lbl_alerts.add_theme_font_size_override("font_size", sz)
	if lbl_cell_body: lbl_cell_body.add_theme_font_size_override("font_size", sz)
	if lbl_skills_body: lbl_skills_body.add_theme_font_size_override("font_size", detail_sz)
	if lbl_traits_body: lbl_traits_body.add_theme_font_size_override("font_size", detail_sz)
	if txt_dbg_log: txt_dbg_log.add_theme_font_size_override("font_size", maxi(11, sz - 1))
	_syncing_font_controls = true
	if slider_content_font_size: slider_content_font_size.value = sz
	if spin_content_font_size: spin_content_font_size.value = sz
	_syncing_font_controls = false

func _restore_anchors(w: Control, al: float, at: float, ar: float, ab: float, gh: Control.GrowDirection, gv: Control.GrowDirection) -> void:
	w.anchor_left = al
	w.anchor_top = at
	w.anchor_right = ar
	w.anchor_bottom = ab
	w.grow_horizontal = gh
	w.grow_vertical = gv

func _pawn_card_size(sz: int) -> Vector2:
	return Vector2(clampf(roundf(sz * 8.2), 112.0, 210.0), roundf(sz * 3.8 + 16.0))

func _apply_font_size(sz: int) -> void:
	if ui_theme:
		ui_theme.default_font_size = sz
	var sc := float(sz) / 15.0
	var top_h := roundf(sz * 2.25 + 12.0)
	var bottom_h := roundf(sz * 2.0 + 14.0)
	var side_w := clampf(roundf(188.0 * sc), 180.0, 260.0)
	var alert_w := clampf(roundf(250.0 * sc), 230.0, 360.0)
	var insp_w := clampf(roundf(300.0 * sc), 280.0, 420.0)
	var insp_h := clampf(roundf(250.0 * sc), 225.0, 310.0)
	var bar_y := top_h + 6.0
	var card_sz := _pawn_card_size(sz)
	var card_bar_h := card_sz.y + 14.0

	if top_panel:
		top_panel.offset_bottom = top_h
	if bottom_bar_panel:
		bottom_bar_panel.offset_top = -bottom_h
	if other_stock_panel and not _win_has_custom(other_stock_panel):
		_restore_anchors(other_stock_panel, 0.0, 0.0, 0.0, 0.0, Control.GROW_DIRECTION_END, Control.GROW_DIRECTION_END)
		other_stock_panel.offset_left = 4.0
		other_stock_panel.offset_top = bar_y
		other_stock_panel.offset_right = side_w
		other_stock_panel.offset_bottom = bar_y
	if pawn_bar_scroll:
		pawn_bar_scroll.offset_left = side_w + 8.0
		pawn_bar_scroll.offset_right = -(alert_w + 10.0)
		pawn_bar_scroll.offset_top = bar_y
		pawn_bar_scroll.offset_bottom = bar_y + card_bar_h
	for pid_k in pawn_cards.keys():
		var ce: Dictionary = pawn_cards[pid_k]
		(ce["btn"] as Button).custom_minimum_size = card_sz
		(ce["name"] as Label).add_theme_font_size_override("font_size", sz)
		(ce["bar"] as ProgressBar).custom_minimum_size = Vector2(0.0, maxf(7.0, roundf(sz * 0.45)))
		(ce["job"] as Label).add_theme_font_size_override("font_size", maxi(12, sz - 2))
	if alerts_panel and not _win_has_custom(alerts_panel):
		var aw := alert_w
		var ah := clampf(roundf(155.0 * sc), 140.0, 230.0)
		if saved_win_rects.has("alerts_legacy_sz") and saved_win_rects["alerts_legacy_sz"] is Dictionary:
			var leg: Dictionary = saved_win_rects["alerts_legacy_sz"]
			aw = float(leg.get("w", aw))
			ah = float(leg.get("h", ah))
		_restore_anchors(alerts_panel, 1.0, 0.0, 1.0, 0.0, Control.GROW_DIRECTION_BEGIN, Control.GROW_DIRECTION_END)
		alerts_panel.offset_right = -4.0
		alerts_panel.offset_left = -aw - 4.0
		alerts_panel.offset_top = bar_y
		alerts_panel.offset_bottom = bar_y + ah
		if pawn_bar_scroll:
			pawn_bar_scroll.offset_right = -(aw + 12.0)
	if minimap_panel and not _win_has_custom(minimap_panel):
		var mm_w := 196.0
		var clk_h := roundf(sz * 4.2 + 28.0)
		_restore_anchors(minimap_panel, 1.0, 1.0, 1.0, 1.0, Control.GROW_DIRECTION_BEGIN, Control.GROW_DIRECTION_BEGIN)
		minimap_panel.offset_left = -mm_w - 6.0
		minimap_panel.offset_right = -6.0
		minimap_panel.offset_bottom = -bottom_h - clk_h - 10.0
		minimap_panel.offset_top = minimap_panel.offset_bottom - 236.0
	if clock_panel and not _win_has_custom(clock_panel):
		_restore_anchors(clock_panel, 1.0, 1.0, 1.0, 1.0, Control.GROW_DIRECTION_BEGIN, Control.GROW_DIRECTION_BEGIN)
		clock_panel.offset_right = -4.0
		clock_panel.offset_left = -4.0
		clock_panel.offset_bottom = -bottom_h - 4.0
		clock_panel.offset_top = -bottom_h - 4.0
	if tile_info_panel and not _win_has_custom(tile_info_panel):
		_restore_anchors(tile_info_panel, 0.0, 1.0, 0.0, 1.0, Control.GROW_DIRECTION_END, Control.GROW_DIRECTION_BEGIN)
		tile_info_panel.offset_left = 4.0
		tile_info_panel.offset_top = -bottom_h - roundf(sz * 3.8 + 16.0)
		tile_info_panel.offset_bottom = -bottom_h - 4.0
		tile_info_panel.offset_right = clampf(roundf(230.0 * sc), 210.0, 320.0)
	if inspector_panel and not _win_has_custom(inspector_panel):
		var ti_r := tile_info_panel.offset_right if tile_info_panel else 230.0
		_restore_anchors(inspector_panel, 0.0, 1.0, 0.0, 1.0, Control.GROW_DIRECTION_END, Control.GROW_DIRECTION_BEGIN)
		inspector_panel.offset_left = ti_r + 6.0
		inspector_panel.offset_right = ti_r + 6.0 + insp_w
		inspector_panel.offset_bottom = -bottom_h - 4.0
		inspector_panel.offset_top = -bottom_h - 4.0 - insp_h
	if tool_banner:
		tool_banner.offset_top = bar_y + card_bar_h + 4.0
		tool_banner.offset_bottom = bar_y + card_bar_h + 4.0 + roundf(sz * 1.9 + 10.0)
	if toast_panel:
		toast_panel.offset_bottom = -bottom_h - 8.0
		toast_panel.offset_top = -bottom_h - roundf(sz * 2.1 + 18.0)

	var title_sz := sz + 2
	var sub_sz := maxi(11, sz - 1)
	if lbl_sel_name: lbl_sel_name.add_theme_font_size_override("font_size", title_sz)
	if lbl_cell_title: lbl_cell_title.add_theme_font_size_override("font_size", title_sz)
	if lbl_ai_title: lbl_ai_title.add_theme_font_size_override("font_size", title_sz)
	if lbl_menu_title: lbl_menu_title.add_theme_font_size_override("font_size", title_sz)
	if lbl_ai_info: lbl_ai_info.add_theme_font_size_override("font_size", sub_sz)
	if lbl_ai_hint: lbl_ai_hint.add_theme_font_size_override("font_size", sub_sz)
	if lbl_menu_hint: lbl_menu_hint.add_theme_font_size_override("font_size", sub_sz)
	if lbl_clock_time: lbl_clock_time.add_theme_font_size_override("font_size", title_sz)

	var bar_h := maxf(10.0, roundf(sz * 0.72))
	for k in need_bars.keys():
		var b: ProgressBar = need_bars[k]
		b.custom_minimum_size = Vector2(0.0, bar_h)

	var centered_modals := [
		[ai_win, Vector2(clampf(roundf(460.0 * sc), 440.0, 680.0), 0.0)],
		[menu_win, Vector2(clampf(roundf(410.0 * sc), 390.0, 580.0), 0.0)],
		[arch_win, Vector2(clampf(roundf(460.0 * sc), 440.0, 660.0), 0.0)],
		[prefab_win, Vector2(clampf(roundf(420.0 * sc), 400.0, 600.0), 0.0)],
		[work_win, Vector2(clampf(roundf(580.0 * sc), 540.0, 860.0), 0.0)],
		[research_win, Vector2(clampf(roundf(460.0 * sc), 440.0, 640.0), 0.0)],
	]
	for entry in centered_modals:
		var mw: PanelContainer = entry[0]
		if mw and not _win_has_custom(mw):
			_restore_anchors(mw, 0.5, 0.5, 0.5, 0.5, Control.GROW_DIRECTION_BOTH, Control.GROW_DIRECTION_BOTH)
			mw.offset_left = 0.0
			mw.offset_right = 0.0
			mw.offset_top = 0.0
			mw.offset_bottom = 0.0
			mw.custom_minimum_size = entry[1]
	if debug_win and not _win_has_custom(debug_win):
		var dbg_w := clampf(roundf(660.0 * sc), 600.0, 960.0)
		var dbg_h := clampf(roundf(360.0 * sc), 320.0, 520.0)
		_restore_anchors(debug_win, 0.0, 1.0, 0.0, 1.0, Control.GROW_DIRECTION_END, Control.GROW_DIRECTION_BEGIN)
		debug_win.offset_left = 6.0
		debug_win.offset_right = 6.0 + dbg_w
		debug_win.offset_bottom = -bottom_h - 6.0
		debug_win.offset_top = -bottom_h - 6.0 - dbg_h
		debug_win.custom_minimum_size = Vector2.ZERO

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
		elif arg == "--open-work":
			open_work_on_start = true
		elif arg == "--open-debug":
			open_debug_on_start = true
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

# ---- Setup Camera & Overlay ----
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

func _setup_speech_overlay() -> void:
	var layer := CanvasLayer.new()
	layer.layer = 6
	add_child(layer)
	speech_overlay = Control.new()
	speech_overlay.set_anchors_preset(Control.PRESET_FULL_RECT)
	speech_overlay.mouse_filter = Control.MOUSE_FILTER_IGNORE
	speech_overlay.draw.connect(_draw_speech_overlay)
	layer.add_child(speech_overlay)

func _pawn_world_pos(p: Dictionary) -> Vector2:
	var pid := int(p.get("id", -1))
	if pawn_vis_pos.has(pid):
		return pawn_vis_pos[pid]
	return Vector2(float(p.get("x", 0)) + 0.5, float(p.get("y", 0)) + 0.5) * TILE

func _sample_daynight_tint(hour: float) -> Color:
	var h := fposmod(hour, 24.0)
	for i in range(TINT_KEYS.size() - 1):
		var h0: float = TINT_KEYS[i][0]
		var c0: Color = TINT_KEYS[i][1]
		var h1: float = TINT_KEYS[i + 1][0]
		var c1: Color = TINT_KEYS[i + 1][1]
		if h >= h0 and h <= h1:
			var t := (h - h0) / maxf(0.001, h1 - h0)
			return c0.lerp(c1, t)
	return Color(0, 0, 0, 0)

# ---- Style helpers ----
func _make_panel_style(bg: Color, border: Color = Color(0.30, 0.35, 0.42, 0.92), pad: int = 7) -> StyleBoxFlat:
	var sb := StyleBoxFlat.new()
	sb.bg_color = bg
	sb.border_color = border
	sb.set_border_width_all(1)
	sb.set_corner_radius_all(4)
	sb.content_margin_left = pad
	sb.content_margin_right = pad
	sb.content_margin_top = pad - 1
	sb.content_margin_bottom = pad - 1
	return sb

func _make_bar(fill_color: Color) -> ProgressBar:
	var bar := ProgressBar.new()
	bar.min_value = 0.0
	bar.max_value = 100.0
	bar.value = 50.0
	bar.show_percentage = false
	bar.custom_minimum_size = Vector2(0, 11)
	bar.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	var bg := StyleBoxFlat.new()
	bg.bg_color = Color(0.10, 0.12, 0.16)
	bg.set_corner_radius_all(2)
	var fg := StyleBoxFlat.new()
	fg.bg_color = fill_color
	fg.set_corner_radius_all(2)
	bar.add_theme_stylebox_override("background", bg)
	bar.add_theme_stylebox_override("fill", fg)
	return bar

func _make_modal(win_id: String, min_w: float) -> PanelContainer:
	var p := _make_nuwa_window(win_id, "br", Vector2(min_w * 0.65, 160.0), true)
	p.visible = false
	p.anchor_left = 0.5
	p.anchor_right = 0.5
	p.anchor_top = 0.5
	p.anchor_bottom = 0.5
	p.grow_horizontal = Control.GROW_DIRECTION_BOTH
	p.grow_vertical = Control.GROW_DIRECTION_BOTH
	p.custom_minimum_size = Vector2(min_w, 0)
	p.add_theme_stylebox_override("panel", _make_panel_style(Color(0.08, 0.10, 0.14, 0.97), Color(0.45, 0.52, 0.64, 0.98), 12))
	all_modals.append(p)
	return p

func _toggle_modal(target: PanelContainer) -> void:
	if not target:
		return
	var will_show := not target.visible
	for m in all_modals:
		m.visible = false
	target.visible = will_show
	if will_show:
		if target == ai_win: _fill_ai_form()
		elif target == arch_win: _rebuild_architect_window()
		elif target == prefab_win: _rebuild_prefab_window()
		elif target == work_win: _rebuild_work_window()
		elif target == research_win: _rebuild_research_window()
		elif target == debug_win: _refresh_debug_log()
		hud_dirty = true
	else:
		var fo := get_viewport().gui_get_focus_owner()
		if fo:
			fo.release_focus()

func _close_all_modals() -> bool:
	var closed := false
	for m in all_modals:
		if m.visible:
			m.visible = false
			closed = true
	if closed:
		var fo := get_viewport().gui_get_focus_owner()
		if fo:
			fo.release_focus()
	return closed

func _any_modal_visible() -> bool:
	for m in all_modals:
		if m.visible:
			return true
	return false

func _show_toast(msg: String, is_err: bool = false) -> void:
	if not toast_panel or not toast_label:
		return
	toast_label.text = msg
	toast_label.add_theme_color_override("font_color", Color(1.0, 0.62, 0.56) if is_err else Color(0.95, 0.92, 0.72))
	toast_panel.visible = true
	toast_timer = 3.2

# ---- Build RimWorld HUD ----
func _setup_hud() -> void:
	var layer := CanvasLayer.new()
	layer.layer = 10
	add_child(layer)

	var root := Control.new()
	root.set_anchors_preset(Control.PRESET_FULL_RECT)
	root.mouse_filter = Control.MOUSE_FILTER_IGNORE
	root.theme = ui_theme
	layer.add_child(root)

	# 1. Top Survival Bar
	top_panel = PanelContainer.new()
	top_panel.anchor_left = 0.0; top_panel.anchor_right = 1.0
	top_panel.anchor_top = 0.0; top_panel.anchor_bottom = 0.0
	top_panel.add_theme_stylebox_override("panel", _make_panel_style(Color(0.07, 0.09, 0.12, 0.94), Color(0.26, 0.31, 0.38, 0.95), 6))
	root.add_child(top_panel)

	var top_h := HBoxContainer.new()
	top_h.add_theme_constant_override("separation", 10)
	top_panel.add_child(top_h)

	lbl_status = Label.new()
	lbl_status.text = tr_key("ui.status.connecting")
	top_h.add_child(lbl_status)

	for k in SURVIVAL_KEYS:
		var l := Label.new()
		l.text = "%s 0" % I18n.item_name(k)
		top_h.add_child(l)
		surv_labels[k] = l

	lbl_surv_power = Label.new()
	lbl_surv_power.text = "⚡ 50/200"
	top_h.add_child(lbl_surv_power)

	lbl_surv_pop = Label.new()
	lbl_surv_pop.text = "👥 0"
	top_h.add_child(lbl_surv_pop)

	lbl_surv_season = Label.new()
	lbl_surv_season.text = "春 1"
	lbl_surv_season.add_theme_color_override("font_color", Color(0.82, 0.90, 0.78))
	top_h.add_child(lbl_surv_season)

	var tsp := Control.new()
	tsp.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	top_h.add_child(tsp)

	var btn_dec := Button.new()
	btn_dec.text = "A-"
	btn_dec.focus_mode = Control.FOCUS_NONE
	btn_dec.pressed.connect(func() -> void:
		_set_font_size(ui_font_size - 2, false)
		_set_content_font_size(content_font_size - 2, true)
	)
	top_h.add_child(btn_dec)

	var btn_inc := Button.new()
	btn_inc.text = "A+"
	btn_inc.focus_mode = Control.FOCUS_NONE
	btn_inc.pressed.connect(func() -> void:
		_set_font_size(ui_font_size + 2, false)
		_set_content_font_size(content_font_size + 2, true)
	)
	top_h.add_child(btn_inc)

	# 2. Top-left: Other Stock
	other_stock_panel = _make_nuwa_window("other_stock", "br", Vector2(140, 80), true)
	other_stock_panel.anchor_left = 0.0; other_stock_panel.anchor_right = 0.0
	other_stock_panel.anchor_top = 0.0; other_stock_panel.anchor_bottom = 0.0
	other_stock_panel.offset_left = 4.0
	other_stock_panel.add_theme_stylebox_override("panel", _make_panel_style(Color(0.07, 0.09, 0.12, 0.84), Color(0.24, 0.29, 0.36, 0.88), 6))
	root.add_child(other_stock_panel)

	var os_v := VBoxContainer.new()
	os_v.add_theme_constant_override("separation", 3)
	other_stock_panel.add_child(os_v)

	var os_hdr := Label.new()
	os_hdr.text = tr_key("ui.hud.other_stock_title")
	os_hdr.add_theme_color_override("font_color", Color(0.92, 0.82, 0.44))
	os_v.add_child(os_hdr)

	lbl_other_stock = Label.new()
	lbl_other_stock.text = tr_key("ui.hud.other_stock_empty")
	lbl_other_stock.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
	os_v.add_child(lbl_other_stock)

	# 3. Top-center: Colonist Bar (fixed card size 96x64)
	pawn_bar_scroll = ScrollContainer.new()
	pawn_bar_scroll.anchor_left = 0.0; pawn_bar_scroll.anchor_right = 1.0
	pawn_bar_scroll.anchor_top = 0.0; pawn_bar_scroll.anchor_bottom = 0.0
	pawn_bar_scroll.vertical_scroll_mode = ScrollContainer.SCROLL_MODE_DISABLED
	pawn_bar_scroll.mouse_filter = Control.MOUSE_FILTER_PASS
	root.add_child(pawn_bar_scroll)

	pawn_bar_box = HBoxContainer.new()
	pawn_bar_box.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	pawn_bar_box.alignment = BoxContainer.ALIGNMENT_CENTER
	pawn_bar_box.add_theme_constant_override("separation", 5)
	pawn_bar_scroll.add_child(pawn_bar_box)

	# 4. Top-right: Alerts & Events (header pinned above ScrollContainer for dragging)
	alerts_panel = _make_nuwa_window("alerts", "bl", Vector2(200, 110), true)
	alerts_panel.anchor_left = 1.0; alerts_panel.anchor_right = 1.0
	alerts_panel.anchor_top = 0.0; alerts_panel.anchor_bottom = 0.0
	alerts_panel.offset_right = -4.0
	alerts_panel.add_theme_stylebox_override("panel", _make_panel_style(Color(0.07, 0.09, 0.12, 0.84), Color(0.26, 0.30, 0.36, 0.88), 6))
	root.add_child(alerts_panel)

	var al_outer := VBoxContainer.new()
	al_outer.add_theme_constant_override("separation", 3)
	alerts_panel.add_child(al_outer)

	var al_hdr := Label.new()
	al_hdr.text = tr_key("ui.hud.alerts_title")
	al_hdr.add_theme_color_override("font_color", Color(0.95, 0.72, 0.42))
	al_outer.add_child(al_hdr)

	var al_scroll := ScrollContainer.new()
	al_scroll.size_flags_vertical = Control.SIZE_EXPAND_FILL
	al_scroll.horizontal_scroll_mode = ScrollContainer.SCROLL_MODE_DISABLED
	al_outer.add_child(al_scroll)

	var al_v := VBoxContainer.new()
	al_v.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	al_v.add_theme_constant_override("separation", 3)
	al_scroll.add_child(al_v)

	lbl_alerts = Label.new()
	lbl_alerts.text = ""
	lbl_alerts.visible = false
	lbl_alerts.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
	lbl_alerts.add_theme_color_override("font_color", Color(1.0, 0.62, 0.42))
	al_v.add_child(lbl_alerts)

	lbl_events = Label.new()
	lbl_events.text = tr_key("ui.hud.events_empty")
	lbl_events.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
	lbl_events.add_theme_color_override("font_color", Color(0.84, 0.88, 0.92))
	al_v.add_child(lbl_events)

	# 5. Mid-right: Minimap + 24h Sun/Moon Orbit (with drag title strip)
	minimap_panel = _make_nuwa_window("minimap", "bl", Vector2(160, 180), true)
	minimap_panel.anchor_left = 1.0; minimap_panel.anchor_right = 1.0
	minimap_panel.anchor_top = 1.0; minimap_panel.anchor_bottom = 1.0
	minimap_panel.add_theme_stylebox_override("panel", _make_panel_style(Color(0.06, 0.08, 0.11, 0.90), Color(0.28, 0.34, 0.42, 0.92), 4))
	root.add_child(minimap_panel)

	var mm_outer := VBoxContainer.new()
	mm_outer.add_theme_constant_override("separation", 2)
	minimap_panel.add_child(mm_outer)

	var mm_hdr := Label.new()
	mm_hdr.text = "小地圖"
	mm_hdr.add_theme_font_size_override("font_size", 11)
	mm_hdr.add_theme_color_override("font_color", Color(0.76, 0.82, 0.88))
	mm_outer.add_child(mm_hdr)

	minimap_ctrl = MinimapScript.new()
	minimap_ctrl.ui_font = ui_font
	minimap_ctrl.size_flags_vertical = Control.SIZE_EXPAND_FILL
	minimap_ctrl.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	minimap_ctrl.jump_requested.connect(func(wt: Vector2) -> void:
		follow_selected = false
		cam.position = wt * TILE
		queue_redraw()
		hud_dirty = true
	)
	mm_outer.add_child(minimap_ctrl)

	# 6. Bottom-left: Hovered Terrain Info
	tile_info_panel = _make_nuwa_window("tile_info", "br", Vector2(150, 72), true)
	tile_info_panel.anchor_left = 0.0; tile_info_panel.anchor_right = 0.0
	tile_info_panel.anchor_top = 1.0; tile_info_panel.anchor_bottom = 1.0
	tile_info_panel.offset_left = 4.0
	tile_info_panel.add_theme_stylebox_override("panel", _make_panel_style(Color(0.07, 0.09, 0.12, 0.86), Color(0.26, 0.31, 0.38, 0.90), 6))
	root.add_child(tile_info_panel)

	lbl_tile_info = Label.new()
	lbl_tile_info.text = "—"
	lbl_tile_info.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
	lbl_tile_info.add_theme_color_override("font_color", Color(0.84, 0.89, 0.92))
	tile_info_panel.add_child(lbl_tile_info)

	# 7. Bottom-left/center: Inspector Card (Pawn / Cell, with drag bar)
	inspector_panel = _make_nuwa_window("inspector", "br", Vector2(240, 160), true)
	inspector_panel.anchor_left = 0.0; inspector_panel.anchor_right = 0.0
	inspector_panel.anchor_top = 1.0; inspector_panel.anchor_bottom = 1.0
	inspector_panel.add_theme_stylebox_override("panel", _make_panel_style(Color(0.07, 0.09, 0.13, 0.92), Color(0.32, 0.38, 0.46, 0.95), 7))
	root.add_child(inspector_panel)

	var insp_outer := VBoxContainer.new()
	insp_outer.add_theme_constant_override("separation", 3)
	inspector_panel.add_child(insp_outer)

	var insp_drag_hdr := Label.new()
	insp_drag_hdr.text = "資訊卡"
	insp_drag_hdr.add_theme_font_size_override("font_size", 11)
	insp_drag_hdr.add_theme_color_override("font_color", Color(0.70, 0.78, 0.86))
	insp_outer.add_child(insp_drag_hdr)

	insp_scroll = ScrollContainer.new()
	insp_scroll.size_flags_vertical = Control.SIZE_EXPAND_FILL
	insp_scroll.horizontal_scroll_mode = ScrollContainer.SCROLL_MODE_DISABLED
	insp_outer.add_child(insp_scroll)

	var insp_root := VBoxContainer.new()
	insp_root.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	insp_scroll.add_child(insp_root)

	# -- Pawn Inspector --
	insp_pawn_box = VBoxContainer.new()
	insp_pawn_box.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	insp_pawn_box.add_theme_constant_override("separation", 4)
	insp_root.add_child(insp_pawn_box)

	var pn_hdr := HBoxContainer.new()
	insp_pawn_box.add_child(pn_hdr)
	lbl_sel_name = Label.new()
	lbl_sel_name.text = tr_key("ui.hud.no_pawn")
	lbl_sel_name.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	pn_hdr.add_child(lbl_sel_name)

	btn_cancel_job = Button.new()
	btn_cancel_job.text = tr_key("ui.hud.cancel_job")
	btn_cancel_job.focus_mode = Control.FOCUS_NONE
	btn_cancel_job.pressed.connect(func() -> void: _send_json_line({"type": "cancel_job", "pawn_id": selected}))
	pn_hdr.add_child(btn_cancel_job)

	lbl_sel_meta = Label.new()
	lbl_sel_meta.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
	lbl_sel_meta.add_theme_color_override("font_color", Color(0.72, 0.78, 0.86))
	insp_pawn_box.add_child(lbl_sel_meta)

	lbl_sel_job = Label.new()
	lbl_sel_job.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
	insp_pawn_box.add_child(lbl_sel_job)

	var needs_grid := GridContainer.new()
	needs_grid.columns = 4
	needs_grid.add_theme_constant_override("h_separation", 6)
	needs_grid.add_theme_constant_override("v_separation", 3)
	insp_pawn_box.add_child(needs_grid)

	var need_defs := [
		["mood", "ui.hud.need_mood", Color(0.46, 0.78, 0.48)],
		["hunger", "ui.hud.need_hunger", Color(0.84, 0.56, 0.28)],
		["sleep", "ui.hud.need_sleep", Color(0.38, 0.62, 0.90)],
		["belonging", "ui.hud.need_belonging", Color(0.84, 0.52, 0.72)],
		["entertainment", "ui.hud.need_entertainment", Color(0.86, 0.78, 0.34)],
		["hygiene", "ui.hud.need_hygiene", Color(0.38, 0.82, 0.86)],
		["safety", "ui.hud.need_safety", Color(0.68, 0.74, 0.88)],
	]
	for nd in need_defs:
		var nk: String = nd[0]
		var nl := Label.new(); nl.text = tr_key(nd[1]); needs_grid.add_child(nl)
		var nb := _make_bar(nd[2]); nb.custom_minimum_size = Vector2(54, 11); needs_grid.add_child(nb)
		need_bars[nk] = nb

	insp_pawn_box.add_child(HSeparator.new())

	lbl_sel_dir = Label.new()
	lbl_sel_dir.text = tr_key("ui.hud.direction_none")
	lbl_sel_dir.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
	lbl_sel_dir.add_theme_color_override("font_color", Color(0.82, 0.72, 0.98))
	insp_pawn_box.add_child(lbl_sel_dir)

	lbl_sel_dir_meta = Label.new()
	lbl_sel_dir_meta.text = ""
	lbl_sel_dir_meta.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
	lbl_sel_dir_meta.add_theme_color_override("font_color", Color(0.74, 0.78, 0.86))
	insp_pawn_box.add_child(lbl_sel_dir_meta)

	var dir_btns := HBoxContainer.new()
	dir_btns.add_theme_constant_override("separation", 6)
	insp_pawn_box.add_child(dir_btns)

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

	# Collapsible Skills & Traits
	btn_skills_toggle = Button.new()
	btn_skills_toggle.text = "▸ " + tr_key("ui.hud.skills_toggle")
	btn_skills_toggle.alignment = HORIZONTAL_ALIGNMENT_LEFT
	btn_skills_toggle.focus_mode = Control.FOCUS_NONE
	btn_skills_toggle.pressed.connect(func() -> void:
		skills_open = not skills_open
		hud_dirty = true
	)
	insp_pawn_box.add_child(btn_skills_toggle)

	lbl_skills_body = Label.new()
	lbl_skills_body.visible = false
	lbl_skills_body.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
	lbl_skills_body.add_theme_color_override("font_color", Color(0.84, 0.88, 0.92))
	insp_pawn_box.add_child(lbl_skills_body)

	btn_traits_toggle = Button.new()
	btn_traits_toggle.text = "▸ " + tr_key("ui.hud.traits_toggle")
	btn_traits_toggle.alignment = HORIZONTAL_ALIGNMENT_LEFT
	btn_traits_toggle.focus_mode = Control.FOCUS_NONE
	btn_traits_toggle.pressed.connect(func() -> void:
		traits_open = not traits_open
		hud_dirty = true
	)
	insp_pawn_box.add_child(btn_traits_toggle)

	lbl_traits_body = Label.new()
	lbl_traits_body.visible = false
	lbl_traits_body.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
	lbl_traits_body.add_theme_color_override("font_color", Color(0.84, 0.88, 0.92))
	insp_pawn_box.add_child(lbl_traits_body)

	# Recent chat
	var soc_hdr := Label.new()
	soc_hdr.text = tr_key("ui.hud.social_title")
	soc_hdr.add_theme_color_override("font_color", Color(0.66, 0.86, 0.96))
	insp_pawn_box.add_child(soc_hdr)

	lbl_social = Label.new()
	lbl_social.text = tr_key("ui.hud.social_empty")
	lbl_social.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
	insp_pawn_box.add_child(lbl_social)

	# Quick Orders
	var qa_grid := GridContainer.new()
	qa_grid.columns = 3
	qa_grid.add_theme_constant_override("h_separation", 4)
	qa_grid.add_theme_constant_override("v_separation", 4)
	insp_pawn_box.add_child(qa_grid)

	for aid in QUICK_ACTIONS:
		var ab := Button.new()
		ab.text = I18n.action_name(aid)
		ab.tooltip_text = aid
		ab.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		ab.focus_mode = Control.FOCUS_NONE
		var act_id: String = aid
		ab.pressed.connect(func() -> void: send_intent(act_id))
		qa_grid.add_child(ab)
		action_buttons.append(ab)

	# -- Cell / Object Inspector --
	insp_cell_box = VBoxContainer.new()
	insp_cell_box.visible = false
	insp_cell_box.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	insp_cell_box.add_theme_constant_override("separation", 5)
	insp_root.add_child(insp_cell_box)

	var cell_hdr := HBoxContainer.new()
	insp_cell_box.add_child(cell_hdr)
	lbl_cell_title = Label.new()
	lbl_cell_title.text = tr_key("ui.hud.tile_info_title")
	lbl_cell_title.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	lbl_cell_title.add_theme_color_override("font_color", Color(0.95, 0.84, 0.42))
	cell_hdr.add_child(lbl_cell_title)

	var btn_cell_close := Button.new()
	btn_cell_close.text = "✕"
	btn_cell_close.focus_mode = Control.FOCUS_NONE
	btn_cell_close.pressed.connect(func() -> void:
		inspect_cell = Vector2i(-1, -1)
		hud_dirty = true
		queue_redraw()
	)
	cell_hdr.add_child(btn_cell_close)

	lbl_cell_body = Label.new()
	lbl_cell_body.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
	insp_cell_box.add_child(lbl_cell_body)

	cell_actions_box = VBoxContainer.new()
	cell_actions_box.add_theme_constant_override("separation", 4)
	insp_cell_box.add_child(cell_actions_box)

	# 8. Bottom-right: Clock / Season / Weather / Speed (draggable)
	clock_panel = _make_nuwa_window("clock", "bl", Vector2(180, 90), false)
	clock_panel.anchor_left = 1.0; clock_panel.anchor_right = 1.0
	clock_panel.anchor_top = 1.0; clock_panel.anchor_bottom = 1.0
	clock_panel.grow_horizontal = Control.GROW_DIRECTION_BEGIN
	clock_panel.grow_vertical = Control.GROW_DIRECTION_BEGIN
	clock_panel.offset_right = -4.0
	clock_panel.add_theme_stylebox_override("panel", _make_panel_style(Color(0.07, 0.09, 0.13, 0.92), Color(0.30, 0.36, 0.44, 0.95), 6))
	root.add_child(clock_panel)

	var clk_v := VBoxContainer.new()
	clk_v.add_theme_constant_override("separation", 2)
	clock_panel.add_child(clk_v)

	lbl_clock_time = Label.new()
	lbl_clock_time.text = "☀️ 06:00"
	lbl_clock_time.horizontal_alignment = HORIZONTAL_ALIGNMENT_RIGHT
	clk_v.add_child(lbl_clock_time)

	lbl_clock_sub = Label.new()
	lbl_clock_sub.text = "春 1 · Tick 0 · " + tr_key("ui.hud.weather_placeholder")
	lbl_clock_sub.horizontal_alignment = HORIZONTAL_ALIGNMENT_RIGHT
	lbl_clock_sub.add_theme_color_override("font_color", Color(0.76, 0.82, 0.88))
	clk_v.add_child(lbl_clock_sub)

	var sp_row := HBoxContainer.new()
	sp_row.alignment = BoxContainer.ALIGNMENT_END
	sp_row.add_theme_constant_override("separation", 4)
	clk_v.add_child(sp_row)

	var btn_ctr := Button.new()
	btn_ctr.text = tr_key("ui.hud.btn_center")
	btn_ctr.focus_mode = Control.FOCUS_NONE
	btn_ctr.pressed.connect(center_on_camp)
	sp_row.add_child(btn_ctr)

	btn_follow = Button.new()
	btn_follow.text = tr_key("ui.hud.btn_follow")
	btn_follow.focus_mode = Control.FOCUS_NONE
	btn_follow.pressed.connect(toggle_follow)
	sp_row.add_child(btn_follow)

	for i in range(SPEEDS.size()):
		var sp_val: int = SPEEDS[i]
		var sb := Button.new()
		sb.text = SPEED_LABELS[i]
		sb.custom_minimum_size = Vector2(30, 0)
		sb.focus_mode = Control.FOCUS_NONE
		sb.pressed.connect(func() -> void: send_speed(sp_val))
		sp_row.add_child(sb)
		speed_buttons[sp_val] = sb

	# 9. Bottom RimWorld 14-button Function Bar
	bottom_bar_panel = PanelContainer.new()
	bottom_bar_panel.anchor_left = 0.0; bottom_bar_panel.anchor_right = 1.0
	bottom_bar_panel.anchor_top = 1.0; bottom_bar_panel.anchor_bottom = 1.0
	bottom_bar_panel.add_theme_stylebox_override("panel", _make_panel_style(Color(0.06, 0.08, 0.11, 0.96), Color(0.28, 0.34, 0.42, 0.96), 4))
	root.add_child(bottom_bar_panel)

	var b_row := HBoxContainer.new()
	b_row.alignment = BoxContainer.ALIGNMENT_CENTER
	b_row.add_theme_constant_override("separation", 4)
	bottom_bar_panel.add_child(b_row)

	for mdef in I18n.MENU_DEFS:
		var mid: String = mdef["id"]
		var mlabel: String = mdef["label"]
		var mb := Button.new()
		mb.text = mlabel
		mb.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		mb.focus_mode = Control.FOCUS_NONE
		mb.pressed.connect(func() -> void: _on_menu_button(mid, mlabel))
		b_row.add_child(mb)
		menu_buttons[mid] = mb

	# 10. Tool banner & Toast
	tool_banner = PanelContainer.new()
	tool_banner.visible = false
	tool_banner.anchor_left = 0.5; tool_banner.anchor_right = 0.5
	tool_banner.anchor_top = 0.0; tool_banner.anchor_bottom = 0.0
	tool_banner.grow_horizontal = Control.GROW_DIRECTION_BOTH
	tool_banner.mouse_filter = Control.MOUSE_FILTER_IGNORE
	tool_banner.add_theme_stylebox_override("panel", _make_panel_style(Color(0.14, 0.24, 0.34, 0.92), Color(0.42, 0.80, 0.96, 0.95), 5))
	root.add_child(tool_banner)
	tool_banner_label = Label.new()
	tool_banner.add_child(tool_banner_label)

	toast_panel = PanelContainer.new()
	toast_panel.visible = false
	toast_panel.anchor_left = 0.5; toast_panel.anchor_right = 0.5
	toast_panel.anchor_top = 1.0; toast_panel.anchor_bottom = 1.0
	toast_panel.grow_horizontal = Control.GROW_DIRECTION_BOTH
	toast_panel.mouse_filter = Control.MOUSE_FILTER_IGNORE
	toast_panel.add_theme_stylebox_override("panel", _make_panel_style(Color(0.12, 0.10, 0.14, 0.95), Color(0.86, 0.68, 0.36, 0.95), 6))
	root.add_child(toast_panel)
	toast_label = Label.new()
	toast_panel.add_child(toast_label)

	# Build Modals
	_setup_architect_window(root)
	_setup_prefab_window(root)
	_setup_work_window(root)
	_setup_research_window(root)
	_setup_ai_window(root)
	_setup_debug_window(root)
	_setup_menu_window(root)

func _on_menu_button(mid: String, mlabel: String) -> void:
	match mid:
		"architect": _toggle_modal(arch_win)
		"prefab": _toggle_modal(prefab_win)
		"work": _toggle_modal(work_win)
		"research": _toggle_modal(research_win)
		"ai": _toggle_modal(ai_win)
		"debug": _toggle_modal(debug_win)
		"menu": _toggle_modal(menu_win)
		_: _show_toast(tr_key("ui.hud.placeholder_msg").format({"name": mlabel}))

# ---- Architect Modal ----
func _setup_architect_window(root: Control) -> void:
	arch_win = _make_modal("arch", 460.0)
	root.add_child(arch_win)
	var v := VBoxContainer.new()
	v.add_theme_constant_override("separation", 6)
	arch_win.add_child(v)
	var title := Label.new()
	title.text = tr_key("ui.arch.title")
	title.add_theme_color_override("font_color", Color(0.95, 0.84, 0.44))
	v.add_child(title)
	var sc := ScrollContainer.new()
	sc.size_flags_vertical = Control.SIZE_EXPAND_FILL
	sc.custom_minimum_size = Vector2(0, 290)
	sc.horizontal_scroll_mode = ScrollContainer.SCROLL_MODE_DISABLED
	v.add_child(sc)
	arch_content = VBoxContainer.new()
	arch_content.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	arch_content.add_theme_constant_override("separation", 6)
	sc.add_child(arch_content)
	var foot := HBoxContainer.new()
	foot.alignment = BoxContainer.ALIGNMENT_END
	v.add_child(foot)
	var bc := Button.new()
	bc.text = tr_key("ui.arch.close")
	bc.focus_mode = Control.FOCUS_NONE
	bc.pressed.connect(func() -> void: arch_win.visible = false)
	foot.add_child(bc)

func _rebuild_architect_window() -> void:
	if not arch_content:
		return
	var defs_v = snap.get("blueprint_defs", [])
	var defs: Array = defs_v if defs_v is Array else []
	var sig := str(defs.size())
	if sig == arch_built_sig and arch_content.get_child_count() > 0:
		return
	arch_built_sig = sig
	for ch in arch_content.get_children():
		ch.queue_free()

	# Tools row (Erase & Designate Fetch Water)
	var tool_row := HBoxContainer.new()
	tool_row.add_theme_constant_override("separation", 6)
	arch_content.add_child(tool_row)
	var b_erase := Button.new()
	b_erase.text = "✖ " + tr_key("ui.arch.erase_btn")
	b_erase.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	b_erase.focus_mode = Control.FOCUS_NONE
	b_erase.pressed.connect(func() -> void:
		_enter_tool_mode("erase", "", "", "")
		arch_win.visible = false
	)
	tool_row.add_child(b_erase)
	var b_fw := Button.new()
	b_fw.text = "🪣 " + tr_key("ui.arch.fetch_water")
	b_fw.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	b_fw.focus_mode = Control.FOCUS_NONE
	b_fw.pressed.connect(func() -> void:
		_enter_tool_mode("designate", "", "", "fetch_water")
		arch_win.visible = false
	)
	tool_row.add_child(b_fw)

	var by_cat: Dictionary = {}
	for d in defs:
		if not (d is Dictionary): continue
		var cat := str(d.get("category", "misc"))
		if not by_cat.has(cat):
			by_cat[cat] = []
		(by_cat[cat] as Array).append(d)

	var cats: Array = by_cat.keys()
	cats.sort()
	for cat in cats:
		var chdr := Label.new()
		chdr.text = I18n.category_name(str(cat))
		chdr.add_theme_color_override("font_color", Color(0.68, 0.86, 0.96))
		arch_content.add_child(chdr)
		var g := GridContainer.new()
		g.columns = 2
		g.add_theme_constant_override("h_separation", 6)
		g.add_theme_constant_override("v_separation", 4)
		arch_content.add_child(g)
		for d in by_cat[cat]:
			var st := str(d.get("structure", ""))
			var cost_parts: Array[String] = []
			var needs = d.get("needs", {})
			if needs is Dictionary:
				var nk: Array = needs.keys()
				nk.sort()
				for k in nk:
					cost_parts.append("%s×%d" % [I18n.item_name(str(k)), int(needs[k])])
			var label := I18n.structure_name(st)
			if not cost_parts.is_empty():
				label += " (" + " ".join(cost_parts) + ")"
			var btn := Button.new()
			btn.text = label
			btn.size_flags_horizontal = Control.SIZE_EXPAND_FILL
			btn.focus_mode = Control.FOCUS_NONE
			var st_cap := st
			btn.pressed.connect(func() -> void:
				_enter_tool_mode("blueprint", st_cap, "", "")
				arch_win.visible = false
			)
			g.add_child(btn)

# ---- Prefab Modal ----
func _setup_prefab_window(root: Control) -> void:
	prefab_win = _make_modal("prefab", 420.0)
	root.add_child(prefab_win)
	var v := VBoxContainer.new()
	v.add_theme_constant_override("separation", 6)
	prefab_win.add_child(v)
	var title := Label.new()
	title.text = tr_key("ui.prefab.title")
	title.add_theme_color_override("font_color", Color(0.95, 0.84, 0.44))
	v.add_child(title)
	prefab_content = VBoxContainer.new()
	prefab_content.add_theme_constant_override("separation", 6)
	v.add_child(prefab_content)
	var foot := HBoxContainer.new()
	foot.alignment = BoxContainer.ALIGNMENT_END
	v.add_child(foot)
	var bc := Button.new()
	bc.text = tr_key("ui.prefab.close")
	bc.focus_mode = Control.FOCUS_NONE
	bc.pressed.connect(func() -> void: prefab_win.visible = false)
	foot.add_child(bc)

func _rebuild_prefab_window() -> void:
	if not prefab_content:
		return
	var prefabs_v = snap.get("prefabs", [])
	var prefabs: Array = prefabs_v if prefabs_v is Array else []
	var sig := str(prefabs.size())
	if sig == prefab_built_sig and prefab_content.get_child_count() > 0:
		return
	prefab_built_sig = sig
	for ch in prefab_content.get_children():
		ch.queue_free()
	if prefabs.is_empty():
		var empty := Label.new()
		empty.text = tr_key("ui.prefab.empty")
		prefab_content.add_child(empty)
		return
	for pf in prefabs:
		if not (pf is Dictionary): continue
		var pid := str(pf.get("id", ""))
		var w := int(pf.get("w", 1))
		var h := int(pf.get("h", 1))
		var total_parts: Array[String] = []
		var tn = pf.get("total_needs", {})
		if tn is Dictionary:
			for k in tn.keys():
				total_parts.append("%s×%d" % [I18n.item_name(str(k)), int(tn[k])])
		var row := HBoxContainer.new()
		row.add_theme_constant_override("separation", 8)
		prefab_content.add_child(row)
		var l := Label.new()
		l.text = "%s (%dx%d) — %s" % [I18n.structure_name(pid), w, h, " ".join(total_parts)]
		l.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		l.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
		row.add_child(l)
		var b := Button.new()
		b.text = tr_key("ui.prefab.place")
		b.focus_mode = Control.FOCUS_NONE
		var pid_cap := pid
		b.pressed.connect(func() -> void:
			tool_prefab_rot = 0
			_enter_tool_mode("prefab", "", pid_cap, "")
			prefab_win.visible = false
		)
		row.add_child(b)

# ---- Work Priority Modal ----
func _setup_work_window(root: Control) -> void:
	work_win = _make_modal("work", 580.0)
	root.add_child(work_win)
	var v := VBoxContainer.new()
	v.add_theme_constant_override("separation", 6)
	work_win.add_child(v)
	var title := Label.new()
	title.text = tr_key("ui.work.title")
	title.add_theme_color_override("font_color", Color(0.95, 0.84, 0.44))
	v.add_child(title)
	var sc := ScrollContainer.new()
	sc.size_flags_vertical = Control.SIZE_EXPAND_FILL
	sc.custom_minimum_size = Vector2(0, 260)
	v.add_child(sc)
	work_grid = GridContainer.new()
	work_grid.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	work_grid.add_theme_constant_override("h_separation", 6)
	work_grid.add_theme_constant_override("v_separation", 4)
	sc.add_child(work_grid)
	var hint := Label.new()
	hint.text = tr_key("ui.work.hint")
	hint.add_theme_color_override("font_color", Color(0.72, 0.78, 0.86))
	v.add_child(hint)
	var foot := HBoxContainer.new()
	foot.alignment = BoxContainer.ALIGNMENT_END
	v.add_child(foot)
	var bc := Button.new()
	bc.text = tr_key("ui.work.close")
	bc.focus_mode = Control.FOCUS_NONE
	bc.pressed.connect(func() -> void: work_win.visible = false)
	foot.add_child(bc)

func _rebuild_work_window() -> void:
	if not work_grid:
		return
	var groups_v = snap.get("work_groups", ["construction", "hauling", "gathering", "production", "research", "social"])
	var groups: Array = groups_v if groups_v is Array else []
	var pawns: Array = snap.get("pawns", []) if snap.get("pawns") is Array else []
	# Always render into work_grid; track signature for live snapshot refreshes
	var wsig_build := ""
	for wp_p in pawns:
		if wp_p is Dictionary: wsig_build += str(wp_p.get("id", "")) + ","
	work_built_sig = wsig_build
	for ch in work_grid.get_children():
		ch.queue_free()
	work_grid.columns = groups.size() + 1
	var corner := Label.new(); corner.text = ""; work_grid.add_child(corner)
	for g in groups:
		var gh := Label.new()
		gh.text = I18n.work_group_name(str(g))
		gh.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
		gh.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		gh.add_theme_color_override("font_color", Color(0.68, 0.86, 0.96))
		work_grid.add_child(gh)
	for p in pawns:
		if not (p is Dictionary): continue
		var pid := int(p.get("id", 0))
		var pl := Label.new()
		pl.text = str(p.get("name", "?"))
		work_grid.add_child(pl)
		var wp: Dictionary = p.get("work_priorities", {}) if p.get("work_priorities") is Dictionary else {}
		for g in groups:
			var gstr := str(g)
			var cur := int(wp.get(gstr, 3))
			var b := Button.new()
			b.text = "✕" if cur == 0 else str(cur)
			b.size_flags_horizontal = Control.SIZE_EXPAND_FILL
			b.focus_mode = Control.FOCUS_NONE
			var col := Color(0.65, 0.65, 0.65)
			if cur == 1: col = Color(0.45, 0.95, 0.55)
			elif cur == 2: col = Color(0.85, 0.92, 0.45)
			elif cur == 3: col = Color(0.95, 0.78, 0.42)
			elif cur == 4: col = Color(0.88, 0.58, 0.42)
			elif cur == 0: col = Color(0.88, 0.36, 0.36)
			b.add_theme_color_override("font_color", col)
			var next_val := (cur + 1) if cur < 4 else 0
			var cap_pid := pid
			var cap_g := gstr
			var cap_next := next_val
			b.pressed.connect(func() -> void:
				_send_json_line({"type": "work", "pawn_id": cap_pid, "group": cap_g, "priority": cap_next})
				# optimistic visual update until next snapshot
				if p.has("work_priorities") and p["work_priorities"] is Dictionary:
					p["work_priorities"][cap_g] = cap_next
				_rebuild_work_window()
			)
			work_grid.add_child(b)

# ---- Research Modal ----
func _setup_research_window(root: Control) -> void:
	research_win = _make_modal("research", 460.0)
	root.add_child(research_win)
	var v := VBoxContainer.new()
	v.add_theme_constant_override("separation", 6)
	research_win.add_child(v)
	var title := Label.new()
	title.text = tr_key("ui.research.title")
	title.add_theme_color_override("font_color", Color(0.95, 0.84, 0.44))
	v.add_child(title)
	lbl_res_points = Label.new()
	v.add_child(lbl_res_points)
	lbl_res_current = Label.new()
	v.add_child(lbl_res_current)
	res_list_box = VBoxContainer.new()
	res_list_box.add_theme_constant_override("separation", 5)
	v.add_child(res_list_box)
	var foot := HBoxContainer.new()
	foot.alignment = BoxContainer.ALIGNMENT_END
	v.add_child(foot)
	var bc := Button.new()
	bc.text = tr_key("ui.research.close")
	bc.focus_mode = Control.FOCUS_NONE
	bc.pressed.connect(func() -> void: research_win.visible = false)
	foot.add_child(bc)

func _rebuild_research_window() -> void:
	if not res_list_box:
		return
	var r_v = snap.get("research", {})
	var pts := float(r_v.get("points", 0.0)) if r_v is Dictionary else 0.0
	var cur := ""
	var unlocked: Array = []
	if r_v is Dictionary:
		var cv = r_v.get("current", null)
		cur = "" if (cv == null or str(cv) == "") else str(cv)
		var uv = r_v.get("unlocked", [])
		if uv is Array: unlocked = uv
	lbl_res_points.text = tr_key("ui.research.points").format({"points": "%.1f" % pts})
	lbl_res_current.text = tr_key("ui.research.current").format({
		"tech": tr_key("ui.research.none") if cur == "" else I18n.tech_name(cur)
	})
	for ch in res_list_box.get_children():
		ch.queue_free()
	for td in I18n.TECHS:
		var tid: String = td["id"]
		var tname: String = td["name"]
		var tcost: int = td["cost"]
		var row := HBoxContainer.new()
		row.add_theme_constant_override("separation", 8)
		res_list_box.add_child(row)
		var l := Label.new()
		l.text = "%s (%d)" % [tname, tcost]
		l.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		row.add_child(l)
		var b := Button.new()
		b.focus_mode = Control.FOCUS_NONE
		if unlocked.has(tid):
			b.text = tr_key("ui.research.unlocked")
			b.disabled = true
		elif tid == cur:
			b.text = "● " + tr_key("ui.research.select")
			b.disabled = true
		else:
			b.text = tr_key("ui.research.select")
			var cap_tid := tid
			b.pressed.connect(func() -> void:
				_send_json_line({"type": "tech", "id": cap_tid})
			)
		row.add_child(b)

# ---- Debug Console Modal ----
func _setup_debug_window(root: Control) -> void:
	debug_win = _make_modal("debug", 660.0)
	_restore_anchors(debug_win, 0.0, 1.0, 0.0, 1.0, Control.GROW_DIRECTION_END, Control.GROW_DIRECTION_BEGIN)
	root.add_child(debug_win)
	var v := VBoxContainer.new()
	v.add_theme_constant_override("separation", 6)
	debug_win.add_child(v)
	var hdr := HBoxContainer.new()
	hdr.add_theme_constant_override("separation", 6)
	v.add_child(hdr)
	var title := Label.new()
	title.text = tr_key("ui.debug.title")
	title.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	title.add_theme_color_override("font_color", Color(0.95, 0.84, 0.44))
	hdr.add_child(title)
	opt_dbg_pawn = OptionButton.new()
	opt_dbg_pawn.add_item(tr_key("ui.debug.all_pawns"), 0)
	opt_dbg_pawn.item_selected.connect(func(_i: int) -> void: _refresh_debug_log())
	hdr.add_child(opt_dbg_pawn)
	opt_dbg_src = OptionButton.new()
	opt_dbg_src.add_item(tr_key("ui.debug.all_sources"), 0)
	opt_dbg_src.add_item(tr_key("ui.debug.src_l2"), 1)
	opt_dbg_src.add_item(tr_key("ui.debug.src_l3"), 2)
	opt_dbg_src.add_item(tr_key("ui.debug.src_player"), 3)
	opt_dbg_src.item_selected.connect(func(_i: int) -> void: _refresh_debug_log())
	hdr.add_child(opt_dbg_src)
	var b_clr := Button.new()
	b_clr.text = tr_key("ui.debug.clear")
	b_clr.focus_mode = Control.FOCUS_NONE
	b_clr.pressed.connect(func() -> void:
		debug_entries.clear()
		debug_cleared_before_tick = int(snap.get("tick", 0))
		dbg_last_sig = ""
		_refresh_debug_log()
	)
	hdr.add_child(b_clr)
	var b_cls := Button.new()
	b_cls.text = tr_key("ui.debug.close")
	b_cls.focus_mode = Control.FOCUS_NONE
	b_cls.pressed.connect(func() -> void: debug_win.visible = false)
	hdr.add_child(b_cls)

	var sc := ScrollContainer.new()
	sc.size_flags_vertical = Control.SIZE_EXPAND_FILL
	sc.custom_minimum_size = Vector2(0, 290)
	v.add_child(sc)
	txt_dbg_log = Label.new()
	txt_dbg_log.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	txt_dbg_log.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
	txt_dbg_log.text = tr_key("ui.debug.empty")
	sc.add_child(txt_dbg_log)

func _ingest_debug_records() -> void:
	var decs = snap.get("decisions", [])
	if decs is Array:
		for d in decs:
			if not (d is Dictionary): continue
			var tk := int(d.get("tick", 0))
			if tk <= debug_cleared_before_tick: continue
			var pname := str(d.get("pawn_name", d.get("pawn_id", "?")))
			var act := str(d.get("action", d.get("chosen", "")))
			var src := str(d.get("decided_by", ""))
			var key := "d|%d|%s|%s|%s" % [tk, pname, act, src]
			if debug_seen.has(key): continue
			debug_seen[key] = true
			debug_entries.push_front({
				"tick": tk,
				"pawn": pname,
				"src": src,
				"text": "[%d] %s：%s ← %s" % [tk, pname, I18n.action_name(act), I18n.source_name(src)],
			})
	var ai_obj = snap.get("ai", null)
	if ai_obj is Dictionary:
		var audits = ai_obj.get("audit", [])
		if audits is Array:
			for a in audits:
				if not (a is Dictionary): continue
				var tk := int(a.get("tick", 0))
				if tk <= debug_cleared_before_tick: continue
				var pid := int(a.get("pawn_id", -1))
				var p_obj := _find_pawn(pid)
				var pname := str(p_obj.get("name", "#%d" % pid)) if not p_obj.is_empty() else "#%d" % pid
				var st := str(a.get("status", ""))
				var rs := str(a.get("reason", ""))
				var goal := str(a.get("goal", ""))
				var key := "a|%d|%d|%s|%s|%s" % [tk, pid, st, rs, goal]
				if debug_seen.has(key): continue
				debug_seen[key] = true
				var rat := str(a.get("rationale", ""))
				var err := str(a.get("error", ""))
				var line := "[%d] %s AI[%s/%s] 目標：%s" % [tk, pname, st, rs, goal]
				if rat != "": line += " | 理由：" + rat
				if err != "": line += " | 錯誤：" + err
				debug_entries.push_front({"tick": tk, "pawn": pname, "src": "l3", "text": line})
	while debug_entries.size() > MAX_DEBUG_ENTRIES:
		debug_entries.pop_back()

func _refresh_debug_log() -> void:
	if not txt_dbg_log or not debug_win or not debug_win.visible:
		return
	# Sync pawn filter options
	var pawns: Array = snap.get("pawns", []) if snap.get("pawns") is Array else []
	if opt_dbg_pawn.item_count != pawns.size() + 1:
		var prev_sel := opt_dbg_pawn.selected
		opt_dbg_pawn.clear()
		opt_dbg_pawn.add_item(tr_key("ui.debug.all_pawns"), 0)
		for i in range(pawns.size()):
			if pawns[i] is Dictionary:
				opt_dbg_pawn.add_item(str(pawns[i].get("name", "?")), i + 1)
		opt_dbg_pawn.selected = clampi(prev_sel, 0, opt_dbg_pawn.item_count - 1)
	var filter_pawn := "" if opt_dbg_pawn.selected <= 0 else opt_dbg_pawn.get_item_text(opt_dbg_pawn.selected)
	var src_mode := opt_dbg_src.selected
	var lines: Array[String] = []
	for e in debug_entries:
		if filter_pawn != "" and str(e.get("pawn", "")) != filter_pawn:
			continue
		var src := str(e.get("src", ""))
		if src_mode == 1 and not src.begins_with("l2"): continue
		if src_mode == 2 and src != "l3": continue
		if src_mode == 3 and src != "player": continue
		lines.append(str(e.get("text", "")))
		if lines.size() >= 120:
			break
	txt_dbg_log.text = tr_key("ui.debug.empty") if lines.is_empty() else "\n".join(lines)

# ---- AI Settings Modal ----
func _setup_ai_window(root: Control) -> void:
	ai_win = _make_modal("ai", 460.0)
	root.add_child(ai_win)
	var v := VBoxContainer.new()
	v.add_theme_constant_override("separation", 8)
	ai_win.add_child(v)

	lbl_ai_title = Label.new()
	lbl_ai_title.text = tr_key("ui.ai.title")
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
	var b_save := Button.new(); b_save.text = tr_key("ui.ai.save"); b_save.focus_mode = Control.FOCUS_NONE; b_save.pressed.connect(_on_ai_save); btn_row.add_child(b_save)
	var b_test := Button.new(); b_test.text = tr_key("ui.ai.test"); b_test.focus_mode = Control.FOCUS_NONE; b_test.pressed.connect(_on_ai_test); btn_row.add_child(b_test)
	var b_sel := Button.new(); b_sel.text = tr_key("ui.ai.update_sel"); b_sel.focus_mode = Control.FOCUS_NONE; b_sel.pressed.connect(func() -> void: _on_ai_manual(false)); btn_row.add_child(b_sel)
	var b_all := Button.new(); b_all.text = tr_key("ui.ai.update_all"); b_all.focus_mode = Control.FOCUS_NONE; b_all.pressed.connect(func() -> void: _on_ai_manual(true)); btn_row.add_child(b_all)

	lbl_ai_status = Label.new()
	lbl_ai_status.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
	lbl_ai_status.add_theme_color_override("font_color", Color(0.75, 0.90, 0.80))
	v.add_child(lbl_ai_status)

	lbl_ai_info = Label.new()
	lbl_ai_info.text = tr_key("ui.ai.pending_info").format({"pending": 0, "last": tr_key("ui.ai.none")})
	lbl_ai_info.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
	lbl_ai_info.add_theme_color_override("font_color", Color(0.78, 0.82, 0.88))
	v.add_child(lbl_ai_info)

	lbl_ai_hint = Label.new()
	lbl_ai_hint.text = tr_key("ui.ai.hint")
	lbl_ai_hint.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
	lbl_ai_hint.add_theme_color_override("font_color", Color(0.68, 0.74, 0.80))
	v.add_child(lbl_ai_hint)

	var foot := HBoxContainer.new()
	foot.alignment = BoxContainer.ALIGNMENT_END
	v.add_child(foot)
	var b_close := Button.new()
	b_close.text = tr_key("ui.ai.close")
	b_close.focus_mode = Control.FOCUS_NONE
	b_close.pressed.connect(func() -> void: ai_win.visible = false)
	foot.add_child(b_close)
	_fill_ai_form()

# ---- Menu / Font Settings Modal ----
func _setup_menu_window(root: Control) -> void:
	menu_win = _make_modal("menu", 410.0)
	root.add_child(menu_win)
	var v := VBoxContainer.new()
	v.add_theme_constant_override("separation", 8)
	menu_win.add_child(v)

	lbl_menu_title = Label.new()
	lbl_menu_title.text = tr_key("ui.menu.title")
	lbl_menu_title.add_theme_color_override("font_color", Color(0.95, 0.84, 0.44))
	v.add_child(lbl_menu_title)

	var sz_lbl := Label.new(); sz_lbl.text = tr_key("ui.menu.font_size"); v.add_child(sz_lbl)
	var ctrl_row := HBoxContainer.new()
	ctrl_row.add_theme_constant_override("separation", 10)
	v.add_child(ctrl_row)
	slider_font_size = HSlider.new()
	slider_font_size.min_value = MIN_FONT_SIZE; slider_font_size.max_value = MAX_FONT_SIZE; slider_font_size.step = 1
	slider_font_size.value = ui_font_size; slider_font_size.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	slider_font_size.value_changed.connect(func(val: float) -> void:
		if not _syncing_font_controls: _set_font_size(int(round(val)), true)
	)
	ctrl_row.add_child(slider_font_size)
	spin_font_size = SpinBox.new()
	spin_font_size.min_value = MIN_FONT_SIZE; spin_font_size.max_value = MAX_FONT_SIZE; spin_font_size.step = 1
	spin_font_size.value = ui_font_size
	spin_font_size.value_changed.connect(func(val: float) -> void:
		if not _syncing_font_controls: _set_font_size(int(round(val)), true)
	)
	ctrl_row.add_child(spin_font_size)

	var preset_row := HBoxContainer.new()
	preset_row.add_theme_constant_override("separation", 6)
	v.add_child(preset_row)
	for pr in [["ui.menu.preset_sm", 14], ["ui.menu.preset_md", 16], ["ui.menu.preset_lg", 20], ["ui.menu.preset_xl", 24]]:
		var pb := Button.new()
		pb.text = tr_key(pr[0])
		pb.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		pb.focus_mode = Control.FOCUS_NONE
		var psz: int = pr[1]
		pb.pressed.connect(func() -> void: _set_font_size(psz, true))
		preset_row.add_child(pb)

	v.add_child(HSeparator.new())

	var csz_lbl := Label.new(); csz_lbl.text = tr_key("ui.menu.content_font_size"); v.add_child(csz_lbl)
	var cctrl_row := HBoxContainer.new()
	cctrl_row.add_theme_constant_override("separation", 10)
	v.add_child(cctrl_row)
	slider_content_font_size = HSlider.new()
	slider_content_font_size.min_value = MIN_CONTENT_FONT_SIZE; slider_content_font_size.max_value = MAX_CONTENT_FONT_SIZE; slider_content_font_size.step = 1
	slider_content_font_size.value = content_font_size; slider_content_font_size.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	slider_content_font_size.value_changed.connect(func(val: float) -> void:
		if not _syncing_font_controls: _set_content_font_size(int(round(val)), true)
	)
	cctrl_row.add_child(slider_content_font_size)
	spin_content_font_size = SpinBox.new()
	spin_content_font_size.min_value = MIN_CONTENT_FONT_SIZE; spin_content_font_size.max_value = MAX_CONTENT_FONT_SIZE; spin_content_font_size.step = 1
	spin_content_font_size.value = content_font_size
	spin_content_font_size.value_changed.connect(func(val: float) -> void:
		if not _syncing_font_controls: _set_content_font_size(int(round(val)), true)
	)
	cctrl_row.add_child(spin_content_font_size)

	var cpreset_row := HBoxContainer.new()
	cpreset_row.add_theme_constant_override("separation", 6)
	v.add_child(cpreset_row)
	for pr in [["ui.menu.c_preset_sm", 12], ["ui.menu.preset_md", 16], ["ui.menu.preset_lg", 20], ["ui.menu.preset_xl", 24]]:
		var cpb := Button.new()
		cpb.text = tr_key(pr[0])
		cpb.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		cpb.focus_mode = Control.FOCUS_NONE
		var cpsz: int = pr[1]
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
		saved_win_rects.clear()
		for w in all_windows:
			w.clear_custom_rect()
		_set_font_size(DEFAULT_FONT_SIZE, false)
		_set_content_font_size(DEFAULT_CONTENT_FONT_SIZE, true)
	)
	foot.add_child(b_reset)
	var b_close := Button.new()
	b_close.text = tr_key("ui.menu.close")
	b_close.focus_mode = Control.FOCUS_NONE
	b_close.pressed.connect(func() -> void: menu_win.visible = false)
	foot.add_child(b_close)

# ---- AI Persistence & Actions ----
func _load_ai_settings() -> void:
	if not FileAccess.file_exists(AI_SETTINGS_PATH):
		return
	var f := FileAccess.open(AI_SETTINGS_PATH, FileAccess.READ)
	if not f: return
	var parsed = JSON.parse_string(f.get_as_text())
	if parsed is Dictionary:
		if parsed.has("enabled"): ai_settings["enabled"] = bool(parsed["enabled"])
		if parsed.has("endpoint"): ai_settings["endpoint"] = str(parsed["endpoint"])
		if parsed.has("model"): ai_settings["model"] = str(parsed["model"])
		if parsed.has("api_key"): ai_settings["api_key"] = str(parsed["api_key"])
		if parsed.has("timeout_ms"): ai_settings["timeout_ms"] = clampi(int(round(float(parsed["timeout_ms"]))), 1000, 120000)
		if parsed.has("temperature"): ai_settings["temperature"] = float(parsed["temperature"])
		ai_settings_loaded = true

func _save_ai_settings_disk() -> void:
	var f := FileAccess.open(AI_SETTINGS_PATH, FileAccess.WRITE)
	if f: f.store_string(JSON.stringify(ai_settings, "  "))

func _fill_ai_form() -> void:
	if not chk_ai_enabled: return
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
	if not lbl_ai_status: return
	match op:
		"config":
			if ok:
				var res = v.get("result", {})
				var en := bool(res.get("enabled", ai_settings.get("enabled", false))) if res is Dictionary else bool(ai_settings.get("enabled", false))
				var ep := str(res.get("endpoint", ai_settings.get("endpoint", ""))) if res is Dictionary else str(ai_settings.get("endpoint", ""))
				var md := str(res.get("model", ai_settings.get("model", ""))) if res is Dictionary else str(ai_settings.get("model", ""))
				if md == "": md = tr_key("ui.ai.no_model")
				lbl_ai_status.text = tr_key("ui.ai.saved").format({"state": tr_key("ui.ai.state_on" if en else "ui.ai.state_off"), "endpoint": ep, "model": md})
				lbl_ai_status.add_theme_color_override("font_color", Color(0.50, 0.90, 0.58))
			else:
				lbl_ai_status.text = tr_key("ui.ai.save_fail").format({"error": err})
				lbl_ai_status.add_theme_color_override("font_color", Color(0.95, 0.50, 0.45))
		"test":
			if ok:
				var models_v = v.get("models", [])
				var names: Array[String] = []
				if models_v is Array:
					for m in models_v: names.append(str(m))
				lbl_ai_status.text = tr_key("ui.ai.test_ok").format({"models": ", ".join(names) if not names.is_empty() else tr_key("ui.ai.test_empty")})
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

# ---- Tool Modes ----
func _enter_tool_mode(mode: String, st: String, pf: String, dkind: String) -> void:
	tool_mode = mode
	tool_structure = st
	tool_prefab = pf
	tool_designate_kind = dkind
	_update_tool_banner()
	queue_redraw()

func _clear_tool_mode() -> void:
	tool_mode = ""
	tool_structure = ""
	tool_prefab = ""
	tool_designate_kind = ""
	_update_tool_banner()
	queue_redraw()

func _update_tool_banner() -> void:
	if not tool_banner or not tool_banner_label: return
	if tool_mode == "":
		tool_banner.visible = false
		return
	tool_banner.visible = true
	match tool_mode:
		"blueprint":
			tool_banner_label.text = tr_key("ui.hud.place_hint").format({"name": I18n.structure_name(tool_structure)})
		"prefab":
			tool_banner_label.text = tr_key("ui.hud.prefab_hint").format({"name": I18n.structure_name(tool_prefab)})
		"erase":
			tool_banner_label.text = tr_key("ui.hud.erase_hint")
		"designate":
			tool_banner_label.text = tr_key("ui.hud.designate_hint").format({"name": I18n.action_name("core:" + tool_designate_kind)})

func _is_typing_focus() -> bool:
	if _any_modal_visible():
		return true
	var fo := get_viewport().gui_get_focus_owner()
	return (fo is LineEdit) or (fo is TextEdit) or (fo is SpinBox)

# ---- Network & Core Subprocess ----
func _load_fallback_snapshot() -> void:
	var f := FileAccess.open("res://snapshot.json", FileAccess.READ)
	if f:
		var parsed = JSON.parse_string(f.get_as_text())
		if parsed is Dictionary:
			_apply_snapshot(parsed, false)

func _rebuild_lookup_maps() -> void:
	obj_map.clear()
	zone_map.clear()
	bp_map.clear()
	var objs = snap.get("objects", [])
	if objs is Array:
		for o in objs:
			if o is Dictionary:
				obj_map[Vector2i(int(o.get("x", 0)), int(o.get("y", 0)))] = o
	var zones = snap.get("zones", [])
	if zones is Array:
		for z in zones:
			if z is Dictionary:
				zone_map[Vector2i(int(z.get("x", 0)), int(z.get("y", 0)))] = int(z.get("kind", 5))
	var bps = snap.get("blueprints", [])
	if bps is Array:
		for b in bps:
			if b is Dictionary and not bool(b.get("done", false)) and not bool(b.get("cancelled", false)):
				bp_map[Vector2i(int(b.get("x", 0)), int(b.get("y", 0)))] = b

func _apply_snapshot(v: Dictionary, is_live: bool) -> void:
	snap = v
	_rebuild_lookup_maps()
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
	var pawns: Array = snap.get("pawns", []) if snap.get("pawns") is Array else []
	var alive_ids: Dictionary = {}
	for p in pawns:
		if p is Dictionary:
			var pid := int(p.get("id", -1))
			alive_ids[pid] = true
			var tile_c := Vector2(float(p.get("x", 0)) + 0.5, float(p.get("y", 0)) + 0.5) * TILE
			if (not pawn_vis_pos.has(pid)) or screenshot_requested or (pawn_vis_pos[pid] as Vector2).distance_to(tile_c) > TILE * 4.0:
				pawn_vis_pos[pid] = tile_c
	for old_id in pawn_vis_pos.keys():
		if not alive_ids.has(old_id):
			pawn_vis_pos.erase(old_id)
	if not pawns.is_empty():
		var found := false
		for p in pawns:
			if p is Dictionary and int(p.get("id", -1)) == selected:
				found = true
				break
		if not found:
			selected = int(pawns[0].get("id", 0))
	_ingest_debug_records()
	hud_dirty = true
	queue_redraw()
	if speech_overlay:
		speech_overlay.queue_redraw()

func center_on_camp() -> void:
	var pawns: Array = snap.get("pawns", []) if snap.get("pawns") is Array else []
	if not pawns.is_empty():
		var sum := Vector2.ZERO
		for p in pawns:
			if p is Dictionary:
				sum += Vector2(float(p.get("x", 0)) + 0.5, float(p.get("y", 0)) + 0.5) * TILE
		cam.position = sum / float(pawns.size())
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

func _send_json_line(d: Dictionary) -> bool:
	if peer.get_status() != StreamPeerTCP.STATUS_CONNECTED:
		return false
	var payload := JSON.stringify(d) + "\n"
	peer.put_data(payload.to_utf8_buffer())
	return true

func send_intent(action_id: String, params: Dictionary = {}) -> void:
	_send_json_line({"type": "intent", "pawn_id": selected, "action_id": action_id, "params": params})

func send_speed(v: int) -> void:
	current_speed = v
	if v > 0: last_nonzero_speed = v
	hud_dirty = true
	_send_json_line({"type": "speed", "value": v})

# ---- Main Loop ----
func _process(delta: float) -> void:
	elapsed_total += delta

	if toast_timer > 0.0:
		toast_timer -= delta
		if toast_timer <= 0.0 and toast_panel:
			toast_panel.visible = false

	# Poll TCP stream
	peer.poll()
	var st := peer.get_status()
	if st == StreamPeerTCP.STATUS_CONNECTED:
		if not live_connected:
			live_connected = true
			hud_dirty = true
			if ai_settings_loaded and not ai_config_synced:
				ai_config_synced = true
				var sync_cfg := ai_settings.duplicate()
				sync_cfg["timeout_ms"] = clampi(int(round(float(sync_cfg.get("timeout_ms", 30000)))), 1000, 120000)
				_send_json_line({"type": "ai_config", "config": sync_cfg})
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
						elif msg_t == "cmd_reply" and not bool(v.get("ok", true)):
							_show_toast("%s：%s" % [str(v.get("cmd", "")), str(v.get("error", "error"))], true)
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

	# Smoothly interpolate pawn visual positions
	var any_pawn_moved := false
	var lerp_alpha := minf(1.0, delta * 14.0)
	for p in snap.get("pawns", []):
		if not (p is Dictionary): continue
		var pid := int(p.get("id", -1))
		var target_p := Vector2(float(p.get("x", 0)) + 0.5, float(p.get("y", 0)) + 0.5) * TILE
		if not pawn_vis_pos.has(pid):
			pawn_vis_pos[pid] = target_p
			any_pawn_moved = true
		else:
			var cur_p: Vector2 = pawn_vis_pos[pid]
			if cur_p.distance_to(target_p) <= 0.25:
				if cur_p != target_p:
					pawn_vis_pos[pid] = target_p
					any_pawn_moved = true
			else:
				pawn_vis_pos[pid] = cur_p.lerp(target_p, lerp_alpha)
				any_pawn_moved = true
	if any_pawn_moved:
		queue_redraw()

	# Keyboard camera pan
	var move := Vector2.ZERO
	if not _is_typing_focus():
		if Input.is_key_pressed(KEY_W) or Input.is_key_pressed(KEY_UP): move.y -= 1.0
		if Input.is_key_pressed(KEY_S) or Input.is_key_pressed(KEY_DOWN): move.y += 1.0
		if Input.is_key_pressed(KEY_A) or Input.is_key_pressed(KEY_LEFT): move.x -= 1.0
		if Input.is_key_pressed(KEY_D) or Input.is_key_pressed(KEY_RIGHT): move.x += 1.0
	if move != Vector2.ZERO:
		follow_selected = false
		var boost := 1.8 if Input.is_key_pressed(KEY_SHIFT) else 1.0
		cam.position += move.normalized() * PAN_SPEED * boost * delta / cam.zoom.x
		queue_redraw()
		hud_dirty = true
	elif follow_selected:
		var sp := _find_pawn(selected)
		if not sp.is_empty():
			var target := _pawn_world_pos(sp)
			cam.position = cam.position.lerp(target, clampf(delta * 8.0, 0.0, 1.0))
			queue_redraw()

	var mw := float(snap.get("w", 100)) * TILE
	var mh := float(snap.get("h", 100)) * TILE
	cam.position.x = clampf(cam.position.x, -TILE * 4.0, mw + TILE * 4.0)
	cam.position.y = clampf(cam.position.y, -TILE * 4.0, mh + TILE * 4.0)

	# Day/night color temperature overlay
	var t_v = snap.get("time", null)
	if t_v is Dictionary:
		daynight_rect.color = _sample_daynight_tint(float(t_v.get("hour", 12.0)))
	else:
		daynight_rect.color = Color(0, 0, 0, 0)

	# Update hovered tile coordinate
	var wp := get_global_mouse_position()
	var nh := Vector2i(int(floor(wp.x / TILE)), int(floor(wp.y / TILE)))
	if nh != hover_cell:
		hover_cell = nh
		hud_dirty = true
		if tool_mode != "":
			queue_redraw()

	if hud_dirty or int(snap.get("tick", -1)) != last_hud_tick:
		_refresh_hud()
		hud_dirty = false
		last_hud_tick = int(snap.get("tick", -1))

	if speech_overlay:
		speech_overlay.queue_redraw()

	if screenshot_requested:
		if screenshot_countdown < 0 and (live_snapshot_received or elapsed_total >= 4.5):
			screenshot_countdown = 2
		elif screenshot_countdown > 0:
			screenshot_countdown -= 1
			if screenshot_countdown == 0:
				await RenderingServer.frame_post_draw
				get_viewport().get_texture().get_image().save_png(screenshot_path)
				_cleanup_core()
				get_tree().quit()

func _find_pawn(pid: int) -> Dictionary:
	var pawns = snap.get("pawns", [])
	if pawns is Array:
		for p in pawns:
			if p is Dictionary and int(p.get("id", -1)) == pid:
				return p
	return {}

func _stock_val(stock: Dictionary, key: String) -> int:
	return int(stock.get(key, 0))

# ---- HUD Refresh ----
func _refresh_hud() -> void:
	# Connection status
	if live_connected:
		lbl_status.text = tr_key("ui.status.connected")
		lbl_status.add_theme_color_override("font_color", Color(0.45, 0.90, 0.55))
	elif not core_spawned or peer.get_status() == StreamPeerTCP.STATUS_CONNECTING:
		lbl_status.text = tr_key("ui.status.connecting")
		lbl_status.add_theme_color_override("font_color", Color(0.95, 0.80, 0.38))
	else:
		lbl_status.text = tr_key("ui.status.offline")
		lbl_status.add_theme_color_override("font_color", Color(0.85, 0.55, 0.45))

	# Survival Top Bar (ALWAYS displays 0 values!)
	var stock: Dictionary = snap.get("stock", {}) if snap.get("stock") is Dictionary else {}
	var pawns: Array = snap.get("pawns", []) if snap.get("pawns") is Array else []
	var pop := 0
	for p in pawns:
		if p is Dictionary and bool(p.get("alive", true)): pop += 1
	var food_total := _stock_val(stock, "food") + _stock_val(stock, "preserved_food")
	var cw := _stock_val(stock, "clean_water")
	var dw := _stock_val(stock, "raw_water") + _stock_val(stock, "dirty_water")

	for k in SURVIVAL_KEYS:
		var lbl: Label = surv_labels[k]
		var val := dw if k == "dirty_water" else _stock_val(stock, k)
		lbl.text = "%s %d" % [I18n.item_name(k), val]
		var col := Color(0.90, 0.92, 0.90)
		match k:
			"clean_water":
				if val == 0: col = Color(0.98, 0.40, 0.38)
				elif val < pop: col = Color(0.98, 0.82, 0.34)
			"dirty_water":
				if cw < pop and val < 2: col = Color(0.98, 0.82, 0.34)
			"food", "preserved_food":
				if food_total < pop: col = Color(0.98, 0.40, 0.38)
				elif food_total < pop * 2: col = Color(0.98, 0.82, 0.34)
			"wood":
				if val == 0: col = Color(0.98, 0.40, 0.38)
				elif val < 12: col = Color(0.98, 0.82, 0.34)
			"plank":
				if val == 0: col = Color(0.98, 0.82, 0.34)
		lbl.add_theme_color_override("font_color", col)

	var pw = snap.get("power", null)
	if pw is Dictionary:
		var pst := int(pw.get("stored", 0))
		var pcap := int(pw.get("cap", 200))
		var pnet := int(pw.get("gen", 0)) - int(pw.get("use", 0))
		lbl_surv_power.text = "⚡ %d/%d" % [pst, pcap]
		lbl_surv_power.add_theme_color_override("font_color",
			Color(0.98, 0.40, 0.38) if pst <= 5 else (Color(0.98, 0.82, 0.34) if pnet < 0 else Color(0.95, 0.88, 0.50)))

	lbl_surv_pop.text = "👥 %d" % pop
	var seas_v = snap.get("season", null)
	var seas_str := "春 1"
	if seas_v is Dictionary:
		seas_str = "%s %d" % [I18n.season_name(str(seas_v.get("name", "spring"))), int(seas_v.get("day", 1))]
	lbl_surv_season.text = seas_str

	# Other stock (only > 0 and NOT in survival bar)
	var o_lines: Array[String] = []
	var s_keys: Array = stock.keys()
	s_keys.sort()
	for k in s_keys:
		var ks := str(k)
		if SURVIVAL_KEYS.has(ks) or ks == "raw_water": continue
		var v := int(stock[k])
		if v > 0:
			o_lines.append("%s：%d" % [I18n.item_name(ks), v])
	lbl_other_stock.text = tr_key("ui.hud.other_stock_empty") if o_lines.is_empty() else "\n".join(o_lines)

	# Colonist fixed-size card bar
	_refresh_pawn_bar(pawns)

	# Alerts & events
	var alert_lines: Array[String] = []
	var ma = snap.get("material_alerts", [])
	if ma is Array:
		for a in ma:
			if a is Dictionary:
				var it := I18n.item_name(str(a.get("item", "")))
				var miss := int(a.get("missing", 0))
				var lbl_txt := str(a.get("label", ""))
				if lbl_txt != "":
					alert_lines.append("⚠ 缺 %s×%d（%s）" % [it, miss, I18n.structure_name(lbl_txt)])
				else:
					alert_lines.append("⚠ 缺 %s×%d" % [it, miss])
	var za = snap.get("zone_alerts", [])
	if za is Array:
		for z in za:
			if z is Dictionary and str(z.get("kind", "")) == "no_stockpile":
				alert_lines.append("⚠ 無儲物區：搬運暫停")
	if alert_lines.is_empty():
		lbl_alerts.visible = false
	else:
		lbl_alerts.visible = true
		lbl_alerts.text = "\n".join(alert_lines)

	var evs: Array = snap.get("events", []) if snap.get("events") is Array else []
	if evs.is_empty():
		lbl_events.text = tr_key("ui.hud.events_empty")
	else:
		var ev_lines: Array[String] = []
		for i in range(mini(evs.size(), 8)):
			ev_lines.append("• " + str(evs[i]))
		lbl_events.text = "\n".join(ev_lines)

	# Minimap
	if minimap_ctrl:
		var vp_size := get_viewport_rect().size
		var half_t := (vp_size * 0.5 / cam.zoom.x) / TILE
		var c_t := cam.position / TILE
		var vr := Rect2(c_t - half_t, half_t * 2.0)
		minimap_ctrl.update_from_snapshot(snap, vr)

	# Hovered terrain info
	_refresh_tile_info()

	# Bottom-right Clock & Speed
	var t_v = snap.get("time", null)
	var day_n := 1
	var hh := 6
	var mm := 0
	var phase := "dawn"
	if t_v is Dictionary:
		day_n = int(t_v.get("day", 1))
		var hf := float(t_v.get("hour", 6.0))
		hh = int(floor(hf))
		mm = int(floor((hf - float(hh)) * 60.0))
		phase = str(t_v.get("phase", "day"))
	var p_icon := "🌙"
	if phase == "dawn": p_icon = "🌅"
	elif phase == "day": p_icon = "☀️"
	elif phase == "dusk": p_icon = "🌇"
	lbl_clock_time.text = "%s %02d:%02d  %s" % [p_icon, hh, mm, I18n.phase_name(phase)]
	lbl_clock_sub.text = "第 %d 天（%s）· Tick %d · %s" % [day_n, seas_str, int(snap.get("tick", 0)), tr_key("ui.hud.weather_placeholder")]

	btn_follow.text = tr_key("ui.hud.btn_following" if follow_selected else "ui.hud.btn_follow")
	for sp_val in speed_buttons.keys():
		var b: Button = speed_buttons[sp_val]
		if sp_val == current_speed:
			b.add_theme_color_override("font_color", Color(1.0, 0.88, 0.35))
		else:
			b.remove_theme_color_override("font_color")

	# Bottom AI button indicator
	var ai_obj = snap.get("ai", null)
	var ai_on := false
	if ai_obj is Dictionary and ai_obj.get("config") is Dictionary:
		ai_on = bool(ai_obj["config"].get("enabled", false))
	if menu_buttons.has("ai"):
		var ab: Button = menu_buttons["ai"]
		ab.text = "AI ●" if ai_on else "AI"
		if ai_on: ab.add_theme_color_override("font_color", Color(0.45, 0.92, 0.56))
		else: ab.remove_theme_color_override("font_color")
	if lbl_ai_info and ai_obj is Dictionary:
		var pending := int(ai_obj.get("pending", 0))
		var av = ai_obj.get("audit", [])
		var last_txt := tr_key("ui.ai.none")
		if av is Array and not av.is_empty() and av[0] is Dictionary:
			var a0: Dictionary = av[0]
			last_txt = "%s %s %s" % [str(a0.get("status", "")), str(a0.get("reason", "")), str(a0.get("goal", ""))]
		lbl_ai_info.text = tr_key("ui.ai.pending_info").format({"pending": pending, "last": last_txt})

	# Inspector (Pawn vs Cell)
	if inspect_cell.x >= 0 and inspect_cell.y >= 0:
		insp_pawn_box.visible = false
		insp_cell_box.visible = true
		_refresh_cell_inspector()
	else:
		insp_pawn_box.visible = true
		insp_cell_box.visible = false
		_refresh_pawn_inspector()

	# Refresh open modals that depend on live tick
	if research_win and research_win.visible: _rebuild_research_window()
	if debug_win and debug_win.visible: _refresh_debug_log()
	if work_win and work_win.visible:
		var wsig := ""
		for wp_p in pawns:
			if wp_p is Dictionary: wsig += str(wp_p.get("id", "")) + ","
		if wsig != work_built_sig:
			work_built_sig = wsig
			_rebuild_work_window()

func _refresh_pawn_bar(pawns: Array) -> void:
	var seen: Dictionary = {}
	for p in pawns:
		if not (p is Dictionary): continue
		var pid := int(p.get("id", -1))
		seen[pid] = true
		var entry: Dictionary
		if pawn_cards.has(pid):
			entry = pawn_cards[pid]
		else:
			var card_sz := _pawn_card_size(ui_font_size)
			var btn := Button.new()
			btn.custom_minimum_size = card_sz
			btn.focus_mode = Control.FOCUS_NONE
			var vb := VBoxContainer.new()
			vb.set_anchors_preset(Control.PRESET_FULL_RECT)
			vb.offset_left = 5; vb.offset_right = -5; vb.offset_top = 4; vb.offset_bottom = -4
			vb.mouse_filter = Control.MOUSE_FILTER_IGNORE
			vb.add_theme_constant_override("separation", 3)
			btn.add_child(vb)
			var l_name := Label.new()
			l_name.clip_text = true
			l_name.text_overrun_behavior = TextServer.OVERRUN_TRIM_ELLIPSIS
			l_name.add_theme_font_size_override("font_size", ui_font_size)
			vb.add_child(l_name)
			var mbar := _make_bar(Color(0.42, 0.86, 0.48))
			mbar.custom_minimum_size = Vector2(0, maxf(7.0, roundf(ui_font_size * 0.45)))
			mbar.mouse_filter = Control.MOUSE_FILTER_IGNORE
			vb.add_child(mbar)
			var l_job := Label.new()
			l_job.clip_text = true
			l_job.text_overrun_behavior = TextServer.OVERRUN_TRIM_ELLIPSIS
			l_job.add_theme_font_size_override("font_size", maxi(12, ui_font_size - 2))
			l_job.add_theme_color_override("font_color", Color(0.80, 0.86, 0.92))
			vb.add_child(l_job)
			var cap_pid := pid
			btn.pressed.connect(func() -> void:
				selected = cap_pid
				inspect_cell = Vector2i(-1, -1)
				var tp := _find_pawn(cap_pid)
				if not tp.is_empty():
					cam.position = Vector2(float(tp.get("x", 0)) + 0.5, float(tp.get("y", 0)) + 0.5) * TILE
				hud_dirty = true
				queue_redraw()
			)
			pawn_bar_box.add_child(btn)
			entry = {"btn": btn, "name": l_name, "bar": mbar, "job": l_job}
			pawn_cards[pid] = entry
		var btn_c: Button = entry["btn"]
		var lname: Label = entry["name"]
		var mbar_c: ProgressBar = entry["bar"]
		var ljob: Label = entry["job"]
		var pname := str(p.get("name", "?"))
		var has_dir := p.get("direction") is Dictionary
		var jv = p.get("job", null)
		var jraw := "" if (jv == null or str(jv) == "") else str(jv)
		var jzh := I18n.action_name(jraw)
		var jicon := I18n.action_icon(jraw)
		lname.text = ("🧭" if has_dir else "") + pname
		ljob.text = "%s %s" % [jicon, jzh]
		var mood := float(p.get("mood", 50.0))
		mbar_c.value = mood
		btn_c.tooltip_text = "%s\n工作：%s\n心情：%d" % [pname, jzh, int(mood)]
		if pid == selected and inspect_cell.x < 0:
			btn_c.add_theme_stylebox_override("normal", _make_panel_style(Color(0.18, 0.22, 0.30, 0.96), Color(1.0, 0.88, 0.30, 1.0), 2))
		else:
			btn_c.add_theme_stylebox_override("normal", _make_panel_style(Color(0.09, 0.12, 0.16, 0.92), Color(0.28, 0.34, 0.42, 0.9), 2))
	for old_id in pawn_cards.keys():
		if not seen.has(old_id):
			(pawn_cards[old_id]["btn"] as Button).queue_free()
			pawn_cards.erase(old_id)

func _refresh_tile_info() -> void:
	var w := int(snap.get("w", 0))
	var h := int(snap.get("h", 0))
	if hover_cell.x < 0 or hover_cell.y < 0 or hover_cell.x >= w or hover_cell.y >= h:
		lbl_tile_info.text = "—"
		return
	var idx := hover_cell.y * w + hover_cell.x
	var terrain_arr = snap.get("terrain", [])
	var tcode := int(terrain_arr[idx]) if (terrain_arr is Array and idx < terrain_arr.size()) else 0
	var parts: Array[String] = ["(%d, %d) %s" % [hover_cell.x, hover_cell.y, I18n.terrain_name(tcode)]]
	if zone_map.has(hover_cell):
		parts.append(I18n.zone_name(int(zone_map[hover_cell])))
	if obj_map.has(hover_cell):
		var o: Dictionary = obj_map[hover_cell]
		var oname := I18n.object_name(int(o.get("kind", 0)))
		var dur = o.get("durability", null)
		var mdur = o.get("max_durability", null)
		if dur != null and mdur != null:
			parts.append("%s (%d/%d)" % [oname, int(dur), int(mdur)])
		else:
			parts.append(oname)
	for p in snap.get("pawns", []):
		if p is Dictionary and int(p.get("x", -99)) == hover_cell.x and int(p.get("y", -99)) == hover_cell.y:
			parts.append(str(p.get("name", "?")))
			break
	lbl_tile_info.text = "\n".join(parts)

func _refresh_pawn_inspector() -> void:
	for ab in action_buttons: ab.disabled = not live_connected
	if btn_ai_pawn: btn_ai_pawn.disabled = not live_connected
	if btn_clear_dir: btn_clear_dir.disabled = not live_connected
	if btn_cancel_job: btn_cancel_job.disabled = not live_connected

	var sel_p := _find_pawn(selected)
	if sel_p.is_empty():
		lbl_sel_name.text = tr_key("ui.hud.no_pawn")
		lbl_sel_meta.text = ""
		lbl_sel_job.text = ""
		lbl_sel_dir.text = tr_key("ui.hud.direction_none")
		lbl_sel_dir_meta.text = ""
		return

	lbl_sel_name.text = str(sel_p.get("name", "?"))
	var sp_raw := str(sel_p.get("species", ""))
	var bg_raw := str(sel_p.get("background", ""))
	var pers_raw := str(sel_p.get("personality", ""))
	var meta: Array[String] = []
	if sp_raw != "" and sp_raw != "<null>": meta.append(I18n.species_name(sp_raw))
	if bg_raw != "" and bg_raw != "<null>": meta.append(bg_raw)
	if pers_raw != "" and pers_raw != "<null>": meta.append(pers_raw)
	lbl_sel_meta.text = " · ".join(meta)

	var jv = sel_p.get("job", null)
	var jraw := "" if (jv == null or str(jv) == "") else str(jv)
	lbl_sel_job.text = "%s %s" % [I18n.action_icon(jraw), tr_key("ui.hud.job").format({"job": I18n.action_name(jraw)})]

	for nk in need_bars.keys():
		var b: ProgressBar = need_bars[nk]
		b.value = float(sel_p.get(nk, 50.0))

	var dir_v = sel_p.get("direction", null)
	if dir_v is Dictionary:
		lbl_sel_dir.text = "🧭 %s [%s]" % [str(dir_v.get("goal", "")), I18n.source_name(str(dir_v.get("source", "")))]
		var dm: Array[String] = []
		var eff_v = sel_p.get("direction_effect", null)
		if eff_v is Dictionary:
			dm.append(tr_key("ui.hud.direction_status").format({"status": str(eff_v.get("status", "none"))}))
		var rat := str(dir_v.get("rationale", ""))
		if rat != "" and rat != "<null>":
			dm.append(tr_key("ui.hud.direction_rationale").format({"rationale": rat}))
		lbl_sel_dir_meta.text = "\n".join(dm)
	else:
		lbl_sel_dir.text = tr_key("ui.hud.direction_none")
		lbl_sel_dir_meta.text = ""

	# Collapsible Skills
	btn_skills_toggle.text = ("▾ " if skills_open else "▸ ") + tr_key("ui.hud.skills_toggle")
	lbl_skills_body.visible = skills_open
	if skills_open:
		var sk_v = sel_p.get("skills", {})
		var s_lines: Array[String] = []
		if sk_v is Dictionary:
			for sk_id in I18n.SKILL_ORDER:
				var info = sk_v.get(sk_id, null)
				var lv := int(info.get("level", 0)) if info is Dictionary else 0
				var pas := int(info.get("passion", 0)) if info is Dictionary else 0
				var p_sym := "★" if pas >= 2 else ("☆" if pas == 1 else "")
				s_lines.append("%s %d %s" % [I18n.skill_name(sk_id), lv, p_sym])
		lbl_skills_body.text = "  ".join(s_lines)

	# Collapsible Traits
	btn_traits_toggle.text = ("▾ " if traits_open else "▸ ") + tr_key("ui.hud.traits_toggle")
	lbl_traits_body.visible = traits_open
	if traits_open:
		var tr_v = sel_p.get("traits", [])
		var t_names: Array[String] = []
		if tr_v is Array:
			for t in tr_v: t_names.append(I18n.trait_name(str(t)))
		lbl_traits_body.text = "（無）" if t_names.is_empty() else "、".join(t_names)

	# Recent chat
	var slog_v = snap.get("social_log", [])
	var c_lines: Array[String] = []
	if slog_v is Array:
		for entry in slog_v:
			if entry is Dictionary and int(entry.get("pawn_id", -1)) == selected:
				var pfx := "🤖 " if str(entry.get("source", "")) == "ai" else "💬 "
				c_lines.append(pfx + str(entry.get("text", "")))
				if c_lines.size() >= 4: break
	lbl_social.text = tr_key("ui.hud.social_empty") if c_lines.is_empty() else "\n".join(c_lines)

func _refresh_cell_inspector() -> void:
	for ch in cell_actions_box.get_children():
		ch.queue_free()
	var w := int(snap.get("w", 0))
	var h := int(snap.get("h", 0))
	if inspect_cell.x < 0 or inspect_cell.y < 0 or inspect_cell.x >= w or inspect_cell.y >= h:
		lbl_cell_title.text = tr_key("ui.hud.tile_info_title")
		lbl_cell_body.text = ""
		return
	var idx := inspect_cell.y * w + inspect_cell.x
	var terrain_arr = snap.get("terrain", [])
	var tcode := int(terrain_arr[idx]) if (terrain_arr is Array and idx < terrain_arr.size()) else 0
	var lines: Array[String] = ["座標：(%d, %d)" % [inspect_cell.x, inspect_cell.y], "地形：%s" % I18n.terrain_name(tcode)]
	var title_txt := I18n.terrain_name(tcode)

	if bp_map.has(inspect_cell):
		var bp: Dictionary = bp_map[inspect_cell]
		var st := str(bp.get("structure", ""))
		title_txt = "藍圖：" + I18n.structure_name(st)
		var tot := float(bp.get("work_total", 1))
		var left := float(bp.get("work_left", tot))
		var pct := int(round(clampf(1.0 - left / maxf(1.0, tot), 0.0, 1.0) * 100.0))
		lines.append("施工進度：%d%%" % pct)
		var b_cancel := Button.new()
		b_cancel.text = "取消藍圖（退材料）"
		b_cancel.focus_mode = Control.FOCUS_NONE
		var cx := inspect_cell.x; var cy := inspect_cell.y
		b_cancel.pressed.connect(func() -> void:
			_send_json_line({"type": "cancel_blueprint", "x": cx, "y": cy})
		)
		cell_actions_box.add_child(b_cancel)

	if obj_map.has(inspect_cell):
		var o: Dictionary = obj_map[inspect_cell]
		var ok := int(o.get("kind", 0))
		title_txt = I18n.object_name(ok)
		var mat := str(o.get("material", ""))
		if mat != "" and mat != "<null>":
			lines.append("材質：%s" % I18n.material_name(mat))
		var dur = o.get("durability", null)
		var mdur = o.get("max_durability", null)
		if dur != null and mdur != null:
			lines.append("耐久：%d / %d" % [int(dur), int(mdur)])
		var qty = o.get("quantity", null)
		if qty != null:
			lines.append("剩餘數量：%d" % int(qty))
		var regrow = o.get("regrow_in", null)
		if regrow != null and int(regrow) > 0:
			lines.append("再生倒數：%d tick" % int(regrow))
		var cx := inspect_cell.x; var cy := inspect_cell.y
		if ok == 1:
			var b := Button.new(); b.text = "指定砍伐"; b.focus_mode = Control.FOCUS_NONE
			b.pressed.connect(func() -> void: _send_json_line({"type": "designate", "kind": "chop", "x": cx, "y": cy}))
			cell_actions_box.add_child(b)
		elif ok == 17:
			var b := Button.new(); b.text = "指定採集"; b.focus_mode = Control.FOCUS_NONE
			b.pressed.connect(func() -> void: _send_json_line({"type": "designate", "kind": "gather", "x": cx, "y": cy}))
			cell_actions_box.add_child(b)
		elif ok == 18:
			var b := Button.new(); b.text = "指定取水"; b.focus_mode = Control.FOCUS_NONE
			b.pressed.connect(func() -> void: _send_json_line({"type": "designate", "kind": "fetch_water", "x": cx, "y": cy}))
			cell_actions_box.add_child(b)
		elif ok == 6 or ok == 14:
			var b := Button.new(); b.text = "開啟研究視窗"; b.focus_mode = Control.FOCUS_NONE
			b.pressed.connect(func() -> void: _toggle_modal(research_win))
			cell_actions_box.add_child(b)

	if zone_map.has(inspect_cell):
		var zk := int(zone_map[inspect_cell])
		lines.append("區域：%s" % I18n.zone_name(zk))
		if zk == 5:
			var stock: Dictionary = snap.get("stock", {}) if snap.get("stock") is Dictionary else {}
			var sparts: Array[String] = []
			for k in SURVIVAL_KEYS:
				sparts.append("%s×%d" % [I18n.item_name(k), _stock_val(stock, k)])
			lines.append("全體庫存：" + " ".join(sparts))
		var b_dz := Button.new()
		b_dz.text = "刪除區域"
		b_dz.focus_mode = Control.FOCUS_NONE
		var cx := inspect_cell.x; var cy := inspect_cell.y
		b_dz.pressed.connect(func() -> void: _send_json_line({"type": "delete_zone", "x": cx, "y": cy}))
		cell_actions_box.add_child(b_dz)

	if tcode == 5 or tcode == 6:
		var cx := inspect_cell.x; var cy := inspect_cell.y
		var b_fw := Button.new(); b_fw.text = "指定取水"; b_fw.focus_mode = Control.FOCUS_NONE
		b_fw.pressed.connect(func() -> void: _send_json_line({"type": "designate", "kind": "fetch_water", "x": cx, "y": cy}))
		cell_actions_box.add_child(b_fw)

	lbl_cell_title.text = title_txt
	lbl_cell_body.text = "\n".join(lines)

# ---- World Drawing ----
func _draw() -> void:
	if snap.is_empty():
		draw_string(ui_font, cam.position + Vector2(-220, 0), tr_key("ui.missing_snapshot"), HORIZONTAL_ALIGNMENT_LEFT, -1, 18, Color.WHITE)
		return
	var w := int(snap.get("w", 0))
	var h := int(snap.get("h", 0))
	if w <= 0 or h <= 0:
		return

	var vp_size := get_viewport_rect().size
	var half_world := vp_size * 0.5 / cam.zoom.x
	var x0 := clampi(int(floor((cam.position.x - half_world.x) / TILE)) - 1, 0, w - 1)
	var y0 := clampi(int(floor((cam.position.y - half_world.y) / TILE)) - 1, 0, h - 1)
	var x1 := clampi(int(ceil((cam.position.x + half_world.x) / TILE)) + 1, 0, w - 1)
	var y1 := clampi(int(ceil((cam.position.y + half_world.y) / TILE)) + 1, 0, h - 1)

	# Layer 1: Terrain
	var has_terrain := snap.has("terrain") and (snap.get("terrain") is Array)
	var terrain: Array = snap.get("terrain", []) if has_terrain else snap.get("tiles", [])
	for y in range(y0, y1 + 1):
		var row_off := y * w
		for x in range(x0, x1 + 1):
			var idx := row_off + x
			if idx >= terrain.size(): continue
			var code := int(terrain[idx]) if has_terrain else 0
			var base_col: Color = TERRAIN_COLORS.get(code, TERRAIN_COLORS[0])
			if ((x + y) & 1) == 1:
				base_col = base_col.darkened(0.035)
			var rect := Rect2(x * TILE, y * TILE, TILE, TILE)
			draw_rect(rect, base_col)
			if code == 6: # DeepWater ripples
				draw_line(rect.position + Vector2(4, 9), rect.position + Vector2(TILE - 6, 9), Color(0.24, 0.44, 0.68, 0.55), 1.0)
				draw_line(rect.position + Vector2(7, 19), rect.position + Vector2(TILE - 4, 19), Color(0.24, 0.44, 0.68, 0.45), 1.0)
			elif code == 5: # ShallowWater shimmer
				draw_line(rect.position + Vector2(5, 14), rect.position + Vector2(TILE - 9, 14), Color(0.55, 0.78, 0.94, 0.40), 1.0)

	# Layer 2: Zones
	if snap.has("zones") and (snap.get("zones") is Array):
		for z in snap.get("zones"):
			if not (z is Dictionary): continue
			var zx := int(z.get("x", 0)); var zy := int(z.get("y", 0))
			if zx < x0 or zx > x1 or zy < y0 or zy > y1: continue
			var zkind := int(z.get("kind", 5))
			var r := Rect2(zx * TILE + 1.0, zy * TILE + 1.0, TILE - 2.0, TILE - 2.0)
			if zkind == 5:
				draw_rect(r, Color(0.85, 0.72, 0.25, 0.22))
				draw_rect(r, Color(0.92, 0.78, 0.30, 0.68), false, 1.0)
			elif zkind == 7:
				draw_rect(r, Color(0.28, 0.76, 0.34, 0.22))
				draw_rect(r, Color(0.36, 0.85, 0.42, 0.68), false, 1.0)

	# Layer 3a: Resources
	if snap.has("resources") and (snap.get("resources") is Array):
		for res_node in snap.get("resources"):
			if not (res_node is Dictionary): continue
			var rx := float(res_node.get("x", 0.0)); var ry := float(res_node.get("y", 0.0))
			if rx < x0 - 1 or rx > x1 + 1 or ry < y0 - 1 or ry > y1 + 1: continue
			var kind := str(res_node.get("kind", "scrap"))
			var col: Color = RESOURCE_COLORS.get(kind, Color(0.6, 0.6, 0.6))
			var c := Vector2(rx + 0.5, ry + 0.5) * TILE
			draw_circle(c, TILE * 0.30, col)
			draw_arc(c, TILE * 0.30, 0.0, TAU, 14, col.darkened(0.35), 1.5)
			if cam.zoom.x >= 0.85:
				draw_string(ui_font, c + Vector2(-14, TILE * 0.58), I18n.item_name(kind), HORIZONTAL_ALIGNMENT_LEFT, -1, clampi(content_font_size - 3, 9, 22), Color(0.92, 0.92, 0.92, 0.88))

	# Layer 3b: Objects
	if snap.has("objects") and (snap.get("objects") is Array):
		for obj in snap.get("objects"):
			if not (obj is Dictionary): continue
			var ox := int(obj.get("x", 0)); var oy := int(obj.get("y", 0))
			if ox < x0 - 1 or ox > x1 + 1 or oy < y0 - 1 or oy > y1 + 1: continue
			_draw_object(ox, oy, obj)
	elif not has_terrain:
		for y in range(y0, y1 + 1):
			for x in range(x0, x1 + 1):
				var code := int(terrain[y * w + x])
				if code > 0:
					_draw_object(x, y, {"kind": code})

	# Layer 4a: Blueprints
	var has_missing_alert := false
	var ma = snap.get("material_alerts", [])
	if ma is Array and not ma.is_empty(): has_missing_alert = true
	if snap.has("blueprints") and (snap.get("blueprints") is Array):
		for bp in snap.get("blueprints"):
			if not (bp is Dictionary): continue
			if bool(bp.get("done", false)) or bool(bp.get("cancelled", false)): continue
			var bx := int(bp.get("x", 0)); var by := int(bp.get("y", 0))
			if bx < x0 - 1 or bx > x1 + 1 or by < y0 - 1 or by > y1 + 1: continue
			var r := Rect2(bx * TILE + 2.0, by * TILE + 2.0, TILE - 4.0, TILE - 4.0)
			draw_rect(r, Color(0.25, 0.72, 0.98, 0.25))
			draw_rect(r, Color(0.45, 0.86, 1.0, 0.92), false, 1.5)
			var total := float(bp.get("work_total", 0))
			var left := float(bp.get("work_left", 0))
			if total > 0.0:
				var prog := clampf(1.0 - left / total, 0.0, 1.0)
				draw_rect(Rect2(bx * TILE + 3.0, (by + 1) * TILE - 6.0, (TILE - 6.0) * prog, 3.0), Color(0.45, 0.92, 1.0))
			if has_missing_alert:
				draw_string(ui_font, Vector2((bx + 1) * TILE - 11, by * TILE + 11), "⚠", HORIZONTAL_ALIGNMENT_LEFT, -1, 10, Color(1.0, 0.78, 0.24))

	# Layer 4b: Ground Items
	if snap.has("items") and (snap.get("items") is Array):
		for it in snap.get("items"):
			if not (it is Dictionary): continue
			var ix := int(it.get("x", 0)); var iy := int(it.get("y", 0))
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

	# Layer 4c: Designations
	var desigs = snap.get("designations", [])
	if desigs is Array:
		for d in desigs:
			if not (d is Dictionary): continue
			var dk := str(d.get("kind", ""))
			if dk == "build": continue
			var dx := int(d.get("x", 0)); var dy := int(d.get("y", 0))
			if dx < x0 or dx > x1 or dy < y0 or dy > y1: continue
			var sym := str(DESIGNATION_ICONS.get(dk, "•"))
			var scol := Color(1.0, 0.32, 0.32) if dk == "demolish" else Color(1.0, 0.92, 0.48)
			draw_string(ui_font, Vector2(dx * TILE + 6, dy * TILE + 18), sym, HORIZONTAL_ALIGNMENT_LEFT, -1, 13, scol)

	# Layer 4d: Room labels
	var rooms = snap.get("rooms", [])
	if rooms is Array:
		for rm in rooms:
			if not (rm is Dictionary): continue
			var cx := float(rm.get("cx", rm.get("x", 0)))
			var cy := float(rm.get("cy", rm.get("y", 0)))
			var rk := str(rm.get("label_key", ""))
			if rk != "":
				draw_string(ui_font, Vector2(cx * TILE - 18, cy * TILE), rk.get_slice(".", 1), HORIZONTAL_ALIGNMENT_LEFT, -1, 12, Color(0.95, 0.95, 0.85, 0.70))

	# Layer 5a: Selected pawn target line
	var sel_p := _find_pawn(selected)
	if not sel_p.is_empty() and inspect_cell.x < 0:
		var jt = sel_p.get("job_target", null)
		if jt is Dictionary:
			var via_dir := bool(jt.get("via_direction", false))
			var lcol := Color(0.76, 0.50, 1.0, 0.92) if via_dir else Color(1.0, 0.88, 0.30, 0.88)
			var ppos := _pawn_world_pos(sel_p)
			var tpos := Vector2(float(jt.get("x", 0)) + 0.5, float(jt.get("y", 0)) + 0.5) * TILE
			draw_dashed_line(ppos, tpos, lcol, 2.0, 6.0)
			draw_arc(tpos, 6.0, 0.0, TAU, 14, lcol, 2.0)
			var nxt = jt.get("then", null)
			if nxt is Dictionary and nxt.has("x") and nxt.has("y"):
				var npos := Vector2(float(nxt.get("x", 0)) + 0.5, float(nxt.get("y", 0)) + 0.5) * TILE
				draw_dashed_line(tpos, npos, Color(0.48, 0.92, 1.0, 0.82), 1.5, 6.0)
				draw_arc(npos, 5.0, 0.0, TAU, 12, Color(0.48, 0.92, 1.0, 0.86), 1.5)

	# Layer 5b: Pawns + status badge
	for p in snap.get("pawns", []):
		if not (p is Dictionary): continue
		var pid := int(p.get("id", -1))
		var alive := bool(p.get("alive", true))
		var c := _pawn_world_pos(p)
		var sp := str(p.get("species", "Human"))
		var pcol: Color = SPECIES_COLORS.get(sp, Color(0.95, 0.85, 0.60)) if alive else Color(0.45, 0.45, 0.45)

		draw_circle(c + Vector2(0, 3), 9.0, Color(0.0, 0.0, 0.0, 0.35))
		if pid == selected and inspect_cell.x < 0:
			draw_arc(c, 13.0, 0.0, TAU, 24, Color(1.0, 0.90, 0.28), 2.5)
		draw_circle(c, 8.5, pcol)
		draw_arc(c, 8.5, 0.0, TAU, 18, Color(0.12, 0.14, 0.18), 1.5)

		var jv = p.get("job", null)
		var jicon := I18n.action_icon("" if (jv == null or str(jv) == "") else str(jv))
		draw_string(ui_font, c + Vector2(7, -6), jicon, HORIZONTAL_ALIGNMENT_LEFT, -1, 11, Color.WHITE)

		var nm := str(p.get("name", "?"))
		var nm_w := ui_font.get_string_size(nm, HORIZONTAL_ALIGNMENT_LEFT, -1, content_font_size).x
		draw_string(ui_font, Vector2(c.x - nm_w * 0.5, c.y - 12.0), nm, HORIZONTAL_ALIGNMENT_LEFT, -1, content_font_size, Color(0.98, 0.98, 0.95))
		var mood := clampf(float(p.get("mood", 50.0)) / 100.0, 0.0, 1.0)
		var bar_col := Color(0.35, 0.85, 0.45) if mood >= 0.55 else (Color(0.92, 0.72, 0.25) if mood >= 0.3 else Color(0.90, 0.32, 0.28))
		draw_rect(Rect2(c.x - 10, c.y + 11, 20, 3), Color(0.08, 0.08, 0.10, 0.8))
		draw_rect(Rect2(c.x - 10, c.y + 11, 20 * mood, 3), bar_col)

	# Selected cell highlight
	if inspect_cell.x >= 0 and inspect_cell.y >= 0:
		draw_rect(Rect2(inspect_cell.x * TILE, inspect_cell.y * TILE, TILE, TILE), Color(1.0, 0.88, 0.30, 0.92), false, 2.0)

	# Tool placement preview
	if tool_mode != "" and hover_cell.x >= 0 and hover_cell.y >= 0 and hover_cell.x < w and hover_cell.y < h:
		if tool_mode == "prefab":
			var pf := _find_prefab(tool_prefab)
			if not pf.is_empty():
				var pw := int(pf.get("w", 1)); var ph := int(pf.get("h", 1))
				var cells = pf.get("cells", [])
				if cells is Array:
					for cl in cells:
						if not (cl is Dictionary): continue
						var rdx := int(cl.get("dx", 0)); var rdy := int(cl.get("dy", 0))
						var rot := tool_prefab_rot % 4
						var rx := rdx; var ry := rdy
						if rot == 1: rx = ph - 1 - rdy; ry = rdx
						elif rot == 2: rx = pw - 1 - rdx; ry = ph - 1 - rdy
						elif rot == 3: rx = rdy; ry = pw - 1 - rdx
						var tx := hover_cell.x + rx - int((pw if (rot % 2 == 0) else ph) / 2)
						var ty := hover_cell.y + ry - int((ph if (rot % 2 == 0) else pw) / 2)
						draw_rect(Rect2(tx * TILE + 1, ty * TILE + 1, TILE - 2, TILE - 2), Color(0.32, 0.88, 0.44, 0.45))
						draw_rect(Rect2(tx * TILE + 1, ty * TILE + 1, TILE - 2, TILE - 2), Color(0.55, 1.0, 0.65, 0.9), false, 1.2)
		else:
			var pcol := Color(0.96, 0.36, 0.36, 0.40) if tool_mode == "erase" else Color(0.32, 0.88, 0.44, 0.40)
			draw_rect(Rect2(hover_cell.x * TILE, hover_cell.y * TILE, TILE, TILE), pcol)
			draw_rect(Rect2(hover_cell.x * TILE, hover_cell.y * TILE, TILE, TILE), pcol.lightened(0.3), false, 2.0)

func _find_prefab(pf_id: String) -> Dictionary:
	var pfs = snap.get("prefabs", [])
	if pfs is Array:
		for pf in pfs:
			if pf is Dictionary and str(pf.get("id", "")) == pf_id:
				return pf
	return {}

func _draw_speech_overlay() -> void:
	if snap.is_empty() or not cam or not ui_font:
		return
	var xform := get_viewport().get_canvas_transform()
	var vp_size := get_viewport_rect().size
	var font_sz := clampi(content_font_size, 12, 22)
	for p in snap.get("pawns", []):
		if not (p is Dictionary): continue
		if not bool(p.get("alive", true)): continue
		var sp_v = p.get("speech", null)
		if not (sp_v is Dictionary): continue
		var sp_text := str(sp_v.get("text", ""))
		if sp_text == "": continue
		var world_c := _pawn_world_pos(p)
		var screen_c := xform * world_c
		if screen_c.x < -160.0 or screen_c.x > vp_size.x + 160.0 or screen_c.y < -120.0 or screen_c.y > vp_size.y + 200.0:
			continue
		var world_name_top := Vector2(world_c.x, world_c.y - 12.0 - ui_font.get_ascent(content_font_size))
		var tail_tip := (xform * world_name_top) + Vector2(0.0, -4.0)
		_draw_speech_bubble_overlay(speech_overlay, str(p.get("name", "")), sp_text, str(sp_v.get("source", "")), tail_tip, font_sz)

func _draw_speech_bubble_overlay(canvas: Control, speaker: String, text: String, source: String, tail_tip: Vector2, font_sz: int) -> void:
	var prefix := "🤖 " if source == "ai" else "💬 "
	var full := prefix + (speaker + "：" if speaker != "" else "") + text
	var max_text_w := clampf(float(font_sz) * 14.5, 190.0, 320.0)
	var lines: Array[String] = []
	var cur := ""
	for i in range(full.length()):
		var ch := full[i]
		if ch == "\n":
			var trimmed := cur.strip_edges()
			if not trimmed.is_empty():
				lines.append(trimmed)
			cur = ""
			continue
		var next_s := cur + ch
		var next_w := ui_font.get_string_size(next_s, HORIZONTAL_ALIGNMENT_LEFT, -1, font_sz).x
		if next_w > max_text_w and not cur.is_empty():
			lines.append(cur.strip_edges())
			cur = ch
		else:
			cur = next_s
	if not cur.strip_edges().is_empty():
		lines.append(cur.strip_edges())
	if lines.is_empty():
		return
	var line_h := float(font_sz) * 1.3
	var max_w := 0.0
	for ln in lines:
		var m := ui_font.get_string_size(ln, HORIZONTAL_ALIGNMENT_LEFT, -1, font_sz)
		if m.x > max_w: max_w = m.x
	var pad_x := 9.0
	var pad_y := 6.0
	var tail_h := 8.0
	var tail_half_w := 6.0
	var bw := max_w + pad_x * 2.0
	var bh := float(lines.size()) * line_h + pad_y * 2.0
	var rect := Rect2(tail_tip.x - bw * 0.5, tail_tip.y - tail_h - bh, bw, bh)
	var bg := Color(0.08, 0.14, 0.24, 0.93) if source == "ai" else Color(0.09, 0.11, 0.15, 0.92)
	var border := Color(0.42, 0.78, 0.98, 0.95) if source == "ai" else Color(0.76, 0.80, 0.86, 0.85)
	canvas.draw_rect(rect, bg, true)
	canvas.draw_rect(rect, border, false, 1.4)
	var tri := PackedVector2Array([
		Vector2(tail_tip.x - tail_half_w, rect.end.y - 1.0),
		Vector2(tail_tip.x + tail_half_w, rect.end.y - 1.0),
		tail_tip,
	])
	canvas.draw_colored_polygon(tri, bg)
	canvas.draw_line(Vector2(tail_tip.x - tail_half_w, rect.end.y), tail_tip, border, 1.4)
	canvas.draw_line(Vector2(tail_tip.x + tail_half_w, rect.end.y), tail_tip, border, 1.4)
	for i in range(lines.size()):
		var pos := Vector2(rect.position.x + pad_x, rect.position.y + pad_y + float(i + 1) * line_h - line_h * 0.22)
		canvas.draw_string(ui_font, pos, lines[i], HORIZONTAL_ALIGNMENT_LEFT, -1, font_sz, Color(0.98, 0.98, 0.96))

func _is_wall_connect(x: int, y: int) -> bool:
	var v = obj_map.get(Vector2i(x, y), null)
	if v is Dictionary:
		var k := int(v.get("kind", 0))
		return k == 2 or k == 8
	return false

func _draw_object(ox: int, oy: int, obj: Dictionary) -> void:
	var kind := int(obj.get("kind", 0))
	var r := Rect2(ox * TILE, oy * TILE, TILE, TILE)
	var c := r.position + r.size * 0.5
	match kind:
		1: # Tree
			draw_circle(c + Vector2(2, 3), TILE * 0.42, Color(0.0, 0.0, 0.0, 0.28))
			draw_rect(Rect2(c.x - 2.5, c.y + 1, 5, 9), Color(0.36, 0.24, 0.14))
			draw_circle(c + Vector2(0, -2), TILE * 0.40, Color(0.14, 0.38, 0.16))
			draw_circle(c + Vector2(-3, -5), TILE * 0.24, Color(0.22, 0.48, 0.22))
		2: # Wall (material + simple N/E/S/W autotile)
			var mat := str(obj.get("material", "wood"))
			var wcol := Color(0.52, 0.38, 0.24)
			if mat == "stone": wcol = Color(0.56, 0.56, 0.58)
			elif mat == "metal": wcol = Color(0.42, 0.48, 0.54)
			draw_rect(r.grow(-0.5), wcol)
			var bcol := wcol.darkened(0.42)
			if not _is_wall_connect(ox, oy - 1): draw_line(r.position, r.position + Vector2(TILE, 0), bcol, 2.0)
			if not _is_wall_connect(ox, oy + 1): draw_line(r.position + Vector2(0, TILE), r.position + Vector2(TILE, TILE), bcol, 2.0)
			if not _is_wall_connect(ox - 1, oy): draw_line(r.position, r.position + Vector2(0, TILE), bcol, 2.0)
			if not _is_wall_connect(ox + 1, oy): draw_line(r.position + Vector2(TILE, 0), r.position + Vector2(TILE, TILE), bcol, 2.0)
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
		11: # Lamp (night glow scaled by darkness)
			var dl := 1.0
			var tv = snap.get("time", null)
			if tv is Dictionary: dl = clampf(float(tv.get("daylight", 1.0)), 0.0, 1.0)
			var glow_r := TILE * (1.2 + (1.0 - dl) * 2.4)
			var glow_a := 0.12 + (1.0 - dl) * 0.22
			draw_circle(c, glow_r, Color(1.0, 0.86, 0.45, glow_a))
			draw_circle(c, 5.5, Color(1.0, 0.94, 0.62))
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
		17: # BerryBush
			var qty := int(obj.get("quantity", 1))
			var rad := TILE * (0.28 if qty > 0 else 0.18)
			draw_circle(c + Vector2(1, 2), rad, Color(0.0, 0.0, 0.0, 0.25))
			draw_circle(c, rad, Color(0.18, 0.42, 0.20) if qty > 0 else Color(0.24, 0.32, 0.18))
			if qty > 0:
				for off in [Vector2(-4, -3), Vector2(4, -2), Vector2(0, 3), Vector2(-2, 4)]:
					draw_circle(c + off, 2.3, Color(0.88, 0.24, 0.34))
		18: # Well
			draw_circle(c, TILE * 0.40, Color(0.52, 0.54, 0.58))
			draw_circle(c, TILE * 0.27, Color(0.16, 0.42, 0.68))
			draw_arc(c, TILE * 0.40, 0.0, TAU, 16, Color(0.76, 0.80, 0.84), 1.6)
		_:
			draw_rect(r.grow(-4.0), Color(0.62, 0.56, 0.48))

# ---- Input ----
func _unhandled_input(event: InputEvent) -> void:
	if event is InputEventKey and event.pressed and not event.echo:
		if event.keycode == KEY_ESCAPE:
			if _close_all_modals(): return
			if tool_mode != "":
				_clear_tool_mode()
				return
			if inspect_cell.x >= 0:
				inspect_cell = Vector2i(-1, -1)
				hud_dirty = true
				queue_redraw()
			return
		if _is_typing_focus():
			return
		match event.keycode:
			KEY_SPACE: send_speed(last_nonzero_speed if current_speed == 0 else 0)
			KEY_1: send_speed(1)
			KEY_2: send_speed(3)
			KEY_3: send_speed(6)
			KEY_C, KEY_HOME:
				follow_selected = false
				center_on_camp()
				hud_dirty = true
			KEY_F: toggle_follow()
			KEY_R:
				if tool_mode == "prefab":
					tool_prefab_rot = (tool_prefab_rot + 1) % 4
					queue_redraw()
			KEY_Q, KEY_MINUS:
				cam.zoom = Vector2.ONE * clampf(cam.zoom.x / 1.12, MIN_ZOOM, MAX_ZOOM)
				queue_redraw()
			KEY_E, KEY_EQUAL:
				cam.zoom = Vector2.ONE * clampf(cam.zoom.x * 1.12, MIN_ZOOM, MAX_ZOOM)
				queue_redraw()

	elif event is InputEventMouseButton:
		if event.button_index == MOUSE_BUTTON_WHEEL_UP and event.pressed:
			var before := get_global_mouse_position()
			cam.zoom = Vector2.ONE * clampf(cam.zoom.x * 1.12, MIN_ZOOM, MAX_ZOOM)
			cam.position += (before - get_global_mouse_position())
			queue_redraw()
		elif event.button_index == MOUSE_BUTTON_WHEEL_DOWN and event.pressed:
			var before := get_global_mouse_position()
			cam.zoom = Vector2.ONE * clampf(cam.zoom.x / 1.12, MIN_ZOOM, MAX_ZOOM)
			cam.position += (before - get_global_mouse_position())
			queue_redraw()
		elif event.button_index == MOUSE_BUTTON_MIDDLE:
			dragging = event.pressed
			drag_last = event.position
		elif event.button_index == MOUSE_BUTTON_RIGHT and event.pressed:
			if tool_mode != "":
				_clear_tool_mode()
			else:
				dragging = true
				drag_last = event.position
		elif event.button_index == MOUSE_BUTTON_RIGHT and not event.pressed:
			dragging = false
		elif event.button_index == MOUSE_BUTTON_LEFT and event.pressed:
			var wpos := get_global_mouse_position()
			var gx := int(floor(wpos.x / TILE))
			var gy := int(floor(wpos.y / TILE))
			if tool_mode != "":
				match tool_mode:
					"blueprint":
						_send_json_line({"type": "blueprint", "structure": tool_structure, "x": gx, "y": gy})
					"prefab":
						_send_json_line({"type": "blueprint", "prefab": tool_prefab, "x": gx, "y": gy, "rotation": tool_prefab_rot})
					"erase":
						_send_json_line({"type": "erase", "x": gx, "y": gy, "x2": gx, "y2": gy})
					"designate":
						_send_json_line({"type": "designate", "kind": tool_designate_kind, "x": gx, "y": gy})
				return
			# Priority: pawn > cell/object
			var best_id := -1
			var best_dist := TILE * 0.85
			for p in snap.get("pawns", []):
				if not (p is Dictionary): continue
				var pc := _pawn_world_pos(p)
				var d := wpos.distance_to(pc)
				if d < best_dist:
					best_dist = d
					best_id = int(p.get("id", -1))
			if best_id >= 0:
				selected = best_id
				inspect_cell = Vector2i(-1, -1)
			else:
				inspect_cell = Vector2i(gx, gy)
			hud_dirty = true
			queue_redraw()

	elif event is InputEventMouseMotion and dragging:
		var delta_px: Vector2 = event.position - drag_last
		drag_last = event.position
		follow_selected = false
		cam.position -= delta_px / cam.zoom.x
		queue_redraw()
		hud_dirty = true
