extends Node2D
## Nuwa Godot 4 client — Honogurashi x Anno 1800 x RimWorld GUI (docs/Godot_spec.md),
## aligned with docs/ui-spec.md for shared HUD behaviour.
## Auto-connects to / launches nuwa-core-serve.exe on a free local port.
## No authoritative simulation state is held in the client (spec ch. 4A).

const I18n := preload("res://i18n_data.gd")
const MinimapScript := preload("res://minimap.gd")
const NuwaWindowScript := preload("res://nuwa_window.gd")
const TechTreeScript := preload("res://tech_tree.gd")
const World25DScript := preload("res://world_25d.gd")

const TILE := 28.0
const CORE_HOST := "127.0.0.1"
const MIN_ZOOM := 0.35
const MAX_ZOOM := 3.0
const PAN_SPEED := 520.0
const AI_SETTINGS_PATH := "user://ai_settings.json"
const UI_SETTINGS_PATH := "user://ui_settings.json"
const SETTINGS_PATH := "user://settings.json"
# Warehouse categories (Godot_spec.md 3.1): raw / processed / goods.
const WAREHOUSE_CATS := [
	["raw", ["wood", "stone", "iron", "copper", "gold", "coal", "scrap", "wreck",
		"rice", "potato", "herb", "dirty_water"]],
	["processed", ["plank", "stone_brick", "steel", "parts", "saw",
		"pot", "wrench", "clean_water", "leather", "cloth", "clothing"]],
	["goods", ["food", "preserved_food", "beer", "meal", "cheese",
		"meat", "egg", "milk", "wool"]],
]
const WEATHER_ICONS := {"clear": "◎", "rain": "┆", "snow": "※", "wind": "≈"}
const MEDICAL_POLICIES := ["none", "herbal", "advanced"]
const DEFAULT_FONT_SIZE := 16
const MIN_FONT_SIZE := 12
const MAX_FONT_SIZE := 28
const DEFAULT_CONTENT_FONT_SIZE := 16
const MIN_CONTENT_FONT_SIZE := 10
const MAX_CONTENT_FONT_SIZE := 28
const MAX_DEBUG_ENTRIES := 500
const SURVIVAL_KEYS := ["food", "preserved_food", "clean_water", "dirty_water", "wood", "plank", "stone"]
# Honogurashi design tokens (Godot_spec.md section 4; res://ui/honogurashi_theme.tres)
const COL_WASHI := Color(0.953, 0.925, 0.882, 0.94)       # #F3ECE1
const COL_CHARCOAL := Color(0.180, 0.161, 0.141, 0.95)    # #2E2924
const COL_WOOD := Color(0.353, 0.290, 0.227, 1.0)         # #5A4A3A
const COL_VERMILION := Color(0.784, 0.353, 0.267, 1.0)    # #C85A44
const COL_MOSS := Color(0.420, 0.557, 0.388, 1.0)         # #6B8E63
const COL_INK := Color(0.231, 0.196, 0.165, 1.0)          # #3B322A
const COL_PAPER_TEXT := Color(0.941, 0.910, 0.863, 1.0)   # #F0E8DC
const COL_WARM_LIGHT := Color(1.0, 0.878, 0.659, 1.0)     # #FFE0A8 amber warm white
const COL_MUTED := Color(0.290, 0.259, 0.220, 1.0)  # #4A4238 high contrast on washi #F3ECE1
const LIGHT_KINDS := {11: 3.6, 12: 2.6, 15: 2.8, 6: 2.0, 22: 2.2, 24: 1.8}  # kind -> radius in tiles

class _TerrainChunkCanvas:
	extends Node2D
	var chunk: Node2D
	func _draw() -> void:
		if chunk and chunk.host and chunk.map_w > 0:
			chunk.host._draw_terrain_into(get_canvas_item(), chunk.terrain,
				chunk.has_terrain, chunk.map_w, chunk.map_h,
				maxi(chunk.cx0 - 1, 0), maxi(chunk.cy0 - 1, 0),
				mini(chunk.cx1 + 1, chunk.map_w - 1), mini(chunk.cy1 + 1, chunk.map_h - 1),
				chunk.snow_cover)

class TerrainChunk:
	extends Node2D
	var host: Node2D
	var cx0 := 0
	var cy0 := 0
	var cx1 := 0
	var cy1 := 0
	var terrain: Array = []
	var has_terrain := false
	var map_w := 0
	var map_h := 0
	var snow_cover := 0.0
	var vp: SubViewport
	var canvas: _TerrainChunkCanvas
	var sprite: Sprite2D
	func setup(p_host: Node2D, x0: int, y0: int, x1: int, y1: int) -> void:
		host = p_host
		cx0 = x0
		cy0 = y0
		cx1 = x1
		cy1 = y1
		z_as_relative = false
		z_index = -10
		var t: int = int(p_host.TILE)
		vp = SubViewport.new()
		vp.world_2d = World2D.new()
		vp.disable_3d = true
		vp.transparent_bg = false
		vp.render_target_clear_mode = SubViewport.CLEAR_MODE_ALWAYS
		vp.render_target_update_mode = SubViewport.UPDATE_DISABLED
		vp.canvas_item_default_texture_filter = Viewport.DEFAULT_CANVAS_ITEM_TEXTURE_FILTER_LINEAR
		vp.size = Vector2i((x1 - x0 + 1) * t, (y1 - y0 + 1) * t)
		canvas = _TerrainChunkCanvas.new()
		canvas.chunk = self
		canvas.position = Vector2(-x0 * t, -y0 * t)
		vp.add_child(canvas)
		add_child(vp)
		sprite = Sprite2D.new()
		sprite.centered = false
		sprite.position = Vector2(x0 * t, y0 * t)
		sprite.texture = vp.get_texture()
		add_child(sprite)
	func bake() -> void:
		if canvas and vp:
			canvas.queue_redraw()
			vp.render_target_update_mode = SubViewport.UPDATE_ONCE

class _StaticObjChunkCanvas:
	extends Node2D
	var chunk: Node2D
	func _draw() -> void:
		if not chunk or not chunk.host:
			return
		var t: float = chunk.host.TILE
		var list: Array = []
		for res_node in chunk.resources:
			if res_node is Dictionary:
				list.append({"sort_y": (float(res_node.get("y", 0.0)) + 0.85) * t, "type": "res", "data": res_node})
		for obj in chunk.objs:
			if obj is Dictionary:
				var ox := int(obj.get("x", 0))
				var oy := int(obj.get("y", 0))
				var okind := int(obj.get("kind", 0))
				if okind == 1 and obj.get("anchor", null) is Array:
					continue
				var sy: float = float(oy + (2 if int(obj.get("footprint", 1)) >= 2 else 1)) * t
				if okind in [3, 9, 10, 11, 19]: sy = float(oy) * t + 4.0
				list.append({"sort_y": sy, "type": "obj", "x": ox, "y": oy, "data": obj})
		list.sort_custom(func(a: Dictionary, b: Dictionary) -> bool:
			return float(a["sort_y"]) < float(b["sort_y"]))
		for d in list:
			if str(d["type"]) == "res":
				chunk.host._draw_resource_on(self, d["data"], false)
			else:
				chunk.host._draw_object_on(self, int(d["x"]), int(d["y"]), d["data"], true)

class StaticObjectChunk:
	extends Node2D
	const PAD_L := 96
	const PAD_R := 96
	const PAD_T := 192
	const PAD_B := 64
	var host: Node2D
	var cx0 := 0
	var cy0 := 0
	var cx1 := 0
	var cy1 := 0
	var objs: Array = []
	var resources: Array = []
	var vp: SubViewport
	var canvas: _StaticObjChunkCanvas
	var sprite: Sprite2D
	func setup(p_host: Node2D, x0: int, y0: int, x1: int, y1: int) -> void:
		host = p_host
		cx0 = x0
		cy0 = y0
		cx1 = x1
		cy1 = y1
		z_as_relative = false
		z_index = -2
		var t: int = int(p_host.TILE)
		vp = SubViewport.new()
		vp.world_2d = World2D.new()
		vp.disable_3d = true
		vp.transparent_bg = true
		vp.render_target_clear_mode = SubViewport.CLEAR_MODE_ALWAYS
		vp.render_target_update_mode = SubViewport.UPDATE_DISABLED
		vp.canvas_item_default_texture_filter = Viewport.DEFAULT_CANVAS_ITEM_TEXTURE_FILTER_LINEAR
		vp.size = Vector2i((x1 - x0 + 1) * t + PAD_L + PAD_R, (y1 - y0 + 1) * t + PAD_T + PAD_B)
		canvas = _StaticObjChunkCanvas.new()
		canvas.chunk = self
		canvas.position = Vector2(-x0 * t + PAD_L, -y0 * t + PAD_T)
		vp.add_child(canvas)
		add_child(vp)
		sprite = Sprite2D.new()
		sprite.centered = false
		sprite.position = Vector2(x0 * t - PAD_L, y0 * t - PAD_T)
		sprite.texture = vp.get_texture()
		add_child(sprite)
	func bake() -> void:
		if canvas and vp:
			canvas.queue_redraw()
			vp.render_target_update_mode = SubViewport.UPDATE_ONCE

const TERRAIN_COLORS := {
	0: Color(0.32, 0.42, 0.24),  # Grass (moss-warm)
	1: Color(0.38, 0.30, 0.21),  # Dirt
	2: Color(0.62, 0.52, 0.40),  # Floor (wood)
	3: Color(0.55, 0.50, 0.44),  # Road (stone)
	4: Color(0.79, 0.68, 0.49),  # Sand (T-WEB-112 dimmer, no bright bank stroke)
	5: Color(0.37, 0.53, 0.60),  # ShallowWater #5f8699
	6: Color(0.24, 0.35, 0.43),  # DeepWater #3d5a6e
	7: Color(0.90, 0.93, 0.96),  # Snow #e6edf4 (T-CORE-15)
	8: Color(0.45, 0.40, 0.36),  # Rock mountain (T-CORE-23)
	9: Color(0.54, 0.48, 0.32),  # Riverbank #8a7a52 (T-WEB-112)
}

const RESOURCE_COLORS := {
	"iron": Color(0.55, 0.58, 0.64),
	"copper": Color(0.72, 0.42, 0.24),
	"gold": Color(0.88, 0.72, 0.24),
	"coal": Color(0.18, 0.18, 0.20),
	"scrap": Color(0.50, 0.40, 0.32),
	"wreck": Color(0.42, 0.36, 0.34),
	"parts": Color(0.42, 0.66, 0.72),
	"stone": Color(0.68, 0.68, 0.70),
}

# T-WEB-92 ore integrated into the mountain (Hu): vein colours
# [body, top facet, socket/outline] for rock-terrain ore kinds.
const ORE_VEIN_COLORS := {
	"stone": [Color(0.56, 0.56, 0.60), Color(0.74, 0.74, 0.77), Color(0.33, 0.33, 0.37)],
	"iron": [Color(0.34, 0.36, 0.41), Color(0.60, 0.64, 0.70), Color(0.19, 0.21, 0.24)],
	"copper": [Color(0.71, 0.35, 0.20), Color(0.88, 0.54, 0.32), Color(0.43, 0.21, 0.13)],
	"gold": [Color(0.79, 0.59, 0.18), Color(0.95, 0.80, 0.42), Color(0.49, 0.36, 0.10)],
	"coal": [Color(0.17, 0.17, 0.19), Color(0.35, 0.35, 0.39), Color(0.07, 0.07, 0.09)],
}

# Mineral sparkle (Hu 2026-12-29: 礦物微光): per-kind glint
# colour + intensity; gold brightest, coal/stone faint.
const RESOURCE_GLINT := {
	"gold": [Color(1.0, 0.84, 0.43), 1.0],
	"iron": [Color(0.82, 0.89, 1.0), 0.75],
	"copper": [Color(1.0, 0.70, 0.50), 0.8],
	"parts": [Color(0.67, 0.94, 0.92), 0.8],
	"coal": [Color(0.78, 0.80, 0.86), 0.35],
	"scrap": [Color(1.0, 0.86, 0.71), 0.4],
	"wreck": [Color(1.0, 0.86, 0.71), 0.35],
	"stone": [Color(1.0, 1.0, 1.0), 0.3],
}

const SPECIES_COLORS := {
	"Human": Color(0.95, 0.80, 0.60),
	"Android": Color(0.60, 0.86, 0.82),
	"Robot": Color(0.72, 0.78, 0.88),
	"Uploaded": Color(0.82, 0.70, 0.96),
	"AI": Color(0.56, 0.88, 0.98),
}

const QUICK_ACTIONS := [
	"core:chop", "core:gather", "core:eat", "core:charge", "core:sleep",
	"core:fetch_water", "example.survival_workshop:purify_water",
	"core:relax", "core:socialize",
]

const SPEEDS := [0, 1, 3, 6]
const SPEED_LABELS := ["||", "1x", "3x", "6x"]

# CanvasModulate day/night keyframes (Godot_spec.md 4.2): dawn #B8C8DC,
# day #FFF6E8, dusk #E8A67A, night #637193 (within #5B698C-#6A789B floor).
const TINT_KEYS := [
	[0.0, Color(0.388, 0.443, 0.576)],
	[4.5, Color(0.388, 0.443, 0.576)],
	[5.8, Color(0.722, 0.784, 0.863)],
	[8.0, Color(1.0, 0.965, 0.910)],
	[16.0, Color(1.0, 0.965, 0.910)],
	[18.0, Color(0.910, 0.651, 0.478)],
	[19.5, Color(0.388, 0.443, 0.576)],
	[24.0, Color(0.388, 0.443, 0.576)],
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
var selected := -1
var selected_animal_id := -1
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
var tool_move_from := Vector2i(-1, -1)
var tool_move_name := ""
const MOVABLE_OBJ_KINDS := [3, 4, 6, 9, 10, 11, 12, 13, 14, 15, 16, 19, 20, 22, 23, 24, 25, 26, 27]
const POWER_OBJ_KINDS := [6, 11, 12, 20, 21, 22, 23, 24, 25, 33, 34, 38, 40, 41]
const DRAG_BLUEPRINT_STRUCTURES := ["wall", "floor", "wire", "stockpile", "growing", "dumping"]
var tool_drag_active := false
var tool_drag_start := Vector2i(-1, -1)
var tool_drag_end := Vector2i(-1, -1)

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
var ai_conn_ok: Variant = null     # null=unchecked, true=reachable, false=failed/offline
var ai_conn_err := ""
var ai_ping_timer := 0.0
var ai_ping_silent := false
var ai_last_audit_sig := ""

# Draggable / resizable window layout persistence
var all_windows: Array = []
var saved_win_rects: Dictionary = {}
var win_maximized := false

# Quit confirm-save dialog
var quit_confirm_overlay: Control
var quit_slot_edit: LineEdit
var lbl_quit_status: Label
var btn_quit_save: Button
var btn_quit_nosave: Button
var btn_quit_cancel: Button
var quit_after_save := false
var quit_save_timer := 0.0
var quit_prev_speed := 1

# Automation / CLI flags
var screenshot_requested := false
var screenshot_path := "res://screenshot.png"
var screenshot_countdown := -1
var screenshot_delay_sec := 0.0
var open_ai_on_start := false
var open_menu_on_start := false
var open_work_on_start := false
var open_debug_on_start := false
var skip_main_menu := false
var open_build_on_start := false
var open_research_on_start := false
var open_save_on_start := false
var open_pause_on_start := false
var open_main_menu_on_start := false
var open_char_select_on_start := false  # --open-char-select (screenshots)
var open_quit_prompt_on_start := false

# Inspector collapsible states
var health_open := false
var gear_open := false
var ai_orders_open := false
var btn_ai_orders_toggle: Button
var ai_orders_detail_box: VBoxContainer
var insp_active_tab := "status"
var insp_tab_btns: Dictionary = {}
var insp_tab_pages: Dictionary = {}
var insp_portrait: TextureRect
var lbl_sel_sub: Label
var insp_status_badge_box: HBoxContainer
var insp_status_sig := ""
var insp_alert_badges_box: HFlowContainer
var insp_alert_sig := ""
var bar_job_prog: ProgressBar
var lbl_sel_next: Label
var btn_dir_chip: Button
var mood_sources_box: GridContainer
var mood_sources_sig := ""
var lbl_gear_clothing: Label
var icon_gear_clothing: TextureRect
var lbl_gear_weapon: Label
var icon_gear_weapon: TextureRect
var lbl_gear_carry: Label
var icon_gear_carry: TextureRect
var bio_chips_flow: HFlowContainer
var bio_chips_sig := ""
var skill_bars: Dictionary = {}
var skill_lvls: Dictionary = {}
var skill_passions: Dictionary = {}

# Debug console log cache (deduped)
var debug_entries: Array[Dictionary] = []
var debug_seen: Dictionary = {}
var debug_cleared_before_tick := -1

# Fast per-snapshot lookup maps (rebuilt on _apply_snapshot)
var obj_map: Dictionary = {}       # Vector2i -> Dictionary
var zone_map: Dictionary = {}      # Vector2i -> int
var zone_info_map: Dictionary = {} # Vector2i -> Dictionary (moisture/irrigated)
var zone_overlay_map: Dictionary = {} # Vector2i -> Array[int] overlay kinds 10-14 (T-WEB-67)
var bp_map: Dictionary = {}        # Vector2i -> Dictionary (pending)

# Toast
var toast_timer := 0.0

# HUD root & major regions
var canvas_modulate: CanvasModulate
var lights_root: Node2D
var light_pool: Dictionary = {}  # "x,y,kind" -> PointLight2D
var light_texture: GradientTexture2D
var force_hour := -1.0  # --force-hour=HH visual override (verification/screenshots)
var trend_samples: Array = []  # [{tick, values}] resource trend history (client-only)
var speech_overlay: Control
var pawn_vis_pos: Dictionary = {}   # int pawn_id -> Vector2 interpolated world pos
var top_panel: PanelContainer
var other_stock_panel: PanelContainer
var pawn_bar_scroll: ScrollContainer
var pawn_bar_box: HBoxContainer
var alerts_panel: PanelContainer
var minimap_panel: PanelContainer
var minimap_ctrl: Control
var lbl_minimap_title: Label
const MINIMAP_DEFAULT_W := 340.0
const MINIMAP_MIN_W := 200.0
const MINIMAP_MAX_W := 520.0
var minimap_w := MINIMAP_DEFAULT_W
# Resolution planning: design base 1920x1080, canvas_items/expand stretch
# scales all UI proportionally (720p x0.67, 1080p x1, 1440p x1.33, 4K x2).
var ui_scale := 1.0
var tile_info_panel: PanelContainer
var inspector_panel: PanelContainer
var cell_inspector_panel: PanelContainer
var cell_insp_scroll: ScrollContainer
var ctx_menu_panel: PanelContainer
var ctx_menu_box: VBoxContainer
var rmb_down := false
var rmb_start := Vector2.ZERO
var rmb_dragged := false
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
var alerts_box: VBoxContainer
var alerts_sig := ""
var alerts_collapsed := false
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
var need_labels: Dictionary = {}
var need_vals: Dictionary = {}
var lbl_sel_dir: Label
var lbl_sel_dir_meta: Label
var btn_ai_pawn: Button
var btn_clear_dir: Button
var btn_cancel_job: Button
var lbl_social: Label
var action_buttons: Array[Button] = []
var lbl_cell_title: Label
var lbl_cell_body: Label
var cell_actions_box: VBoxContainer
var cell_btns_flow: HFlowContainer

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
var work_table_box: VBoxContainer
var work_mode_tab := "priorities"
var work_check_mode := false
var work_tab_btns: Dictionary = {}
var work_mode_btn: Button
var sched_brush := "work"
var sched_painting := false
var sched_brush_btns: Dictionary = {}
var sched_toolbar: HBoxContainer
var work_built_sig := ""
var lbl_res_points: Label
var lbl_res_current: Label
var res_scroll: ScrollContainer
var tech_tree_ctrl: Control
var opt_dbg_pawn: OptionButton
var opt_dbg_src: OptionButton
var txt_dbg_log: Label
var dbg_last_sig := ""

var modal_stack: Array = []  # focus order; ESC closes the top one
var build_bar_panel: PanelContainer
var build_cat_row: HBoxContainer
var build_item_row: HBoxContainer
var build_bar_mode := ""  # "" | "orders" | "architect" | "prefab"
var build_category := "structure"
var build_built_sig := ""
var main_menu_overlay: Control
# Character select (T-UI-10): snapshot.character_pool cards, pick 3.
var char_select_overlay: Control
var char_select_grid: GridContainer
var char_select_hint: Label
var char_select_confirm_btn: Button
var char_select_selected: Dictionary = {}  # character id -> true
var char_select_pool_sig := ""
var char_select_card_btns: Dictionary = {}  # character id -> Button
var char_select_card_checks: Dictionary = {}  # character id -> Label
var map_size_selected := 250
var map_type_selected := "plains"
var map_size_btns: Dictionary = {}
var map_type_btns: Dictionary = {}
var pause_overlay: Control
var save_win: PanelContainer
var save_list_box: VBoxContainer
var save_preview_rect: TextureRect
var save_preview_label: Label
var save_slot_edit: LineEdit
var save_status_label: Label
var opt_save_mode: OptionButton
var opt_save_autosave: OptionButton
var save_slots: Array = []
var selected_save_slot := ""
var save_settings: Dictionary = {"mode": "free", "autosave": "daily"}
var dust_particles: GPUParticles2D
var firefly_particles: GPUParticles2D
var rain_particles: GPUParticles2D
var snow_particles: GPUParticles2D
var paper_mat: ShaderMaterial
var force_weather := ""      # --force-weather=rain|snow|wind|clear (display only)
var force_precip := -1.0     # --force-precip=0..1 (display only)
var force_drafted := false   # --force-drafted (display only, selected pawn)
var insp_tab_override := ""  # --insp-tab=status|gear|skills|ai (screenshots: select first pawn, press tab btn)
var open_warehouse_on_start := false
var open_sys_mode := ""  # --open-systems=production|expedition|... (screenshots)
var exp_selected_members: Dictionary = {}  # pawn_id -> true (expedition picker)
var exp_selected_map_id: Variant = null  # map id as core sent it (int or String)
var lbl_prosthetics: Label
var prosthetics_box: VBoxContainer
var prosthetics_sig := ""
var weapon_box: VBoxContainer
var weapon_sig := ""
var targeted_hostile_id: Variant = null  # last clicked hostile (ring)
# Seed share/import (snapshot.share_code / world_seed; settings tab)
var lbl_seed_code: Label
var btn_seed_copy: Button
var edt_seed_import: LineEdit
var btn_seed_import: Button
# Tutorial panel (snapshot.tutorial; graceful when absent)
var tutorial_panel: PanelContainer
var lbl_tutorial_title: Label
var lbl_tutorial_body: Label
var lbl_tutorial_progress: Label
var btn_tutorial_skip: Button
var btn_tutorial_reset: Button
var tutorial_local_state := ""  # "" | "skipped" (optimistic, until core agrees)
var tutorial_dismissed := false
var open_settings_tab := ""  # --open-settings=game|display|audio|controls|ai|save|seed|tutorial|menu|debug
var warehouse_win: PanelContainer
var warehouse_box: VBoxContainer
var sys_win: PanelContainer
var sys_box: VBoxContainer
var sys_title: Label
var sys_mode := "animals"
var sys_built_sig := ""
var sys_tab_btns: Dictionary = {}
var prod_station_filter := "all"
var prod_cat_filter := "all"
var prod_bench_x := -999999  # T-CORE-19 per-bench queue; -999999 = all
var prod_bench_y := -999999
var animal_species_filter := "all"
var trade_cat_filter := "all"
const ANIMAL_SPECIES: Array[String] = ["rabbit", "chicken", "fox",
	"deer", "goat", "wolf"]
const ANIMAL_FRAME_NAMES: Array[String] = ["idle", "walk1", "walk2",
	"eat", "sleep"]
var animal_frames: Dictionary = {}  # species -> {frame: Texture2D}
var tree_textures: Dictionary = {}  # "pine"|"oak"|"birch"|"dead"|"berry"|"bamboo" -> Texture2D
var res_textures: Dictionary = {}   # "iron"|"gold"|"coal"|"scrap"|"wreck"|"parts"|"stone" -> Texture2D
var obj_textures: Dictionary = {}   # int ObjKind -> Texture2D
var obj_textures_by_name: Dictionary = {}  # String name -> Texture2D
var hostile_raider_tex: Texture2D
var caravan_tex: Texture2D
const OBJ_SPRITE_MAP := {
	3: "bed", 4: "workbench", 6: "terminal", 9: "table", 10: "chair",
	11: "lamp", 12: "heater", 13: "water_tank", 14: "research_bench",
	15: "stove", 16: "crafting_bench", 18: "well", 19: "sleeping_bag",
	20: "solar_panel", 22: "wood_generator", 23: "battery", 24: "relay",
	25: "sprinkler", 26: "campfire", 27: "chess_table",
}
const ITEM_SPRITE_IDS: Array[String] = [
	"wood", "plank", "stone", "stone_block", "iron_ore", "copper_ore", "steel", "gold_ore", "coal", "scrap_metal",
	"raw_water", "clean_water", "food", "preserved_food", "potato", "rice", "egg", "milk", "meat", "meal", "cheese", "herb",
	"parts", "standard_battery", "saw", "pot", "wrench", "medicine", "advanced_medicine", "prosthetic_arm", "prosthetic_leg",
	"neural_implant", "wool", "leather", "cloth", "clothing", "leather_clothing", "club", "bow", "arrow", "sleeping_bag",
]
var item_textures: Dictionary = {}  # item_id -> Texture2D
var crop_textures: Dictionary = {}  # "<species>_<stage>" -> Texture2D
var animal_visual: Dictionary = {}  # id -> {pos:Vector2,face,last_move}
var door_open: Dictionary = {}      # "x,y" -> openness 0..1
const ANIMAL_COLORS := {"rabbit": Color(0.92, 0.88, 0.82),
	"chicken": Color(0.96, 0.94, 0.88),
	"fox": Color(0.85, 0.48, 0.22),
	"deer": Color(0.62, 0.45, 0.30),
	"goat": Color(0.88, 0.84, 0.76)}
var warehouse_sig := ""
# Inspector health/gear/draft widgets
var btn_draft: Button
var lbl_draft_state: Label
var health_bars: Dictionary = {}
var health_vals: Dictionary = {}
var lbl_bleeding: Label
var conditions_box: VBoxContainer
var conditions_sig := ""
var opt_medical: OptionButton
var rescue_row: HBoxContainer
var lbl_rescue: Label
var btn_rescue: Button
var bar_load: ProgressBar
var lbl_load: Label
var drafted_override: Dictionary = {}   # pid -> bool (until snapshot agrees)
var medical_override: Dictionary = {}   # pid -> policy string
# Settings (spec 7.3): applied values + staged pending edits
var settings: Dictionary = {}
var pending_settings: Dictionary = {}
var settings_dirty := false
var settings_tabs: TabContainer
var settings_confirm: ConfirmationDialog
var set_controls: Dictionary = {}  # key -> Control (staged form widgets)
var _filling_settings := false
var smoke_root: Node2D
var smoke_pool: Dictionary = {}
var particle_texture: GradientTexture2D
var pawn_textures: Dictionary = {}  # pawn id 0..7 -> idle Texture2D (legacy)
var pawn_frames: Dictionary = {}    # pawn id -> {frame_name: Texture2D}
var app_textures: Dictionary = {}   # T-ART-10 appearance layers app_*.png
const FRAME_NAMES: Array[String] = ["idle", "blink", "walk1", "walk2", "work", "carry", "sleep", "happy", "angry", "sad", "talk", "tired", "eat", "attack", "downed", "sit", "work_back", "idle_side", "walk_side1", "walk_side2", "work_side", "carry_side", "talk_side"] # T-ART-09 side profile (faces right, mirrored for left)
const FRAME_FALLBACK := {"blink": "idle", "happy": "talk", "angry": "tired", "sad": "tired", "eat": "idle", "attack": "work", "downed": "sleep", "sit": "happy", "work_back": "work", "idle_side": "idle", "walk_side1": "walk1", "walk_side2": "walk2", "work_side": "work", "carry_side": "carry", "talk_side": "talk"}
# T-ART-07: station jobs face a facility; back-to-player frame unless
# the facility is south of the pawn (pawn then faces the player).
# char{N}_work_back.png pending Hu upload to client/assets/; until then
# FRAME_FALLBACK work_back->work keeps the front work frame.
const STATION_JOBS: Array[String] = ["core:bill", "core:research", "core:repair_object",
	"example.survival_workshop:purify_water",
	"example.survival_workshop:preserve_food",
	"example.survival_workshop:repair_machine"]
var pawn_facing: Dictionary = {}    # pawn id -> 1.0 / -1.0
var pawn_dir: Dictionary = {}       # pawn id -> Vector2 last move dir (T-ART-09)
var cam_tween: Tween
var redraw_timer := 0.0
# Perf counters (--perf): frame/draw/HUD ms EMA, printed every 5s.
var perf_enabled := false
var perf_frame_ms := 0.0
var perf_draw_ms := 0.0
var perf_draw_max := 0.0
var perf_hud_ms := 0.0
var perf_print_timer := 0.0
var perf_draws := 0
# Terrain chunk cache: static terrain is recorded once per 25x25
# chunk (own CanvasItem) and only re-recorded when its terrain or
# snow bucket changes. _draw() then only does dynamic layers.
const TERRAIN_CHUNK := 32
var world_25d: Node3D
var render_mode_override := ""
var pitch_override := -1.0
var terrain_chunks: Array = []
var terrain_cache_mode := "dual" # T-WEB-113
var terrain_cache: Array = []
var terrain_cache_has := false
var terrain_cache_snow := -1.0
var terrain_cache_w := 0
# Option D incremental sync + static object chunk cache (ADR-27).
const DYNAMIC_OBJ_KINDS := {4: true, 6: true, 8: true, 12: true, 14: true, 15: true, 16: true, 21: true, 22: true, 24: true, 25: true, 26: true}
const KEYED_SYNC_FIELDS := ["objects", "zones", "resources", "crops", "pawns", "items", "blueprints", "animals", "hostiles", "bills", "incidents", "expeditions", "missions"]
var snap_key_idx: Dictionary = {}      # field -> {id_str -> Array index}
var dynamic_objs: Dictionary = {}      # Vector2i -> Dictionary
var burning_objs: Dictionary = {}      # Vector2i -> Dictionary
var net_objs: Dictionary = {}          # Vector2i -> network_id
var water_cells: Array[Vector3i] = []  # (x, y, terrain_code) for animated crests
var bp_id_cell: Dictionary = {}        # int(id) -> Vector2i
var terrain_dirty_flag := true
var object_chunks: Array = []
var obj_chunk_map: Dictionary = {}     # Vector2i(ci, cj) -> StaticObjectChunk
var obj_chunks_dirty_all := true
var dirty_obj_chunks: Dictionary = {}  # Vector2i(ci, cj) -> true
var obj_chunks_w := 0
var obj_chunks_h := 0
var terrain_cache_h := 0
var minimap_rebuild_timer := 99.0
var minimap_last_counts := ""
var hud_heavy_timer := 99.0
var sync_pool_timer := 99.0
var particle_timer := 99.0
var pawn_vis_from: Dictionary = {}
var pawn_vis_to: Dictionary = {}
var pawn_vis_t: Dictionary = {}
var pawn_vis_path: Dictionary = {}       # int pid -> PackedVector2Array (step-by-step waypoints)
var pawn_last_trail_tick: Dictionary = {} # int pid -> int last consumed trail tick

var hud_dirty := true
var last_hud_tick := -1

func _ready() -> void:
	get_tree().set_auto_accept_quit(false)
	get_viewport().size_changed.connect(_on_viewport_size_changed)
	_load_settings()
	_load_locale()
	_load_ai_settings()
	_load_ui_settings()
	_update_ui_scale()
	_parse_user_args()
	if font_size_override > 0:
		ui_font_size = clampi(font_size_override, MIN_FONT_SIZE, MAX_FONT_SIZE)
	if content_font_override > 0:
		content_font_size = clampi(content_font_override, MIN_CONTENT_FONT_SIZE, MAX_CONTENT_FONT_SIZE)
	_setup_font_and_theme()
	_setup_camera()
	_setup_daynight()
	_setup_particles()
	_load_pawn_sprites()
	_load_appearance_sprites()
	_load_animal_sprites()
	_load_world_sprites()
	world_25d = World25DScript.new()
	add_child(world_25d)
	world_25d.setup(self)
	_setup_speech_overlay()
	_setup_hud()
	if insp_tab_override != "" and insp_tab_btns.has(insp_tab_override):
		(insp_tab_btns[insp_tab_override] as Button).pressed.emit()
		print("INSP_TAB pressed=", insp_tab_override, " active=", insp_active_tab)
	_apply_settings(false)
	_apply_render_mode()
	_apply_font_size(ui_font_size)
	_apply_content_font_size(content_font_size)
	_apply_saved_window_rects()
	call_deferred("_apply_saved_window_rects")
	_load_fallback_snapshot()
	if open_build_on_start:
		_set_build_bar_visible(true)
	elif open_research_on_start:
		_toggle_modal(research_win)
	elif open_save_on_start:
		_open_save_window()
	elif open_pause_on_start:
		_set_pause_visible(true)
	elif open_warehouse_on_start:
		_toggle_modal(warehouse_win)
	elif open_sys_mode != "":
		_open_systems(open_sys_mode)
	elif open_settings_tab != "":
		_open_settings(open_settings_tab)
	elif open_ai_on_start:
		_open_settings("ai")
	elif open_menu_on_start:
		_toggle_modal(menu_win)
	elif open_work_on_start:
		_toggle_modal(work_win)
	elif open_debug_on_start:
		_toggle_modal(debug_win)
	elif open_quit_prompt_on_start:
		_request_quit_with_save_prompt()
	if open_main_menu_on_start or (not skip_main_menu and not screenshot_requested):
		_set_main_menu_visible(true)
	if open_char_select_on_start:
		_set_main_menu_visible(true)
		_open_char_select()
	_try_connect()
	queue_redraw()

# ---- Locale & Fonts ----
func _load_locale() -> void:
	I18n.load_locale(str(settings.get("language", "system")))
	locale_dict = I18n._locale
	fallback_dict = I18n._fallback

func tr_key(key: String, args: Dictionary = {}) -> String:
	return I18n.t(key, args)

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
	# Emoji fallback (Hu: tofu boxes in HUD): the text fonts above
	# have no emoji glyphs, so 戰/遠/水/... rendered as boxes.
	# Chain the platform color-emoji font as a Font fallback; it
	# applies to theme labels and canvas draw_string(ui_font) alike.
	var emoji_font := SystemFont.new()
	emoji_font.font_names = PackedStringArray([
		"Segoe UI Emoji",      # Windows
		"Apple Color Emoji",   # macOS
		"Noto Color Emoji",    # Linux
	])
	ui_font.fallbacks = [emoji_font]
	var loaded_theme = load("res://ui/honogurashi_theme.tres")
	ui_theme = loaded_theme if loaded_theme is Theme else Theme.new()
	ui_theme.default_font = ui_font
	ui_theme.default_font_size = ui_font_size
	ui_theme.set_icon("checked", "CheckBox", _make_checkbox_icon(true, false))
	ui_theme.set_icon("unchecked", "CheckBox", _make_checkbox_icon(false, false))
	ui_theme.set_icon("checked_disabled", "CheckBox", _make_checkbox_icon(true, true))
	ui_theme.set_icon("unchecked_disabled", "CheckBox", _make_checkbox_icon(false, true))

func _make_checkbox_icon(checked: bool, disabled: bool) -> ImageTexture:
	var sz := 18
	var img := Image.create(sz, sz, false, Image.FORMAT_RGBA8)
	img.fill(Color(0, 0, 0, 0))
	var alpha := 0.45 if disabled else 1.0
	var border_col := Color(COL_WOOD.r, COL_WOOD.g, COL_WOOD.b, alpha)
	var fill_col := Color(COL_VERMILION.r, COL_VERMILION.g, COL_VERMILION.b, alpha) if checked \
		else Color(0.985, 0.969, 0.933, alpha)
	var mark_col := Color(1.0, 0.98, 0.95, alpha)
	for y in range(sz):
		for x in range(sz):
			var cx := 0
			if x < 3: cx = 3 - x
			elif x > sz - 4: cx = x - (sz - 4)
			var cy := 0
			if y < 3: cy = 3 - y
			elif y > sz - 4: cy = y - (sz - 4)
			if cx * cx + cy * cy > 10:
				continue
			var is_border := x < 2 or y < 2 or x >= sz - 2 or y >= sz - 2 or (cx * cx + cy * cy >= 5)
			img.set_pixel(x, y, border_col if is_border else fill_col)
	if checked:
		var pts: Array[Vector2i] = [
			Vector2i(4, 9), Vector2i(5, 10), Vector2i(6, 11), Vector2i(7, 12),
			Vector2i(8, 11), Vector2i(9, 10), Vector2i(10, 9), Vector2i(11, 8),
			Vector2i(12, 7), Vector2i(13, 6), Vector2i(14, 5),
		]
		for p in pts:
			for dy in range(-1, 2):
				for dx in range(0, 2):
					var px: int = p.x + dx
					var py: int = p.y + dy
					if px >= 2 and py >= 2 and px < sz - 2 and py < sz - 2:
						if abs(dx) + abs(dy) <= 1:
							img.set_pixel(px, py, mark_col)
	return ImageTexture.create_from_image(img)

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
		if parsed.has("minimap_w"):
			minimap_w = clampf(float(parsed["minimap_w"]), MINIMAP_MIN_W, MINIMAP_MAX_W)
		if parsed.has("win_maximized"):
			win_maximized = bool(parsed["win_maximized"])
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
			"win_maximized": win_maximized,
			"minimap_w": minimap_w,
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
	w.focus_requested.connect(_on_window_focus_requested)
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

func _update_ui_scale() -> void:
	var win := Vector2(DisplayServer.window_get_size())
	if win.x > 0.0 and win.y > 0.0:
		ui_scale = clampf(minf(win.x / 1920.0, win.y / 1080.0), 0.5, 2.5)

func _on_viewport_size_changed() -> void:
	_update_ui_scale()
	if DisplayServer.get_name() != "headless" and not screenshot_requested and str(settings.get("window_mode", "windowed")) == "windowed":
		win_maximized = (DisplayServer.window_get_mode() == DisplayServer.WINDOW_MODE_MAXIMIZED)
	_apply_saved_window_rects()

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
	if lbl_minimap_title: lbl_minimap_title.add_theme_font_size_override("font_size", sz)
	if lbl_alerts: lbl_alerts.add_theme_font_size_override("font_size", sz)
	if lbl_cell_body: lbl_cell_body.add_theme_font_size_override("font_size", sz)
	if txt_dbg_log: txt_dbg_log.add_theme_font_size_override("font_size", maxi(11, sz - 1))
	_syncing_font_controls = true
	var prev_fill := _filling_settings
	_filling_settings = true
	if slider_content_font_size: slider_content_font_size.value = sz
	if spin_content_font_size: spin_content_font_size.value = sz
	_filling_settings = prev_fill
	_syncing_font_controls = false

func _set_minimap_size(w: float, persist: bool) -> void:
	minimap_w = clampf(w, MINIMAP_MIN_W, MINIMAP_MAX_W)
	if minimap_panel:
		minimap_panel.set("has_custom_rect", false)
		saved_win_rects.erase("minimap")
	_apply_font_size(ui_font_size)
	if persist:
		_save_ui_settings_disk()

func _restore_anchors(w: Control, al: float, at: float, ar: float, ab: float, gh: Control.GrowDirection, gv: Control.GrowDirection) -> void:
	w.anchor_left = al
	w.anchor_top = at
	w.anchor_right = ar
	w.anchor_bottom = ab
	w.grow_horizontal = gh
	w.grow_vertical = gv

func _pawn_card_size(sz: int) -> Vector2:
	return Vector2(clampf(roundf(sz * 8.2), 112.0, 210.0), roundf(sz * 3.8 + 16.0))

func _layout_bottom_inspectors() -> void:
	var sz := ui_font_size
	var sc := float(sz) / 15.0
	var bottom_bar_h := roundf(sz * 2.2 + 18.0)
	var bottom_h := bottom_bar_h + 12.0
	var insp_w := clampf(roundf(400.0 * sc), 380.0, 560.0)
	var insp_h := clampf(roundf(520.0 * sc), 490.0, 700.0)  # spec 440 too short for its own status content at font 15
	if tile_info_panel:
		tile_info_panel.visible = false
	if inspector_panel and not _win_has_custom(inspector_panel):
		_restore_anchors(inspector_panel, 0.0, 1.0, 0.0, 1.0, Control.GROW_DIRECTION_END, Control.GROW_DIRECTION_BEGIN)
		inspector_panel.offset_left = 6.0
		inspector_panel.offset_right = 6.0 + insp_w
		inspector_panel.offset_bottom = -bottom_h - 4.0
		inspector_panel.offset_top = -bottom_h - 4.0 - insp_h
	_position_cell_popover()

func _position_cell_popover() -> void:
	if not cell_inspector_panel or not cell_inspector_panel.visible:
		return
	var vp := get_viewport_rect().size
	if vp.x <= 0.0 or vp.y <= 0.0:
		vp = Vector2(1280.0, 720.0)
	var sz := ui_font_size
	var sc := float(sz) / 15.0
	var top_h := roundf(sz * 2.25 + 16.0) + 12.0
	var bottom_h := roundf(sz * 2.2 + 18.0) + 12.0
	var target_world := Vector2.ZERO
	var valid := false
	if selected_animal_id >= 0:
		var a := _find_animal(selected_animal_id)
		if not a.is_empty():
			target_world = Vector2(float(a.get("x", 0)) + 0.5, float(a.get("y", 0)) + 0.5) * TILE
			valid = true
	elif inspect_cell.x >= 0 and inspect_cell.y >= 0:
		target_world = Vector2(float(inspect_cell.x) + 0.5, float(inspect_cell.y) + 0.5) * TILE
		valid = true
	if not valid:
		return
	var anchor := _world_2d_to_screen(target_world, 0.55)
	var pop_w := clampf(roundf(248.0 * sc), 220.0, 268.0)
	cell_inspector_panel.custom_minimum_size = Vector2(pop_w, 0.0)
	var pop_sz := cell_inspector_panel.get_combined_minimum_size()
	pop_sz.x = maxf(pop_w, pop_sz.x)
	var gap := 12.0
	var px := anchor.x + gap
	if px + pop_sz.x > vp.x - 8.0:
		px = anchor.x - pop_sz.x - gap
	var py := anchor.y - pop_sz.y * 0.35
	if py + pop_sz.y > vp.y - bottom_h - 8.0:
		py = vp.y - bottom_h - 8.0 - pop_sz.y
	if py < top_h + 8.0:
		py = top_h + 8.0
	px = clampf(px, 8.0, maxf(8.0, vp.x - pop_sz.x - 8.0))
	_restore_anchors(cell_inspector_panel, 0.0, 0.0, 0.0, 0.0, Control.GROW_DIRECTION_END, Control.GROW_DIRECTION_END)
	cell_inspector_panel.offset_left = roundf(px)
	cell_inspector_panel.offset_top = roundf(py)
	cell_inspector_panel.offset_right = roundf(px + pop_sz.x)
	cell_inspector_panel.offset_bottom = roundf(py + pop_sz.y)
	cell_inspector_panel.size = pop_sz

func _apply_font_size(sz: int) -> void:
	if ui_theme:
		ui_theme.default_font_size = sz
	var sc := float(sz) / 15.0
	var top_h := roundf(sz * 2.25 + 16.0)
	var bottom_bar_h := roundf(sz * 2.2 + 18.0)
	var bottom_h := bottom_bar_h + 12.0  # reserved incl. capsule margins
	var side_w := clampf(roundf(188.0 * sc), 180.0, 260.0)
	var alert_w := clampf(roundf(300.0 * sc), 280.0, 420.0)
	var insp_w := clampf(roundf(400.0 * sc), 380.0, 560.0)
	var insp_h := clampf(roundf(520.0 * sc), 490.0, 700.0)  # 4-tab layout (Godot_spec.md 6.2.1)
	var bar_y := top_h + 12.0
	var card_sz := _pawn_card_size(sz)
	var card_bar_h := card_sz.y + 14.0

	if top_panel:
		# Top-center resource capsule (Godot_spec.md 5.2), not a full-width bar.
		top_panel.offset_top = 6.0
		top_panel.offset_bottom = 6.0 + top_h
		top_panel.offset_left = 0.0
		top_panel.offset_right = 0.0
	if bottom_bar_panel:
		# Bottom-center main-tab capsule (5.5).
		bottom_bar_panel.offset_bottom = -6.0
		bottom_bar_panel.offset_top = -6.0 - bottom_bar_h
		bottom_bar_panel.offset_left = 0.0
		bottom_bar_panel.offset_right = 0.0
	var clock_h := roundf(sz * 6.6 + 40.0)
	var clock_w := clampf(roundf(312.0 * sc), 296.0, 430.0)
	var actual_clock_w := maxf(clock_w, clock_panel.get_combined_minimum_size().x if clock_panel else clock_w)
	var actual_clock_h := maxf(clock_h, clock_panel.get_combined_minimum_size().y if clock_panel else clock_h)
	if clock_panel and not _win_has_custom(clock_panel):
		# Top-left time/weather/speed capsule (Godot_spec.md 5.1).
		_restore_anchors(clock_panel, 0.0, 0.0, 0.0, 0.0, Control.GROW_DIRECTION_END, Control.GROW_DIRECTION_END)
		clock_panel.offset_left = 6.0
		clock_panel.offset_right = 6.0 + actual_clock_w
		clock_panel.offset_top = bar_y
		clock_panel.offset_bottom = bar_y + actual_clock_h
	if other_stock_panel and not _win_has_custom(other_stock_panel):
		_restore_anchors(other_stock_panel, 0.0, 0.0, 0.0, 0.0, Control.GROW_DIRECTION_END, Control.GROW_DIRECTION_END)
		other_stock_panel.offset_left = 6.0
		other_stock_panel.offset_top = bar_y + actual_clock_h + 6.0
		other_stock_panel.offset_right = side_w
		other_stock_panel.offset_bottom = bar_y + actual_clock_h + 6.0
	if pawn_bar_scroll:
		pawn_bar_scroll.offset_left = actual_clock_w + 14.0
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
		var ah := clampf(roundf(245.0 * sc), 220.0, 350.0)
		if saved_win_rects.has("alerts_legacy_sz") and saved_win_rects["alerts_legacy_sz"] is Dictionary:
			var leg: Dictionary = saved_win_rects["alerts_legacy_sz"]
			aw = float(leg.get("w", aw))
			ah = float(leg.get("h", ah))
		_restore_anchors(alerts_panel, 1.0, 0.0, 1.0, 0.0, Control.GROW_DIRECTION_BEGIN, Control.GROW_DIRECTION_END)
		alerts_panel.offset_right = -6.0
		alerts_panel.offset_left = -aw - 6.0
		alerts_panel.offset_top = bar_y
		alerts_panel.offset_bottom = bar_y + ah
		if pawn_bar_scroll:
			pawn_bar_scroll.offset_right = -(aw + 12.0)
	if minimap_panel and not _win_has_custom(minimap_panel):
		# Bottom-right rounded minimap (Godot_spec.md 5.4).
		var mm_w := minimap_w
		_restore_anchors(minimap_panel, 1.0, 1.0, 1.0, 1.0, Control.GROW_DIRECTION_BEGIN, Control.GROW_DIRECTION_BEGIN)
		minimap_panel.offset_left = -mm_w - 6.0
		minimap_panel.offset_right = -6.0
		minimap_panel.offset_bottom = -bottom_h - 4.0
		minimap_panel.offset_top = minimap_panel.offset_bottom - (mm_w + 64.0)
	if tile_info_panel:
		tile_info_panel.visible = false
	_layout_bottom_inspectors()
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
	for w in all_windows:
		if w != null and w.has_method("set_title_font_size"):
			w.set_title_font_size(title_sz if all_modals.has(w) else sz)
	if lbl_ai_info: lbl_ai_info.add_theme_font_size_override("font_size", sub_sz)
	if lbl_ai_hint: lbl_ai_hint.add_theme_font_size_override("font_size", sub_sz)
	if lbl_menu_hint: lbl_menu_hint.add_theme_font_size_override("font_size", sub_sz)
	if lbl_clock_time: lbl_clock_time.add_theme_font_size_override("font_size", title_sz)

	var bar_h := maxf(10.0, roundf(sz * 0.72))
	for k in need_bars.keys():
		var b: ProgressBar = need_bars[k]
		b.custom_minimum_size = Vector2(0.0, bar_h)

	if tech_tree_ctrl and tech_tree_ctrl.has_method("set_font_size"):
		tech_tree_ctrl.set_font_size(sz)
	var centered_modals := [
		[warehouse_win, Vector2(clampf(roundf(560.0 * sc), 520.0, 760.0), 0.0)],
		[menu_win, Vector2(clampf(roundf(640.0 * sc), 600.0, 860.0), clampf(roundf(520.0 * sc), 480.0, 680.0))],
		[arch_win, Vector2(clampf(roundf(460.0 * sc), 440.0, 660.0), 0.0)],
		[prefab_win, Vector2(clampf(roundf(420.0 * sc), 400.0, 600.0), 0.0)],
		[work_win, Vector2(clampf(roundf(580.0 * sc), 540.0, 860.0), 0.0)],
		[research_win, Vector2(clampf(roundf(780.0 * sc), 720.0, 980.0), 0.0)],
		[save_win, Vector2(clampf(roundf(760.0 * sc), 700.0, 940.0), 0.0)],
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
	_sync_research_scroll_size()
	if debug_win and not _win_has_custom(debug_win):
		var dbg_w := clampf(roundf(660.0 * sc), 600.0, 960.0)
		var dbg_h := clampf(roundf(360.0 * sc), 320.0, 520.0)
		_restore_anchors(debug_win, 0.0, 1.0, 0.0, 1.0, Control.GROW_DIRECTION_END, Control.GROW_DIRECTION_BEGIN)
		debug_win.offset_left = 6.0
		debug_win.offset_right = 6.0 + dbg_w
		debug_win.offset_bottom = -bottom_h - 6.0
		debug_win.offset_top = -bottom_h - 6.0 - dbg_h
		debug_win.custom_minimum_size = Vector2.ZERO
	if tutorial_panel and not _win_has_custom(tutorial_panel):
		_restore_anchors(tutorial_panel, 1.0, 0.5, 1.0, 0.5, Control.GROW_DIRECTION_BEGIN, Control.GROW_DIRECTION_BOTH)
		tutorial_panel.offset_right = -6.0
		tutorial_panel.offset_left = -6.0
		tutorial_panel.offset_top = 0.0
		tutorial_panel.offset_bottom = 0.0
		tutorial_panel.custom_minimum_size = Vector2(300, 0)

	_syncing_font_controls = true
	var prev_fill := _filling_settings
	_filling_settings = true
	if slider_font_size: slider_font_size.value = sz
	if spin_font_size: spin_font_size.value = sz
	# Force dynamic card/badge rebuilds so font scaling applies immediately
	mood_sources_sig = ""
	conditions_sig = ""
	insp_status_sig = ""
	insp_alert_sig = ""
	bio_chips_sig = ""
	warehouse_sig = ""
	sys_built_sig = ""
	work_built_sig = ""
	hud_dirty = true
	_filling_settings = prev_fill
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
		elif arg == "--skip-main-menu":
			skip_main_menu = true
		elif arg == "--open-build":
			open_build_on_start = true
			skip_main_menu = true
		elif arg == "--open-research":
			open_research_on_start = true
			skip_main_menu = true
		elif arg == "--open-save":
			open_save_on_start = true
			skip_main_menu = true
		elif arg == "--open-main-menu":
			open_main_menu_on_start = true
		elif arg == "--open-char-select":
			open_char_select_on_start = true
		elif arg == "--open-pause":
			open_pause_on_start = true
			skip_main_menu = true
		elif arg == "--open-quit-prompt":
			open_quit_prompt_on_start = true
			skip_main_menu = true
		elif arg.begins_with("--font-size="):
			var fs := int(arg.substr(12))
			if fs >= MIN_FONT_SIZE and fs <= MAX_FONT_SIZE:
				font_size_override = fs
		elif arg.begins_with("--content-font-size="):
			var cfs := int(arg.substr(20))
			if cfs >= MIN_CONTENT_FONT_SIZE and cfs <= MAX_CONTENT_FONT_SIZE:
				content_font_override = cfs
		elif arg.begins_with("--screenshot-delay="):
			screenshot_delay_sec = maxf(0.0, float(arg.substr(19)))
		elif arg.begins_with("--force-hour="):
			force_hour = clampf(float(arg.substr(13)), 0.0, 24.0)
		elif arg.begins_with("--force-weather="):
			var fw := arg.substr(16).strip_edges().to_lower()
			if fw in ["clear", "rain", "snow", "wind"]:
				force_weather = fw
		elif arg.begins_with("--force-precip="):
			force_precip = clampf(float(arg.substr(15)), 0.0, 1.0)
		elif arg == "--perf":
			perf_enabled = true
		elif arg == "--force-drafted":
			force_drafted = true
			skip_main_menu = true
		elif arg.begins_with("--insp-tab="):
			var it := arg.substr(11).strip_edges().to_lower()
			if it in ["status", "gear", "skills", "ai"]:
				insp_tab_override = it
				skip_main_menu = true
		elif arg.begins_with("--lang="):
			var lg := arg.substr(7).strip_edges()
			if lg in ["zh-Hant", "en"]:
				settings["language"] = lg
				_load_locale()
		elif arg.begins_with("--open-systems="):
			open_sys_mode = arg.substr(15).strip_edges().to_lower()
			skip_main_menu = true
		elif arg == "--open-warehouse":
			open_warehouse_on_start = true
			skip_main_menu = true
		elif arg.begins_with("--open-settings"):
			open_settings_tab = "video"
			if arg.begins_with("--open-settings="):
				var tab := arg.substr(16).strip_edges().to_lower()
				if tab in ["video", "audio", "controls", "gameplay"]:
					open_settings_tab = tab
			skip_main_menu = true
		elif arg.begins_with("--port="):
			var pv := int(arg.substr(7))
			if pv > 0 and pv <= 65535:
				core_port = pv
		elif arg.begins_with("--render-mode="):
			var rm := arg.substr(14).strip_edges().to_lower()
			if rm in ["2d", "2.5d"]:
				render_mode_override = rm
		elif arg.begins_with("--pitch="):
			var pg := float(arg.substr(8))
			if pg >= 45.0 and pg <= 75.0:
				pitch_override = pg

# ---- Setup Camera & Overlay ----
func _setup_camera() -> void:
	cam = Camera2D.new()
	cam.enabled = true
	cam.zoom = Vector2(1.0, 1.0)
	cam.position = Vector2(50.0 * TILE, 50.0 * TILE)
	add_child(cam)
	cam.make_current()

func _setup_daynight() -> void:
	# Global day/night colour temperature (Godot_spec.md 2.3).
	canvas_modulate = CanvasModulate.new()
	canvas_modulate.color = Color(1.0, 0.965, 0.910)
	add_child(canvas_modulate)
	# Warm local lights (lamp/heater/stove/terminal/generator/relay).
	lights_root = Node2D.new()
	lights_root.z_index = 40
	add_child(lights_root)
	var grad := Gradient.new()
	grad.offsets = PackedFloat32Array([0.0, 0.25, 0.50, 0.75, 1.0])
	grad.colors = PackedColorArray([
		Color(1, 1, 1, 1.0),
		Color(1, 1, 1, 0.68),
		Color(1, 1, 1, 0.30),
		Color(1, 1, 1, 0.08),
		Color(1, 1, 1, 0.0)])
	light_texture = GradientTexture2D.new()
	light_texture.gradient = grad
	light_texture.fill = GradientTexture2D.FILL_RADIAL
	light_texture.fill_from = Vector2(0.5, 0.5)
	light_texture.fill_to = Vector2(1.0, 0.5)
	light_texture.width = 256
	light_texture.height = 256
	# Washi paper grain + vignette above the world, below the HUD (2.1/2.3).
	var layer := CanvasLayer.new()
	layer.layer = 7
	add_child(layer)
	var rect := ColorRect.new()
	rect.set_anchors_preset(Control.PRESET_FULL_RECT)
	rect.mouse_filter = Control.MOUSE_FILTER_IGNORE
	var shader = load("res://ui/paper_vignette.gdshader")
	if shader is Shader:
		paper_mat = ShaderMaterial.new()
		paper_mat.shader = shader
		rect.material = paper_mat
	else:
		rect.color = Color(0, 0, 0, 0)
	layer.add_child(rect)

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
	return Color(1.0, 0.965, 0.910)

func _visual_hour() -> float:
	if force_hour >= 0.0:
		return force_hour
	var t_v = snap.get("time", null)
	if t_v is Dictionary:
		return float(t_v.get("hour", 12.0))
	return 12.0

# Sync the PointLight2D pool with light-emitting objects in the snapshot.
# Capped to the nearest lights to the camera; energy follows darkness with
# a gentle candle flicker (Godot_spec.md 2.3 / 8.4).
func _sync_lights() -> void:
	if not lights_root:
		return
	var wanted: Dictionary = {}
	var objs = snap.get("objects", [])
	if objs is Array:
		var cands: Array = []
		for o in objs:
			if not (o is Dictionary): continue
			var kind := int(o.get("kind", 0))
			if not LIGHT_KINDS.has(kind): continue
			var pos := Vector2(float(o.get("x", 0)) + 0.5, float(o.get("y", 0)) + 0.5) * TILE
			cands.append({"key": "%d,%d,%d" % [int(o.get("x", 0)), int(o.get("y", 0)), kind],
				"pos": pos, "kind": kind, "d": pos.distance_squared_to(cam.position)})
		cands.sort_custom(func(a: Dictionary, b: Dictionary) -> bool: return float(a["d"]) < float(b["d"]))
		for i in range(mini(cands.size(), 64)):
			wanted[str(cands[i]["key"])] = cands[i]
	for key in light_pool.keys():
		if not wanted.has(key):
			(light_pool[key] as Node).queue_free()
			light_pool.erase(key)
	for key in wanted.keys():
		if light_pool.has(key):
			continue
		var info: Dictionary = wanted[key]
		var li := PointLight2D.new()
		li.texture = light_texture
		li.color = COL_WARM_LIGHT
		li.blend_mode = Light2D.BLEND_MODE_ADD
		li.shadow_enabled = false
		li.position = info["pos"]
		var radius_px := float(LIGHT_KINDS[int(info["kind"])]) * TILE
		li.texture_scale = radius_px / 128.0
		li.set_meta("phase", float(abs(hash(key)) % 628) / 100.0)
		lights_root.add_child(li)
		light_pool[key] = li

func _update_daynight_and_lights() -> void:
	var tint := _sample_daynight_tint(_visual_hour())
	if canvas_modulate:
		canvas_modulate.color = tint
	var lum := 0.2126 * tint.r + 0.7152 * tint.g + 0.0722 * tint.b
	var darkness := clampf(1.0 - lum, 0.0, 1.0)
	var base_energy := lerpf(0.08, 0.72, darkness)
	for key in light_pool.keys():
		var li: PointLight2D = light_pool[key]
		var flicker := 1.0 + 0.07 * sin(elapsed_total * 7.0 + float(li.get_meta("phase", 0.0)))
		li.energy = base_energy * flicker

# ---- Environment particles (Godot_spec.md 2.3 / 8.4) ----
func _soft_particle_texture() -> GradientTexture2D:
	if particle_texture:
		return particle_texture
	var grad := Gradient.new()
	grad.offsets = PackedFloat32Array([0.0, 0.55, 1.0])
	grad.colors = PackedColorArray([
		Color(1, 1, 1, 1), Color(1, 1, 1, 0.45), Color(1, 1, 1, 0)])
	particle_texture = GradientTexture2D.new()
	particle_texture.gradient = grad
	particle_texture.fill = GradientTexture2D.FILL_RADIAL
	particle_texture.fill_from = Vector2(0.5, 0.5)
	particle_texture.fill_to = Vector2(1.0, 0.5)
	particle_texture.width = 64
	particle_texture.height = 64
	return particle_texture

func _make_ambient_particles(amount: int, lifetime: float, col: Color,
		vel_min: float, vel_max: float, scale_min: float, scale_max: float) -> GPUParticles2D:
	var gp := GPUParticles2D.new()
	gp.amount = amount
	gp.lifetime = lifetime
	gp.preprocess = lifetime
	gp.local_coords = false
	gp.texture = _soft_particle_texture()
	gp.z_index = 35
	var mat := ParticleProcessMaterial.new()
	mat.emission_shape = ParticleProcessMaterial.EMISSION_SHAPE_BOX
	mat.emission_box_extents = Vector3(520, 340, 1)
	mat.direction = Vector3(1, 0.25, 0)
	mat.spread = 70.0
	mat.gravity = Vector3.ZERO
	mat.initial_velocity_min = vel_min
	mat.initial_velocity_max = vel_max
	mat.damping_min = 2.0
	mat.damping_max = 6.0
	mat.scale_min = scale_min
	mat.scale_max = scale_max
	mat.color = col
	gp.process_material = mat
	add_child(gp)
	return gp

func _setup_particles() -> void:
	# Daytime floating dust/pollen; night fireflies (amount_ratio by hour).
	dust_particles = _make_ambient_particles(90, 8.0,
		Color(1.0, 0.94, 0.78, 0.30), 4.0, 13.0, 0.035, 0.09)
	firefly_particles = _make_ambient_particles(46, 6.0,
		Color(0.78, 1.0, 0.52, 0.85), 5.0, 16.0, 0.05, 0.11)
	var ramp := Gradient.new()
	ramp.offsets = PackedFloat32Array([0.0, 0.35, 0.65, 1.0])
	ramp.colors = PackedColorArray([
		Color(0.78, 1.0, 0.52, 0.0), Color(0.78, 1.0, 0.52, 0.9),
		Color(0.95, 1.0, 0.62, 0.25), Color(0.78, 1.0, 0.52, 0.0)])
	var ramp_tex := GradientTexture1D.new()
	ramp_tex.gradient = ramp
	(firefly_particles.process_material as ParticleProcessMaterial).color_ramp = ramp_tex
	smoke_root = Node2D.new()
	smoke_root.z_index = 36
	add_child(smoke_root)
	rain_particles = _make_rain_particles()
	snow_particles = _make_snow_particles()

# ---- Weather (core contract: snapshot.weather; graceful fallback) ----
# {kind:"clear"|"rain"|"snow"|"wind", temperature_c, precipitation:0..1,
#  wind_speed}. Missing fields fall back to clear/mild. --force-weather is a
# client-only display override for verification screenshots.
func _weather() -> Dictionary:
	var w: Dictionary = {}
	var raw = snap.get("weather", null)
	if raw is Dictionary:
		w = (raw as Dictionary).duplicate()
	var kind := str(w.get("kind", "clear")).to_lower()
	if kind not in ["clear", "rain", "snow", "wind"]:
		kind = "clear"
	var precip := clampf(float(w.get("precipitation", 0.0)), 0.0, 1.0)
	if (kind == "rain" or kind == "snow") and precip <= 0.0:
		precip = 0.6
	var temp := float(w.get("temperature_c", 20.0))
	var wind := float(w.get("wind_speed", 0.0))
	if force_weather != "":
		kind = force_weather
		precip = force_precip if force_precip >= 0.0 else \
			(0.75 if kind in ["rain", "snow"] else 0.0)
		if not w.has("temperature_c"):
			temp = {"clear": 22.0, "rain": 14.0, "snow": -2.0,
				"wind": 18.0}[kind]
		if wind <= 0.0:
			wind = 8.0 if kind == "wind" else 3.0
	return {"kind": kind, "precipitation": precip,
		"temperature_c": temp, "wind_speed": wind,
		"has_data": raw is Dictionary or force_weather != ""}

func _weather_label() -> String:
	var w := _weather()
	if not bool(w["has_data"]):
		# Older core: no weather block, but outdoor_temp may exist.
		if snap.has("outdoor_temp"):
			return tr_key("ui.s0000") % float(snap.get("outdoor_temp", 0.0))
		return tr_key("ui.s0001")
	return "%s %s %.0f°C" % [str(WEATHER_ICONS.get(w["kind"], "◎")),
		I18n.weather_name(str(w["kind"])), float(w["temperature_c"])]

func _streak_texture() -> ImageTexture:
	# Vertical rain streak: bright core fading at both ends.
	var img := Image.create(6, 36, false, Image.FORMAT_RGBA8)
	for y in range(36):
		var a := sin(PI * float(y) / 35.0)
		for x in range(6):
			var core := 1.0 - absf(float(x) - 2.5) / 2.5
			img.set_pixel(x, y, Color(0.722, 0.784, 0.863, a * core * 0.26))
	return ImageTexture.create_from_image(img)

func _make_rain_particles() -> GPUParticles2D:
	var gp := GPUParticles2D.new()
	gp.amount = 420
	gp.lifetime = 0.85
	gp.preprocess = 0.85
	gp.local_coords = false
	gp.texture = _streak_texture()
	gp.z_index = 38
	gp.visible = false
	var mat := ParticleProcessMaterial.new()
	mat.emission_shape = ParticleProcessMaterial.EMISSION_SHAPE_BOX
	mat.emission_box_extents = Vector3(700, 460, 1)
	mat.direction = Vector3(0.12, 1, 0)
	mat.spread = 4.0
	mat.gravity = Vector3(0, 260, 0)
	mat.initial_velocity_min = 560.0
	mat.initial_velocity_max = 760.0
	mat.scale_min = 0.75
	mat.scale_max = 1.25
	mat.color = Color(0.82, 0.90, 1.0, 0.55)
	gp.process_material = mat
	add_child(gp)
	return gp

func _make_snow_particles() -> GPUParticles2D:
	var gp := GPUParticles2D.new()
	gp.amount = 650
	gp.lifetime = 7.0
	gp.preprocess = 7.0
	gp.local_coords = false
	gp.texture = _soft_particle_texture()
	gp.z_index = 38
	gp.visible = false
	var mat := ParticleProcessMaterial.new()
	mat.emission_shape = ParticleProcessMaterial.EMISSION_SHAPE_BOX
	mat.emission_box_extents = Vector3(700, 460, 1)
	mat.direction = Vector3(0.15, 1, 0)
	mat.spread = 26.0
	mat.gravity = Vector3(0, 14, 0)
	mat.initial_velocity_min = 22.0
	mat.initial_velocity_max = 48.0
	mat.damping_min = 1.0
	mat.damping_max = 3.0
	mat.scale_min = 0.05
	mat.scale_max = 0.13
	mat.color = Color(1.0, 1.0, 1.0, 0.9)
	mat.turbulence_enabled = true
	mat.turbulence_noise_strength = 9.0
	mat.turbulence_noise_scale = 2.2
	gp.process_material = mat
	add_child(gp)
	return gp

func _update_particles() -> void:
	if not cam:
		return
	var hour := _visual_hour()
	var daylight := clampf(sin((hour - 6.0) / 12.0 * PI), 0.0, 1.0) \
		if hour >= 6.0 and hour <= 18.0 else 0.0
	var vp := get_viewport_rect().size / maxf(cam.zoom.x, 0.01)
	for gp in [dust_particles, firefly_particles]:
		if gp:
			gp.position = cam.position
			var mat := gp.process_material as ParticleProcessMaterial
			if mat:
				mat.emission_box_extents = Vector3(vp.x * 0.55, vp.y * 0.55, 1)
	if dust_particles:
		dust_particles.amount_ratio = clampf(daylight * 1.15, 0.06, 1.0)
	if firefly_particles:
		firefly_particles.amount_ratio = clampf((1.0 - daylight) * 1.2, 0.0, 1.0)
		firefly_particles.visible = daylight < 0.82
	if _is_25d() and cam.zoom.x < 0.65:
		if dust_particles: dust_particles.visible = false
		if firefly_particles: firefly_particles.visible = false
	elif dust_particles:
		dust_particles.visible = true
	# Weather precipitation (spec 2.3): density from precipitation, slant
	# and drift from wind_speed with a slow gust.
	var density := clampf(float(settings.get("particle_density", 1.0)), 0.0, 1.0)
	if dust_particles:
		dust_particles.amount_ratio *= density
	if firefly_particles:
		firefly_particles.amount_ratio *= density
	for sk in smoke_pool.keys():
		var sgp: GPUParticles2D = smoke_pool[sk]
		if is_instance_valid(sgp):
			sgp.visible = density > 0.01
			sgp.amount_ratio = density
	var wth := _weather()
	var wkind := str(wth["kind"])
	var precip := float(wth["precipitation"])
	var gust := 1.0 + 0.35 * sin(elapsed_total * 0.6)
	var wind_x := float(wth["wind_speed"]) * gust
	for gp in [rain_particles, snow_particles]:
		if gp:
			gp.position = cam.position + Vector2(0, -vp.y * 0.18)
			var m := gp.process_material as ParticleProcessMaterial
			if m:
				m.emission_box_extents = Vector3(vp.x * 0.62, vp.y * 0.62, 1)
	if rain_particles:
		rain_particles.visible = wkind == "rain" and precip > 0.02
		rain_particles.amount_ratio = clampf(precip, 0.0, 1.0) * density
		var rm := rain_particles.process_material as ParticleProcessMaterial
		if rm:
			rm.direction = Vector3(clampf(wind_x * 0.045, -0.55, 0.55), 1, 0)
	if snow_particles:
		snow_particles.visible = wkind == "snow" and precip > 0.02
		snow_particles.amount_ratio = clampf(precip, 0.0, 1.0) * density
		var sm := snow_particles.process_material as ParticleProcessMaterial
		if sm:
			sm.direction = Vector3(clampf(wind_x * 0.10, -0.9, 0.9), 1, 0)
			sm.gravity = Vector3(wind_x * 1.6, 14, 0)
	if dust_particles and wkind == "wind":
		var dm := dust_particles.process_material as ParticleProcessMaterial
		if dm:
			dm.direction = Vector3(1, 0.12, 0)
			dust_particles.amount_ratio = maxf(dust_particles.amount_ratio,
				0.85 * density)

# Workshop smoke: one small emitter per stove/heater/generator, pooled
# and capped to the nearest sources (like the warm-light pool).
func _sync_smoke() -> void:
	if not smoke_root:
		return
	var wanted: Dictionary = {}
	var objs = snap.get("objects", [])
	if objs is Array:
		var cands: Array = []
		for o in objs:
			if not (o is Dictionary):
				continue
			var kind := int(o.get("kind", 0))
			if kind not in [12, 15, 22]:
				continue
			if kind == 22 and not bool(o.get("powered", true)):
				continue
			var pos := Vector2(float(o.get("x", 0)) + 0.62,
				float(o.get("y", 0)) + 0.18) * TILE
			cands.append({"key": "%d,%d,%d" % [int(o.get("x", 0)),
				int(o.get("y", 0)), kind], "pos": pos,
				"d": pos.distance_squared_to(cam.position)})
		cands.sort_custom(func(a: Dictionary, b: Dictionary) -> bool:
			return float(a["d"]) < float(b["d"]))
		for i in range(mini(cands.size(), 24)):
			wanted[str(cands[i]["key"])] = cands[i]
	for key in smoke_pool.keys():
		if not wanted.has(key):
			(smoke_pool[key] as Node).queue_free()
			smoke_pool.erase(key)
	for key in wanted.keys():
		if smoke_pool.has(key):
			continue
		var gp := GPUParticles2D.new()
		gp.amount = 16
		gp.lifetime = 2.4
		gp.preprocess = 2.4
		gp.local_coords = false
		gp.texture = _soft_particle_texture()
		gp.position = wanted[key]["pos"]
		var mat := ParticleProcessMaterial.new()
		mat.emission_shape = ParticleProcessMaterial.EMISSION_SHAPE_SPHERE
		mat.emission_sphere_radius = 2.5
		mat.direction = Vector3(0.22, -1, 0)
		mat.spread = 14.0
		mat.gravity = Vector3(2.0, -9.0, 0)
		mat.initial_velocity_min = 13.0
		mat.initial_velocity_max = 21.0
		mat.damping_min = 1.0
		mat.damping_max = 3.0
		mat.scale_min = 0.10
		mat.scale_max = 0.22
		var ramp := Gradient.new()
		ramp.offsets = PackedFloat32Array([0.0, 0.4, 1.0])
		ramp.colors = PackedColorArray([
			Color(0.92, 0.90, 0.86, 0.34), Color(0.88, 0.86, 0.82, 0.20),
			Color(0.85, 0.84, 0.82, 0.0)])
		var ramp_tex := GradientTexture1D.new()
		ramp_tex.gradient = ramp
		mat.color_ramp = ramp_tex
		gp.process_material = mat
		var d := clampf(float(settings.get("particle_density", 1.0)), 0.0, 1.0)
		gp.visible = d > 0.01
		gp.amount_ratio = d
		smoke_root.add_child(gp)
		smoke_pool[key] = gp

# ---- Pawn sprites (decoded from web CHARSPRITES into client/assets) ----
# NOTE: PNGs are binary; the GitHub connector cannot push them, so they
# must be committed from Hu's PC. Missing files fall back to circles.
func _load_pawn_sprites() -> void:
	# 12 frames per character (idle/blink/walk1/walk2/work/carry/sleep/
	# happy/angry/sad/talk/tired); Old Mao has 8, missing frames fall
	# back via FRAME_FALLBACK. Legacy charN.png = idle.
	for i in range(8):
		var frames := {}
		for fname in FRAME_NAMES:
			var fpath := "res://assets/char%d_%s.png" % [i, fname]
			if ResourceLoader.exists(fpath):
				var ftex = load(fpath)
				if ftex is Texture2D:
					frames[fname] = ftex
		pawn_frames[i] = frames
		if frames.has("idle"):
			pawn_textures[i] = frames["idle"]
			continue
		var path := "res://assets/char%d.png" % i
		if ResourceLoader.exists(path):
			var tex = load(path)
			if tex is Texture2D:
				pawn_textures[i] = tex

# ---- Animal sprites (2026-12-29): 6 species x idle/walk1/walk2/
# eat/sleep in client/assets/animal_<species>_<frame>.png; wolf
# frames serve hostile wolves. Missing PNGs (not yet committed by
# Hu) fall back to the shape drawing. ----
func _load_appearance_sprites() -> void:
	# T-ART-10 base humanoid + dressing layers; PNGs pending Hu
	# manual upload fall back to preset frames when absent.
	var dir := DirAccess.open("res://assets")
	if dir == null:
		return
	for fname in dir.get_files():
		if fname.begins_with("app_") and fname.ends_with(".png"):
			var tex = load("res://assets/" + fname)
			if tex is Texture2D:
				app_textures[fname.trim_prefix("app_").trim_suffix(".png")] = tex

func _app_style(v: String) -> String:
	# core defs are richer than sprite set; alias to nearest layer
	return str({"buzz":"short","messy":"short","bob":"long","braid":"ponytail","coat":"jacket","poncho":"robe","workwear":"tunic","uniform":"jacket","beanie":"cap","headscarf":"hood","headband":"cap","wide_brim":"cap","helmet":"goggles"}.get(v, v))

func _app_tex(key: String) -> Texture2D:
	return app_textures.get(key, null)

func _draw_appearance_layers(p: Dictionary, c: Vector2, frame_name: String, away: bool, alive: bool) -> bool:
	var a = p.get("appearance", null)
	if not (a is Dictionary) or not bool(a.get("custom", false)):
		return false
	var d := "front"
	var pose := frame_name
	if frame_name.ends_with("_side"):
		d = "side"
		pose = frame_name.trim_suffix("_side")
	elif frame_name == "work_back":
		d = "back"
		pose = "work"
	if pose not in ["idle", "walk1", "walk2", "work", "carry", "talk"]:
		pose = "idle"
	var body := _app_tex("body_base_%s_%s" % [d, pose])
	if body == null:
		body = _app_tex("body_base_%s_idle" % d)
	if body == null:
		return false
	var h_px := TILE * 1.5
	var w_px := h_px * 120.0 / 160.0
	var base_y := c.y + TILE * 0.42
	var rect := Rect2(c.x - w_px * 0.5, base_y - h_px, w_px, h_px)
	var facing := float(pawn_facing.get(int(p.get("id", -1)), 1.0))
	if facing < 0.0:
		rect = Rect2(rect.end.x, rect.position.y, -rect.size.x, rect.size.y)
	var alpha := 0.32 if away else (1.0 if alive else 0.9)
	var tint := func(hex: String) -> Color:
		var col := Color.html(hex) if hex != "" else Color.WHITE
		col.a = alpha
		return col
	draw_texture_rect(body, rect, false, tint.call(str(a.get("skin_hex", ""))))
	var cloth := _app_tex("clothing_%s_%s_%s" % [_app_style(str(a.get("clothing_style", "tunic"))), d, pose])
	if cloth == null:
		cloth = _app_tex("clothing_%s_%s_idle" % [_app_style(str(a.get("clothing_style", "tunic"))), d])
	if cloth != null and str(p.get("clothing", "")) != "":
		draw_texture_rect(cloth, rect, false, tint.call(str(a.get("clothing_hex", ""))))
	var hair := _app_tex("hair_%s_%s_%s" % [_app_style(str(a.get("hair", "short"))), d, pose])
	if hair == null:
		hair = _app_tex("hair_%s_%s_idle" % [_app_style(str(a.get("hair", "short"))), d])
	if hair != null:
		draw_texture_rect(hair, rect, false, tint.call(str(a.get("hair_hex", ""))))
	var hat_id := _app_style(str(a.get("hat", "none")))
	if hat_id != "none" and hat_id != "":
		var hat := _app_tex("hat_%s_%s_%s" % [hat_id, d, pose])
		if hat == null:
			hat = _app_tex("hat_%s_%s_idle" % [hat_id, d])
		if hat != null:
			draw_texture_rect(hat, rect, false, Color(1, 1, 1, alpha))
	var weapon := str(p.get("weapon", ""))
	if weapon != "" and weapon != "<null>":
		var hd := "side" if d == "back" else d
		var held := _app_tex("held_%s_%s_%s" % [weapon, hd, pose])
		if held == null:
			held = _app_tex("held_%s_%s_idle" % [weapon, hd])
		if held != null:
			draw_texture_rect(held, rect, false, Color(1, 1, 1, alpha))
	return true

func _load_animal_sprites() -> void:
	for sp in ANIMAL_SPECIES:
		var frames := {}
		for fname in ANIMAL_FRAME_NAMES:
			var fpath := "res://assets/animal_%s_%s.png" % [sp, fname]
			if ResourceLoader.exists(fpath):
				var ftex = load(fpath)
				if ftex is Texture2D:
					frames[fname] = ftex
		animal_frames[sp] = frames

func _load_world_sprites() -> void:
	for k in ["pine", "cedar", "oak", "birch", "dead", "berry", "bamboo"]:
		var fpath := "res://assets/tree_%s.png" % k
		if ResourceLoader.exists(fpath):
			var tex = load(fpath)
			if tex is Texture2D:
				tree_textures[k] = tex
	for k in ["iron", "copper", "gold", "coal", "scrap", "wreck", "parts", "stone"]:
		var fpath := "res://assets/res_%s.png" % k
		if ResourceLoader.exists(fpath):
			var tex = load(fpath)
			if tex is Texture2D:
				res_textures[k] = tex
	for k in ITEM_SPRITE_IDS:
		var fpath := "res://assets/item_%s.png" % k
		if ResourceLoader.exists(fpath):
			var tex = load(fpath)
			if tex is Texture2D:
				item_textures[k] = tex
	for ok_k in OBJ_SPRITE_MAP.keys():
		var oname: String = str(OBJ_SPRITE_MAP[ok_k])
		var opath := "res://assets/obj_%s.png" % oname
		if ResourceLoader.exists(opath):
			var otex = load(opath)
			if otex is Texture2D:
				obj_textures[int(ok_k)] = otex
				obj_textures_by_name[oname] = otex
	if ResourceLoader.exists("res://assets/hostile_raider.png"):
		var htex = load("res://assets/hostile_raider.png")
		if htex is Texture2D:
			hostile_raider_tex = htex
	if ResourceLoader.exists("res://assets/obj_caravan.png"):
		var ctex_car = load("res://assets/obj_caravan.png")
		if ctex_car is Texture2D:
			caravan_tex = ctex_car
	for sp in ["potato", "rice", "herb"]:
		for st in range(4):
			var cpath := "res://assets/crop_%s_%d.png" % [sp, st]
			if ResourceLoader.exists(cpath):
				var ctex = load(cpath)
				if ctex is Texture2D:
					crop_textures["%s_%d" % [sp, st]] = ctex
					continue
			var cimg := NuwaAtlasBuilder.make_crop_image(sp, st)
			crop_textures["%s_%d" % [sp, st]] = ImageTexture.create_from_image(cimg)
	if not item_textures.has("sleeping_bag"):
		item_textures["sleeping_bag"] = ImageTexture.create_from_image(NuwaAtlasBuilder.make_sleeping_bag_item_image())

func _crop_stage(growth: float) -> int:
	if growth < 0.25: return 0
	if growth < 0.55: return 1
	if growth < 0.90: return 2
	return 3

func _item_slot_layout(idx_in_cell: int, count_in_cell: int) -> Dictionary:
	if count_in_cell <= 1:
		return {"off": Vector2.ZERO, "scale": 1.0}
	if count_in_cell == 2:
		var offs2 := [Vector2(-0.22, -0.04), Vector2(0.22, 0.06)]
		return {"off": offs2[idx_in_cell % 2], "scale": 0.78}
	if count_in_cell <= 4:
		var offs4 := [
			Vector2(-0.21, -0.16), Vector2(0.21, -0.16),
			Vector2(-0.21, 0.18), Vector2(0.21, 0.18),
		]
		return {"off": offs4[idx_in_cell % 4], "scale": 0.68}
	var offs9 := [
		Vector2(-0.26, -0.20), Vector2(0.0, -0.20), Vector2(0.26, -0.20),
		Vector2(-0.26, 0.0), Vector2(0.0, 0.0), Vector2(0.26, 0.0),
		Vector2(-0.26, 0.20), Vector2(0.0, 0.20), Vector2(0.26, 0.20),
	]
	return {"off": offs9[idx_in_cell % 9], "scale": 0.54}

func _group_items_by_cell(items: Array) -> Dictionary:
	var grouped: Dictionary = {}
	for it in items:
		if not (it is Dictionary):
			continue
		var cell := Vector2i(int(it.get("x", 0)), int(it.get("y", 0)))
		if not grouped.has(cell):
			grouped[cell] = []
		(grouped[cell] as Array).append(it)
	for ck in grouped.keys():
		(grouped[ck] as Array).sort_custom(func(a: Dictionary, b: Dictionary) -> bool:
			var ia := int(a.get("id", 0))
			var ib := int(b.get("id", 0))
			if ia != ib:
				return ia < ib
			return str(a.get("item", "")) < str(b.get("item", "")))
	return grouped

func _animal_frame_name(a: Dictionary, moving: bool) -> String:
	var aid := int(a.get("id", 0))
	if moving:
		return "walk1" if fmod(elapsed_total / 0.24 + float(aid), 2.0) < 1.0 else "walk2"
	var night := false
	var t_v = snap.get("time", null)
	if t_v is Dictionary:
		night = str(t_v.get("phase", "")) == "night"
	var cyc := fmod(elapsed_total + float(aid) * 1.37, 12.0)
	if night and cyc < 8.5:
		return "sleep"
	if float(a.get("hunger", 80.0)) < 35.0:
		return "eat"
	if cyc > 9.5:
		return "eat"
	return "idle"

# Visual interpolation + facing for animals/hostiles: snapshot
# positions are integer tiles; lerp toward them and remember the
# last movement time so walk frames play while travelling.
func _animal_visual_state(key: String, tx: float, ty: float) -> Dictionary:
	var v: Dictionary = animal_visual.get(key, {})
	if v.is_empty():
		v = {"pos": Vector2(tx, ty), "face": 1.0, "last_move": -10.0}
	var pos: Vector2 = v["pos"]
	var target := Vector2(tx, ty)
	var d := target - pos
	if absf(d.x) > 0.02:
		v["face"] = -1.0 if d.x < 0.0 else 1.0
	if d.length() > 0.03:
		v["last_move"] = elapsed_total
	pos = pos.lerp(target, 0.38)
	if pos.distance_to(target) < 0.02:
		pos = target
	v["pos"] = pos
	animal_visual[key] = v
	return v

func _wind_amt() -> float:
	var w = snap.get("weather", null)
	var ws := 2.0
	if w is Dictionary:
		ws = float(w.get("wind_speed", 2.0))
	return clampf(0.35 + ws / 8.0, 0.35, 1.6)

# Layered flame tongues + rising embers (fire / stove / heater).
func _draw_flames(cx: float, cy: float, seed: float, sc: float) -> void:
	for i in range(3):
		var fl := 0.78 + 0.3 * sin(elapsed_total * 11.0 + seed * 7.0 + float(i) * 2.1) \
			+ 0.12 * sin(elapsed_total * 27.0 + float(i) * 4.3)
		var fw := TILE * (0.34 - float(i) * 0.09) * sc
		var fh := TILE * (0.62 - float(i) * 0.15) * fl * sc
		var ox := (float(i) - 1.0) * TILE * 0.13 * sc \
			+ sin(elapsed_total * 8.0 + seed + float(i)) * TILE * 0.03
		var col: Color = [Color(0.91, 0.36, 0.13, 0.88),
			Color(0.96, 0.59, 0.17, 0.92),
			Color(1.0, 0.84, 0.36, 0.96)][i]
		var pts := PackedVector2Array()
		for k in range(9):
			var t := float(k) / 8.0
			var ang := PI + t * PI
			pts.append(Vector2(cx + ox + cos(ang) * fw * 0.5,
				cy - sin(t * PI) * fh * (0.55 + 0.45 * sin(t * PI))))
		draw_colored_polygon(pts, col)
	for i in range(6):
		var ph := fmod(elapsed_total / 1.1 + seed + float(i) / 6.0, 1.0)
		draw_circle(Vector2(cx + sin(ph * 9.0 + float(i) * 2.4 + seed) * TILE * 0.24,
			cy - ph * TILE * 0.95 * sc),
			maxf(1.0, TILE * 0.035 * (1.0 - ph)),
			Color(1.0, 0.72, 0.24, 0.9 * (1.0 - ph)))

# Rising smoke puffs (burning objects; stove/heater/generator also
# have pooled GPUParticles2D smoke via _sync_smoke).
func _draw_smoke_puffs(cx: float, cy: float, seed: float, sc: float,
		dark: bool) -> void:
	for i in range(5):
		var ph := fmod(elapsed_total / 2.6 + seed + float(i) / 5.0, 1.0)
		var px := cx + sin(ph * 5.0 + seed * 9.0) * TILE * 0.12 \
			+ ph * TILE * 0.35 * _wind_amt()
		var py := cy - ph * TILE * 1.15 * sc
		var col: Color = Color(0.27, 0.26, 0.24, 0.34 * (1.0 - ph)) if dark \
			else Color(0.91, 0.89, 0.86, 0.30 * (1.0 - ph))
		draw_circle(Vector2(px, py), TILE * (0.09 + ph * 0.24) * sc, col)

func _station_active(ox: int, oy: int) -> bool:
	var jobs := ["core:bill", "core:research", "core:build_blueprint",
		"example.survival_workshop:purify_water",
		"example.survival_workshop:preserve_food",
		"example.survival_workshop:repair_machine"]
	for p in snap.get("pawns", []):
		if not (p is Dictionary):
			continue
		if str(p.get("job", "")) not in jobs:
			continue
		var jt = p.get("job_target", null)
		if jt is Dictionary and absi(int(jt.get("x", -99)) - ox) <= 1 \
				and absi(int(jt.get("y", -99)) - oy) <= 1:
			return true
		if absi(int(p.get("x", -99)) - ox) <= 1 \
				and absi(int(p.get("y", -99)) - oy) <= 1:
			return true
	return false

func _draw_sparks(cx: float, cy: float, seed: float) -> void:
	for i in range(5):
		var ph := fmod(elapsed_total / 0.42 + seed + float(i) / 5.0, 1.0)
		var ang := -2.4 + float(i) * 0.55 + sin(seed * 9.0 + float(i)) * 0.3
		var r0 := TILE * 0.06
		var r1 := TILE * (0.1 + ph * 0.3)
		draw_line(Vector2(cx, cy) + Vector2(cos(ang), sin(ang)) * r0,
			Vector2(cx, cy) + Vector2(cos(ang), sin(ang)) * r1 \
			+ Vector2(0, TILE * 0.1 * ph),
			Color(1.0, 0.77, 0.31, 1.0 - ph), 1.4)

# T-ART-09: dominant horizontal axis -> side profile (mirrored left).
func _pawn_dir_kind(dir: Vector2) -> String:
	if dir == Vector2.ZERO:
		return "front"
	if absf(dir.x) > absf(dir.y) * 1.2:
		return "left" if dir.x < 0.0 else "right"
	return "back" if dir.y < 0.0 else "front"

func _pawn_look_dir(p: Dictionary) -> Vector2:
	# Social: face the conversation partner so talkers face each
	# other instead of both facing the player (Hu 2027-01-02).
	var lid := -1
	var speech = p.get("speech", null)
	if speech is Dictionary and speech.get("listener_id", null) != null:
		lid = int(speech.get("listener_id"))
	if lid < 0:
		var focus = p.get("social_focus", null)
		if focus is Dictionary and focus.get("id", null) != null:
			lid = int(focus.get("id"))
	if lid >= 0:
		for q in snap.get("pawns", []):
			if q is Dictionary and int(q.get("id", -2)) == lid:
				return Vector2(float(q.get("x", 0)) - float(p.get("x", 0)),
					float(q.get("y", 0)) - float(p.get("y", 0)))
	# Listener faces the speaker too.
	for q in snap.get("pawns", []):
		if q is Dictionary:
			var qs = q.get("speech", null)
			if qs is Dictionary and qs.get("listener_id", null) != null \
					and int(qs.get("listener_id")) == int(p.get("id", -2)):
				return Vector2(float(q.get("x", 0)) - float(p.get("x", 0)),
					float(q.get("y", 0)) - float(p.get("y", 0)))
	return Vector2.ZERO

func _pawn_frame_name(p: Dictionary, job_raw: String, moving: bool) -> String:
	var pid := int(p.get("id", -1))
	var jt = p.get("job_target", null)
	var arrived := true
	if jt is Dictionary:
		arrived = Vector2(float(p.get("x", 0)), float(p.get("y", 0))).distance_to(
			Vector2(float(jt.get("x", 0)), float(jt.get("y", 0)))) <= 1.6
	var health = p.get("health", null)
	if health is Dictionary and bool(health.get("downed", false)):
		return "downed"
	if job_raw == "core:sleep" and arrived and not moving:
		return "sleep"
	if arrived and not moving and job_raw in ["core:eat", "core:drink_water"]:
		return "eat"
	if not moving and (job_raw == "core:attack" or job_raw.contains("shoot")):
		return "attack"
	var dir: Vector2 = pawn_dir.get(pid, Vector2.ZERO)
	var dk := _pawn_dir_kind(dir)
	var carrying = p.get("carrying", null)
	if (carrying != null and str(carrying) != "") or job_raw in ["core:haul", "core:deliver", "core:move_object"]:
		return "carry_side" if moving and dk in ["left", "right"] else "carry"
	if moving:
		var step := "1" if fmod(elapsed_total / 0.26 + float(pid), 2.0) < 1.0 else "2"
		return "walk_side" + step if dk in ["left", "right"] else "walk" + step
	if arrived and job_raw in STATION_JOBS:
		if jt is Dictionary:
			var fx: float = float(jt.get("x", 0)) - float(p.get("x", 0))
			var fy: float = float(jt.get("y", 0)) - float(p.get("y", 0))
			if absf(fx) > absf(fy) * 1.2:
				pawn_facing[pid] = 1.0 if fx > 0.0 else -1.0
				return "work_side"
			return "work" if fy > 0.0 else "work_back"
		return "work_back"
	if arrived and job_raw in ["core:chop", "core:mine", "core:build_blueprint", "core:build_wall", "core:sow", "core:harvest", "core:tame", "core:hunt", "core:slaughter", "core:treat", "core:demolish", "core:fetch_water"]:
		if jt is Dictionary and absf(float(jt.get("x", 0)) - float(p.get("x", 0))) > absf(float(jt.get("y", 0)) - float(p.get("y", 0))) * 1.2:
			pawn_facing[pid] = 1.0 if float(jt.get("x", 0)) > float(p.get("x", 0)) else -1.0
			return "work_side"
		return "work"
	var speech = p.get("speech", null)
	if job_raw == "core:socialize" or (speech is Dictionary and str(speech.get("text", "")) != ""):
		var look := _pawn_look_dir(p)
		var lk := _pawn_dir_kind(look if look != Vector2.ZERO else dir)
		if look != Vector2.ZERO and absf(look.x) > 0.05:
			pawn_facing[pid] = 1.0 if look.x > 0.0 else -1.0
		return "talk_side" if lk in ["left", "right"] else "talk"
	if float(p.get("defiance", 0.0)) > 40.0:
		return "angry"
	if float(p.get("sleep", 100.0)) < 22.0:
		return "tired"
	if float(p.get("mood", 60.0)) < 28.0:
		return "sad"
	if job_raw.contains("relax"):
		return "sit"
	if float(p.get("mood", 60.0)) > 78.0:
		return "happy"
	var look2 := _pawn_look_dir(p)
	if look2 != Vector2.ZERO and _pawn_dir_kind(look2) in ["left", "right"]:
		pawn_facing[pid] = 1.0 if look2.x > 0.0 else -1.0
		return "idle_side"
	if dk in ["left", "right"]:
		return "idle_side"
	# Blink: closed-eye frame ~140ms every ~3.4s, per-pawn phase.
	if fmod(elapsed_total + float(pid) * 0.977, 3.4) < 0.14:
		return "blink"
	return "idle"

func _jump_camera_to(tile_x: float, tile_y: float) -> void:
	# Alert click: smooth lerp to the event (Godot_spec.md 5.3).
	follow_selected = false
	if cam_tween and cam_tween.is_valid():
		cam_tween.kill()
	var target := Vector2(tile_x + 0.5, tile_y + 0.5) * TILE
	cam_tween = create_tween()
	cam_tween.tween_property(cam, "position", target, 0.55) \
		.set_trans(Tween.TRANS_CUBIC).set_ease(Tween.EASE_OUT)
	cam_tween.tween_callback(func() -> void:
		queue_redraw()
		hud_dirty = true)

# ---- Style helpers ----
func _make_panel_style(bg: Color, border: Color = COL_WOOD, pad: int = 7) -> StyleBoxFlat:
	# Honogurashi container (Godot_spec.md section 4): rounded 10px, deep-wood
	# 2px border, soft shadow, >=12px content margin on windows/capsules.
	var sb := StyleBoxFlat.new()
	sb.bg_color = bg
	sb.border_color = border
	sb.set_border_width_all(2)
	sb.set_corner_radius_all(10)
	sb.shadow_color = Color(0.1, 0.08, 0.05, 0.25)
	sb.shadow_size = 8
	sb.shadow_offset = Vector2(0, 3)
	sb.anti_aliasing = true
	if pad >= 6:
		sb.content_margin_left = 12
		sb.content_margin_right = 12
		sb.content_margin_top = 12
		sb.content_margin_bottom = 12
	elif pad >= 4:
		sb.content_margin_left = 12
		sb.content_margin_right = 12
		sb.content_margin_top = 8
		sb.content_margin_bottom = 8
	else:
		sb.content_margin_left = 7
		sb.content_margin_right = 7
		sb.content_margin_top = 5
		sb.content_margin_bottom = 5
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
	bg.bg_color = Color(0.180, 0.161, 0.141, 0.30)
	bg.set_corner_radius_all(5)
	var fg := StyleBoxFlat.new()
	fg.bg_color = fill_color
	fg.set_corner_radius_all(5)
	bar.add_theme_stylebox_override("background", bg)
	bar.add_theme_stylebox_override("fill", fg)
	return bar

const ALERT_IGNORED_KINDS := [
	"order_cancelled", "blueprint_cancelled", "move_ordered",
	"remote_order_placed", "remote_order_cancelled", "job_cancelled",
	"drafted", "undrafted", "designation_added",
]

var _lock_icon_tex: Texture2D

func _get_lock_icon() -> Texture2D:
	if _lock_icon_tex != null:
		return _lock_icon_tex
	var img := Image.create(16, 16, false, Image.FORMAT_RGBA8)
	img.fill(Color(0, 0, 0, 0))
	var wood := Color(0.353, 0.290, 0.227, 1.0)
	var paper := Color(0.953, 0.925, 0.882, 1.0)
	# Shackle arch
	for x in range(5, 11):
		img.set_pixel(x, 2, wood)
		img.set_pixel(x, 3, wood)
	for y in range(3, 7):
		img.set_pixel(4, y, wood)
		img.set_pixel(5, y, wood)
		img.set_pixel(10, y, wood)
		img.set_pixel(11, y, wood)
	# Lock body (rounded corners)
	for y in range(7, 14):
		for x in range(3, 13):
			if (y == 7 or y == 13) and (x == 3 or x == 12):
				continue
			img.set_pixel(x, y, wood)
	# Keyhole dot
	img.set_pixel(7, 10, paper)
	img.set_pixel(8, 10, paper)
	img.set_pixel(7, 11, paper)
	img.set_pixel(8, 11, paper)
	_lock_icon_tex = ImageTexture.create_from_image(img)
	return _lock_icon_tex

func _make_insp_card(bg: Color = Color(0.937, 0.902, 0.847, 0.96),
		border: Color = Color(0.835, 0.784, 0.710, 0.95),
		pad_x: int = 8, pad_y: int = 6) -> PanelContainer:
	var pc := PanelContainer.new()
	var sb := StyleBoxFlat.new()
	sb.bg_color = bg
	sb.border_color = border
	sb.set_border_width_all(1)
	sb.set_corner_radius_all(6)
	sb.content_margin_left = pad_x
	sb.content_margin_right = pad_x
	sb.content_margin_top = pad_y
	sb.content_margin_bottom = pad_y
	pc.add_theme_stylebox_override("panel", sb)
	pc.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	return pc

func _mood_source_label(key: String) -> String:
	return I18n.mood_source_name(key)

func _set_bar_fill(bar: ProgressBar, col: Color, radius: int = 4) -> void:
	var fg := StyleBoxFlat.new()
	fg.bg_color = col
	fg.set_corner_radius_all(radius)
	bar.add_theme_stylebox_override("fill", fg)

func _switch_insp_tab(tab_id: String) -> void:
	insp_active_tab = tab_id
	for k in insp_tab_pages.keys():
		var page: Control = insp_tab_pages[k]
		if page:
			page.visible = (str(k) == tab_id)
	for k in insp_tab_btns.keys():
		var b: Button = insp_tab_btns[k]
		if b:
			_style_filter_btn(b, str(k) == tab_id)
	if insp_scroll:
		insp_scroll.scroll_vertical = 0

func _make_badge(text: String, bg_col: Color, text_col: Color = COL_INK,
		border_col: Color = Color(0, 0, 0, 0)) -> PanelContainer:
	var pc := PanelContainer.new()
	var sb := StyleBoxFlat.new()
	sb.bg_color = bg_col
	sb.set_corner_radius_all(6)
	sb.content_margin_left = 7
	sb.content_margin_right = 7
	sb.content_margin_top = 2
	sb.content_margin_bottom = 2
	if border_col.a > 0.0:
		sb.border_color = border_col
		sb.set_border_width_all(1)
	pc.add_theme_stylebox_override("panel", sb)
	pc.mouse_filter = Control.MOUSE_FILTER_IGNORE
	var lbl := Label.new()
	lbl.text = text
	lbl.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
	lbl.add_theme_color_override("font_color", text_col)
	lbl.add_theme_font_size_override("font_size", maxi(12, ui_font_size - 1))
	pc.add_child(lbl)
	return pc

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
	p.add_theme_stylebox_override("panel", _make_panel_style(Color(COL_WASHI, 0.97), COL_WOOD, 12))
	all_modals.append(p)
	return p

func _on_window_focus_requested(win_id: String) -> void:
	for m in all_modals:
		if str(m.get("win_id")) == win_id and m.visible:
			modal_stack.erase(m)
			modal_stack.append(m)
			m.move_to_front()
			return

func _show_modal(target: PanelContainer) -> void:
	if not target:
		return
	modal_stack.erase(target)
	modal_stack.append(target)
	if target == arch_win: _rebuild_architect_window()
	elif target == prefab_win: _rebuild_prefab_window()
	elif target == work_win: _rebuild_work_window()
	elif target == research_win: _rebuild_research_window()
	elif target == debug_win: _refresh_debug_log()
	elif target == save_win: _request_save_list()
	elif target == warehouse_win: _rebuild_warehouse_window()
	elif target == sys_win: _rebuild_systems_window(true)
	elif target == menu_win: _fill_settings_form()
	target.animate_show()
	hud_dirty = true

var _force_close_settings := false
var btn_settings_apply: Button

func _hide_modal(target: PanelContainer) -> void:
	if not target:
		return
	if target == menu_win and settings_dirty and not _force_close_settings:
		# Spec 7.3: closing with unapplied changes asks first.
		if settings_confirm:
			settings_confirm.popup_centered()
			return
	modal_stack.erase(target)
	target.animate_hide()
	if target == debug_win and minimap_panel:
		minimap_panel.visible = true
		minimap_panel.z_index = 2
		minimap_panel.move_to_front()
	var fo := get_viewport().gui_get_focus_owner()
	if fo:
		fo.release_focus()

func _toggle_modal(target: PanelContainer) -> void:
	if not target:
		return
	if target.visible:
		_hide_modal(target)
	else:
		_show_modal(target)

# ESC hierarchy (spec 6.1/7.2): close only the topmost focused window.
func _close_top_modal() -> bool:
	while not modal_stack.is_empty():
		var top: PanelContainer = modal_stack[-1]
		if top.visible:
			_hide_modal(top)
			return true
		modal_stack.pop_back()
	# Windows opened before the stack existed / direct shows.
	for i in range(all_modals.size() - 1, -1, -1):
		if all_modals[i].visible:
			_hide_modal(all_modals[i])
			return true
	return false

func _close_all_modals() -> bool:
	return _close_top_modal()

func _any_modal_visible() -> bool:
	for m in all_modals:
		if m == debug_win:
			continue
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
	top_panel.anchor_left = 0.5; top_panel.anchor_right = 0.5
	top_panel.anchor_top = 0.0; top_panel.anchor_bottom = 0.0
	top_panel.grow_horizontal = Control.GROW_DIRECTION_BOTH
	top_panel.grow_vertical = Control.GROW_DIRECTION_END
	top_panel.add_theme_stylebox_override("panel", _make_panel_style(COL_WASHI, COL_WOOD, 6))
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
		# T-UI-12: no resident warehouse button; clicking a resource
		# label expands the warehouse (first-layer principle).
		l.mouse_filter = Control.MOUSE_FILTER_STOP
		l.mouse_default_cursor_shape = Control.CURSOR_POINTING_HAND
		l.gui_input.connect(func(ev: InputEvent) -> void:
			if ev is InputEventMouseButton and ev.pressed \
					and ev.button_index == MOUSE_BUTTON_LEFT:
				_toggle_modal(warehouse_win))
		top_h.add_child(l)
		surv_labels[k] = l

	lbl_surv_power = Label.new()
	lbl_surv_power.text = tr_key("ui.s0002")
	top_h.add_child(lbl_surv_power)

	lbl_surv_pop = Label.new()
	lbl_surv_pop.text = tr_key("ui.s0003")
	top_h.add_child(lbl_surv_pop)

	lbl_surv_season = Label.new()
	lbl_surv_season.text = tr_key("ui.s0004")
	lbl_surv_season.add_theme_color_override("font_color", Color(0.30, 0.42, 0.28))
	top_h.add_child(lbl_surv_season)

	# 2. Top-left: Other Stock
	other_stock_panel = _make_nuwa_window("other_stock", "br", Vector2(140, 80), true)
	other_stock_panel.anchor_left = 0.0; other_stock_panel.anchor_right = 0.0
	other_stock_panel.anchor_top = 0.0; other_stock_panel.anchor_bottom = 0.0
	other_stock_panel.offset_left = 6.0
	other_stock_panel.visible = false  # T-UI-12: not resident; warehouse on resource click
	root.add_child(other_stock_panel)

	var os_v: VBoxContainer = other_stock_panel.setup_chrome(
		tr_key("ui.hud.other_stock_title"), false, 6, Callable(),
		Color(COL_WASHI, 0.92), COL_WOOD, true)
	os_v.add_theme_constant_override("separation", 3)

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
	pawn_bar_box.alignment = BoxContainer.ALIGNMENT_BEGIN
	pawn_bar_box.add_theme_constant_override("separation", 5)
	pawn_bar_scroll.add_child(pawn_bar_box)

	# 4. Top-right: Alerts & Events (header pinned above ScrollContainer for dragging)
	alerts_panel = _make_nuwa_window("alerts", "bl", Vector2(200, 110), true)
	alerts_panel.anchor_left = 1.0; alerts_panel.anchor_right = 1.0
	alerts_panel.anchor_top = 0.0; alerts_panel.anchor_bottom = 0.0
	alerts_panel.offset_right = -6.0
	root.add_child(alerts_panel)

	var al_outer: VBoxContainer = alerts_panel.setup_chrome(
		tr_key("ui.hud.alerts_title"), false, 6, Callable(),
		Color(COL_WASHI, 0.92), COL_WOOD, true)
	al_outer.add_theme_constant_override("separation", 3)
	var al_collapse: Button = alerts_panel.make_header_button("▾", true)
	alerts_panel.header_row.add_child(al_collapse)

	var al_scroll := ScrollContainer.new()
	al_scroll.size_flags_vertical = Control.SIZE_EXPAND_FILL
	al_scroll.horizontal_scroll_mode = ScrollContainer.SCROLL_MODE_DISABLED
	al_outer.add_child(al_scroll)
	al_collapse.pressed.connect(func() -> void:
		alerts_collapsed = not alerts_collapsed
		al_scroll.visible = not alerts_collapsed
		al_collapse.text = "▸" if alerts_collapsed else "▾")

	var al_v := VBoxContainer.new()
	al_v.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	al_v.add_theme_constant_override("separation", 3)
	al_scroll.add_child(al_v)

	alerts_box = VBoxContainer.new()
	alerts_box.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	alerts_box.add_theme_constant_override("separation", 4)
	al_v.add_child(alerts_box)

	lbl_alerts = Label.new()
	lbl_alerts.text = ""
	lbl_alerts.visible = false
	lbl_alerts.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
	lbl_alerts.add_theme_color_override("font_color", Color(0.70, 0.30, 0.20))
	al_v.add_child(lbl_alerts)

	lbl_events = Label.new()
	lbl_events.text = tr_key("ui.hud.events_empty")
	lbl_events.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
	lbl_events.add_theme_color_override("font_color", Color(0.30, 0.26, 0.22))
	al_v.add_child(lbl_events)

	# 5. Bottom-right: Minimap + 24h Sun/Moon Orbit (with drag title strip)
	minimap_panel = _make_nuwa_window("minimap", "bl", Vector2(160, 180), true)
	minimap_panel.anchor_left = 1.0; minimap_panel.anchor_right = 1.0
	minimap_panel.anchor_top = 1.0; minimap_panel.anchor_bottom = 1.0
	minimap_panel.z_index = 2
	minimap_panel.visible = true
	minimap_panel.add_theme_stylebox_override("panel", _make_panel_style(COL_CHARCOAL, COL_WOOD, 4))
	root.add_child(minimap_panel)

	var mm_outer := VBoxContainer.new()
	mm_outer.add_theme_constant_override("separation", 2)
	minimap_panel.add_child(mm_outer)

	var mm_hdr_row := HBoxContainer.new()
	mm_hdr_row.add_theme_constant_override("separation", 4)
	mm_outer.add_child(mm_hdr_row)
	lbl_minimap_title = Label.new()
	lbl_minimap_title.text = tr_key("ui.s0007")
	lbl_minimap_title.add_theme_font_size_override("font_size", content_font_size)
	lbl_minimap_title.add_theme_color_override("font_color", COL_PAPER_TEXT)
	lbl_minimap_title.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	mm_hdr_row.add_child(lbl_minimap_title)
	for mm_btn_spec in [["−", -40.0], ["+", 40.0]]:
		var mm_btn := Button.new()
		mm_btn.text = str(mm_btn_spec[0])
		mm_btn.custom_minimum_size = Vector2(30, 26)
		mm_btn.add_theme_font_size_override("font_size", content_font_size)
		var mm_delta := float(mm_btn_spec[1])
		mm_btn.pressed.connect(func() -> void: _set_minimap_size(minimap_w + mm_delta, true))
		mm_hdr_row.add_child(mm_btn)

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
	minimap_ctrl.zoom_requested.connect(func(dir: float) -> void:
		_set_minimap_size(minimap_w + dir * 40.0, true)
	)
	mm_outer.add_child(minimap_ctrl)

	# 6. Bottom-left persistent terrain panel removed (replaced by anchored cell popover)
	tile_info_panel = _make_nuwa_window("tile_info", "br", Vector2(150, 72), false)
	tile_info_panel.visible = false
	root.add_child(tile_info_panel)

	lbl_tile_info = Label.new()
	lbl_tile_info.text = "—"
	lbl_tile_info.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
	lbl_tile_info.add_theme_color_override("font_color", Color(0.30, 0.26, 0.22))
	tile_info_panel.add_child(lbl_tile_info)

	# 7. Bottom-left/center: Pawn Inspector v3 (360x440, fixed header + status banner + 4 tabs)
	inspector_panel = _make_nuwa_window("inspector", "br", Vector2(330, 380), true)
	inspector_panel.anchor_left = 0.0; inspector_panel.anchor_right = 0.0
	inspector_panel.anchor_top = 1.0; inspector_panel.anchor_bottom = 1.0
	inspector_panel.visible = false
	root.add_child(inspector_panel)

	var insp_outer: VBoxContainer = inspector_panel.setup_chrome(
		tr_key("ui.s0008"), true, 8, func() -> void:
			selected = -1
			follow_selected = false
			targeted_hostile_id = null
			inspector_panel.visible = false
			hud_dirty = true
			queue_redraw(),
		Color(COL_WASHI, 0.96), COL_WOOD, true)
	insp_outer.add_theme_constant_override("separation", 4)

	# Fixed Header Row: rounded portrait + name/sub + draft & cancel buttons
	var pn_hdr := HBoxContainer.new()
	pn_hdr.add_theme_constant_override("separation", 8)
	insp_outer.add_child(pn_hdr)

	var port_frame := PanelContainer.new()
	var port_sb := StyleBoxFlat.new()
	port_sb.bg_color = Color(0.937, 0.902, 0.847)
	port_sb.border_color = COL_WOOD
	port_sb.set_border_width_all(1)
	port_sb.set_corner_radius_all(6)
	port_sb.set_content_margin_all(2)
	port_frame.add_theme_stylebox_override("panel", port_sb)
	port_frame.custom_minimum_size = Vector2(42, 42)
	port_frame.size_flags_vertical = Control.SIZE_SHRINK_CENTER
	pn_hdr.add_child(port_frame)
	insp_portrait = TextureRect.new()
	insp_portrait.custom_minimum_size = Vector2(36, 36)
	insp_portrait.expand_mode = TextureRect.EXPAND_IGNORE_SIZE
	insp_portrait.stretch_mode = TextureRect.STRETCH_KEEP_ASPECT_CENTERED
	port_frame.add_child(insp_portrait)

	var hdr_info := VBoxContainer.new()
	hdr_info.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	hdr_info.size_flags_vertical = Control.SIZE_SHRINK_CENTER
	hdr_info.add_theme_constant_override("separation", 1)
	pn_hdr.add_child(hdr_info)
	lbl_sel_name = Label.new()
	lbl_sel_name.text = tr_key("ui.hud.no_pawn")
	lbl_sel_name.clip_text = true
	lbl_sel_name.text_overrun_behavior = TextServer.OVERRUN_TRIM_ELLIPSIS
	hdr_info.add_child(lbl_sel_name)
	lbl_sel_sub = Label.new()
	lbl_sel_sub.text = ""
	lbl_sel_sub.clip_text = true
	lbl_sel_sub.text_overrun_behavior = TextServer.OVERRUN_TRIM_ELLIPSIS
	lbl_sel_sub.add_theme_color_override("font_color", COL_MUTED)
	hdr_info.add_child(lbl_sel_sub)

	var hdr_btns := HBoxContainer.new()
	hdr_btns.add_theme_constant_override("separation", 4)
	hdr_btns.size_flags_vertical = Control.SIZE_SHRINK_CENTER
	pn_hdr.add_child(hdr_btns)
	btn_draft = Button.new()
	btn_draft.text = tr_key("ui.s0009")
	btn_draft.focus_mode = Control.FOCUS_NONE
	btn_draft.pressed.connect(func() -> void: _toggle_draft(selected))
	hdr_btns.add_child(btn_draft)
	btn_cancel_job = Button.new()
	btn_cancel_job.text = tr_key("ui.hud.cancel_job")
	btn_cancel_job.focus_mode = Control.FOCUS_NONE
	btn_cancel_job.pressed.connect(func() -> void: _send_json_line({"type": "cancel_job", "pawn_id": selected}))
	hdr_btns.add_child(btn_cancel_job)

	# Fixed High-Contrast Status Banner Card
	var status_card := _make_insp_card(Color(0.937, 0.902, 0.847, 0.98), Color(0.80, 0.74, 0.65), 8, 6)
	insp_outer.add_child(status_card)
	var status_v := VBoxContainer.new()
	status_v.add_theme_constant_override("separation", 6)
	status_card.add_child(status_v)

	var now_row := HBoxContainer.new()
	now_row.add_theme_constant_override("separation", 6)
	status_v.add_child(now_row)
	insp_status_badge_box = HBoxContainer.new()
	insp_status_badge_box.size_flags_vertical = Control.SIZE_SHRINK_CENTER
	now_row.add_child(insp_status_badge_box)
	var now_mid := VBoxContainer.new()
	now_mid.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	now_mid.size_flags_vertical = Control.SIZE_SHRINK_CENTER
	now_mid.add_theme_constant_override("separation", 2)
	now_row.add_child(now_mid)
	lbl_sel_job = Label.new()
	lbl_sel_job.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
	now_mid.add_child(lbl_sel_job)
	bar_job_prog = _make_bar(COL_MOSS)
	bar_job_prog.custom_minimum_size = Vector2(0, 6)
	bar_job_prog.visible = false
	var jbg := StyleBoxFlat.new()
	jbg.bg_color = Color(0.84, 0.80, 0.74)
	jbg.set_corner_radius_all(3)
	bar_job_prog.add_theme_stylebox_override("background", jbg)
	now_mid.add_child(bar_job_prog)
	insp_alert_badges_box = HFlowContainer.new()
	insp_alert_badges_box.add_theme_constant_override("h_separation", 3)
	insp_alert_badges_box.add_theme_constant_override("v_separation", 2)
	insp_alert_badges_box.size_flags_vertical = Control.SIZE_SHRINK_CENTER
	now_row.add_child(insp_alert_badges_box)

	var next_row := HBoxContainer.new()
	next_row.add_theme_constant_override("separation", 6)
	status_v.add_child(next_row)
	lbl_sel_next = Label.new()
	lbl_sel_next.text = tr_key("ui.s0010")
	lbl_sel_next.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	lbl_sel_next.clip_text = true
	lbl_sel_next.text_overrun_behavior = TextServer.OVERRUN_TRIM_ELLIPSIS
	lbl_sel_next.add_theme_color_override("font_color", COL_MUTED)
	next_row.add_child(lbl_sel_next)
	btn_dir_chip = Button.new()
	btn_dir_chip.custom_minimum_size = Vector2(0, 28)
	btn_dir_chip.text = tr_key("ui.s0011")
	btn_dir_chip.focus_mode = Control.FOCUS_NONE
	btn_dir_chip.pressed.connect(func() -> void:
		_switch_insp_tab("ai")
		hud_dirty = true)
	next_row.add_child(btn_dir_chip)

	lbl_draft_state = Label.new()
	lbl_draft_state.text = ""
	lbl_draft_state.visible = false
	lbl_draft_state.add_theme_color_override("font_color", COL_VERMILION)
	status_v.add_child(lbl_draft_state)

	rescue_row = HBoxContainer.new()
	rescue_row.add_theme_constant_override("separation", 6)
	rescue_row.visible = false
	status_v.add_child(rescue_row)
	lbl_rescue = Label.new()
	lbl_rescue.text = tr_key("ui.s0012")
	lbl_rescue.add_theme_color_override("font_color", COL_VERMILION)
	rescue_row.add_child(lbl_rescue)
	btn_rescue = Button.new()
	btn_rescue.text = tr_key("ui.s0013")
	btn_rescue.focus_mode = Control.FOCUS_NONE
	btn_rescue.pressed.connect(func() -> void:
		if not _send_json_line({"type": "rescue", "pawn_id": selected}):
			_show_toast(tr_key("ui.s0014"), true)
		else:
			_show_toast(tr_key("ui.s0015"))
		hud_dirty = true)
	rescue_row.add_child(btn_rescue)

	# 4-Tab Bar
	var insp_tab_row := HBoxContainer.new()
	insp_tab_row.add_theme_constant_override("separation", 4)
	insp_outer.add_child(insp_tab_row)
	insp_tab_btns.clear()
	insp_tab_pages.clear()
	for td in [["status", tr_key("ui.s0016")], ["gear", tr_key("ui.s0017")], ["skills", tr_key("ui.s0018")], ["ai", tr_key("ui.hud.tab_action")]]:
		var tid: String = td[0]
		var tb := Button.new()
		tb.custom_minimum_size = Vector2(0, 30)
		tb.text = td[1]
		tb.focus_mode = Control.FOCUS_NONE
		tb.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		tb.pressed.connect(func() -> void: _switch_insp_tab(tid))
		insp_tab_row.add_child(tb)
		insp_tab_btns[tid] = tb

	# Scrollable Tab Body
	insp_scroll = ScrollContainer.new()
	insp_scroll.size_flags_vertical = Control.SIZE_EXPAND_FILL
	insp_scroll.horizontal_scroll_mode = ScrollContainer.SCROLL_MODE_DISABLED
	insp_scroll.vertical_scroll_mode = ScrollContainer.SCROLL_MODE_AUTO
	insp_scroll.clip_contents = true
	insp_scroll.get_v_scroll_bar().custom_minimum_size = Vector2(10, 0)
	insp_outer.add_child(insp_scroll)

	insp_pawn_box = VBoxContainer.new()
	insp_pawn_box.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	insp_pawn_box.add_theme_constant_override("separation", 6)
	insp_scroll.add_child(insp_pawn_box)

	# -- Tab 1: Status (Health 2x2 + Needs 2-col + Mood Modifiers) --
	var page_status := VBoxContainer.new()
	page_status.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	page_status.add_theme_constant_override("separation", 4)
	insp_pawn_box.add_child(page_status)
	insp_tab_pages["status"] = page_status

	var health_grid := GridContainer.new()
	health_grid.columns = 2
	health_grid.add_theme_constant_override("h_separation", 6)
	health_grid.add_theme_constant_override("v_separation", 4)
	health_grid.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	page_status.add_child(health_grid)
	for hd in [["overall", tr_key("ui.s0019")], ["mobility", tr_key("ui.s0020")],
			["consciousness", tr_key("ui.s0021")], ["manipulation", tr_key("ui.s0022")]]:
		var hcard := _make_insp_card(Color(0.937, 0.902, 0.847), Color(0.835, 0.784, 0.710), 6, 3)
		var hh := HBoxContainer.new()
		hh.add_theme_constant_override("separation", 5)
		hcard.add_child(hh)
		var hl := Label.new()
		hl.text = hd[1]
		hh.add_child(hl)
		var hb := _make_bar(COL_MOSS)
		hb.custom_minimum_size = Vector2(0, 7)
		hb.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		hb.size_flags_vertical = Control.SIZE_SHRINK_CENTER
		hh.add_child(hb)
		var hv := Label.new()
		hv.text = "—"
		hh.add_child(hv)
		health_grid.add_child(hcard)
		health_bars[hd[0]] = hb
		health_vals[hd[0]] = hv

	lbl_bleeding = Label.new()
	lbl_bleeding.text = ""
	lbl_bleeding.visible = false
	page_status.add_child(lbl_bleeding)

	var cond_med_row := HBoxContainer.new()
	cond_med_row.add_theme_constant_override("separation", 6)
	page_status.add_child(cond_med_row)
	conditions_box = VBoxContainer.new()
	conditions_box.add_theme_constant_override("separation", 3)
	conditions_box.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	cond_med_row.add_child(conditions_box)

	var med_lbl := Label.new()
	med_lbl.text = tr_key("ui.s0023")
	med_lbl.add_theme_color_override("font_color", COL_MUTED)
	med_lbl.size_flags_vertical = Control.SIZE_SHRINK_CENTER
	cond_med_row.add_child(med_lbl)
	opt_medical = OptionButton.new()
	for pid_k in MEDICAL_POLICIES:
		opt_medical.add_item(I18n.medical_policy_name(pid_k))
	opt_medical.focus_mode = Control.FOCUS_NONE
	opt_medical.custom_minimum_size = Vector2(96, 26)
	opt_medical.item_selected.connect(func(idx: int) -> void:
		var policy: String = MEDICAL_POLICIES[clampi(idx, 0, 2)]
		medical_override[selected] = policy
		if not _send_json_line({"type": "medical_policy",
				"pawn_id": selected, "policy": policy}):
			_show_toast(tr_key("ui.s0024"), true)
		hud_dirty = true)
	cond_med_row.add_child(opt_medical)

	var mood_card := _make_insp_card(Color(0.937, 0.902, 0.847, 0.96), Color(0.835, 0.784, 0.710, 0.95), 8, 4)
	page_status.add_child(mood_card)
	var mood_hdr := HBoxContainer.new()
	mood_hdr.add_theme_constant_override("separation", 6)
	mood_card.add_child(mood_hdr)
	var mood_lbl := Label.new()
	mood_lbl.text = tr_key("ui.hud.need_mood")
	mood_hdr.add_child(mood_lbl)
	var mood_bar := _make_bar(COL_MOSS)
	mood_bar.custom_minimum_size = Vector2(0, 9)
	mood_bar.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	mood_bar.size_flags_vertical = Control.SIZE_SHRINK_CENTER
	mood_hdr.add_child(mood_bar)
	var mood_val := Label.new()
	mood_val.text = "—"
	mood_hdr.add_child(mood_val)
	need_labels["mood"] = mood_lbl
	need_vals["mood"] = mood_val
	need_bars["mood"] = mood_bar

	var needs_grid := GridContainer.new()
	needs_grid.columns = 2
	needs_grid.add_theme_constant_override("h_separation", 6)
	needs_grid.add_theme_constant_override("v_separation", 4)
	needs_grid.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	page_status.add_child(needs_grid)
	var need_defs := [
		["hunger", "ui.hud.need_hunger", Color(0.84, 0.56, 0.28)],
		["sleep", "ui.hud.need_sleep", Color(0.38, 0.62, 0.90)],
		["belonging", "ui.hud.need_belonging", Color(0.84, 0.52, 0.72)],
		["entertainment", "ui.hud.need_entertainment", Color(0.86, 0.78, 0.34)],
		["hygiene", "ui.hud.need_hygiene", Color(0.38, 0.82, 0.86)],
		["safety", "ui.hud.need_safety", Color(0.68, 0.74, 0.88)],
	]
	for nd in need_defs:
		var nk: String = nd[0]
		var ncell := _make_insp_card(Color(0.955, 0.930, 0.890), Color(0.84, 0.79, 0.72), 6, 3)
		var nh := HBoxContainer.new()
		nh.add_theme_constant_override("separation", 5)
		ncell.add_child(nh)
		var nl := Label.new()
		nl.text = tr_key(nd[1])
		nh.add_child(nl)
		var nb := _make_bar(nd[2])
		nb.custom_minimum_size = Vector2(0, 7)
		nb.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		nb.size_flags_vertical = Control.SIZE_SHRINK_CENTER
		nh.add_child(nb)
		var nvl := Label.new()
		nvl.text = "—"
		nvl.add_theme_color_override("font_color", COL_MUTED)
		nh.add_child(nvl)
		needs_grid.add_child(ncell)
		need_labels[nk] = nl
		need_vals[nk] = nvl
		need_bars[nk] = nb

	var ms_hdr := Label.new()
	ms_hdr.text = tr_key("ui.s0025")
	ms_hdr.add_theme_color_override("font_color", COL_WOOD)
	page_status.add_child(ms_hdr)
	mood_sources_box = GridContainer.new()
	mood_sources_box.columns = 2
	mood_sources_box.add_theme_constant_override("h_separation", 6)
	mood_sources_box.add_theme_constant_override("v_separation", 4)
	page_status.add_child(mood_sources_box)

	# -- Tab 3: Gear --
	var page_gear := VBoxContainer.new()
	page_gear.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	page_gear.add_theme_constant_override("separation", 4)
	insp_pawn_box.add_child(page_gear)
	insp_tab_pages["gear"] = page_gear

	var load_card := _make_insp_card(Color(0.937, 0.902, 0.847, 0.96), Color(0.835, 0.784, 0.710, 0.95), 8, 4)
	page_gear.add_child(load_card)
	var load_h := HBoxContainer.new()
	load_h.add_theme_constant_override("separation", 6)
	load_card.add_child(load_h)
	lbl_load = Label.new()
	lbl_load.text = tr_key("ui.s0026")
	load_h.add_child(lbl_load)
	bar_load = _make_bar(Color(0.831, 0.604, 0.227))
	bar_load.custom_minimum_size = Vector2(0, 8)
	bar_load.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	bar_load.size_flags_vertical = Control.SIZE_SHRINK_CENTER
	load_h.add_child(bar_load)

	var make_gear_card := func(title_t: String) -> Array:
		var gc := _make_insp_card(Color(0.955, 0.930, 0.890), Color(0.84, 0.79, 0.72), 8, 4)
		var gv := VBoxContainer.new()
		gv.add_theme_constant_override("separation", 3)
		gc.add_child(gv)
		var row := HBoxContainer.new()
		row.add_theme_constant_override("separation", 6)
		gv.add_child(row)
		var ic := TextureRect.new()
		ic.custom_minimum_size = Vector2(22, 22)
		ic.expand_mode = TextureRect.EXPAND_IGNORE_SIZE
		ic.stretch_mode = TextureRect.STRETCH_KEEP_ASPECT_CENTERED
		ic.visible = false
		row.add_child(ic)
		var t := Label.new()
		t.text = title_t
		t.add_theme_color_override("font_color", COL_MUTED)
		row.add_child(t)
		var val := Label.new()
		val.text = "—"
		val.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		val.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
		row.add_child(val)
		page_gear.add_child(gc)
		return [ic, val, gv]

	var gc_cloth: Array = make_gear_card.call(tr_key("ui.s0027"))
	icon_gear_clothing = gc_cloth[0]
	lbl_gear_clothing = gc_cloth[1]
	var gc_wpn: Array = make_gear_card.call(tr_key("ui.s0028"))
	icon_gear_weapon = gc_wpn[0]
	lbl_gear_weapon = gc_wpn[1]
	weapon_box = VBoxContainer.new()
	weapon_box.add_theme_constant_override("separation", 4)
	(gc_wpn[2] as VBoxContainer).add_child(weapon_box)
	var gc_carry: Array = make_gear_card.call(tr_key("ui.s0029"))
	icon_gear_carry = gc_carry[0]
	lbl_gear_carry = gc_carry[1]

	var pros_card := _make_insp_card(Color(0.937, 0.902, 0.847), Color(0.835, 0.784, 0.710), 8, 4)
	page_gear.add_child(pros_card)
	var pros_v := VBoxContainer.new()
	pros_v.add_theme_constant_override("separation", 4)
	pros_card.add_child(pros_v)
	lbl_prosthetics = Label.new()
	lbl_prosthetics.text = tr_key("ui.s0030")
	lbl_prosthetics.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
	pros_v.add_child(lbl_prosthetics)
	prosthetics_box = VBoxContainer.new()
	prosthetics_box.add_theme_constant_override("separation", 4)
	pros_v.add_child(prosthetics_box)

	# -- Tab 3: Skills (2x6 bars + trait chips, no duplicate occupation chip) --
	var page_skills := VBoxContainer.new()
	page_skills.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	page_skills.add_theme_constant_override("separation", 4)
	insp_pawn_box.add_child(page_skills)
	insp_tab_pages["skills"] = page_skills

	bio_chips_flow = HFlowContainer.new()
	bio_chips_flow.add_theme_constant_override("h_separation", 4)
	bio_chips_flow.add_theme_constant_override("v_separation", 3)
	page_skills.add_child(bio_chips_flow)

	lbl_sel_meta = Label.new()
	lbl_sel_meta.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
	lbl_sel_meta.add_theme_color_override("font_color", COL_MUTED)
	page_skills.add_child(lbl_sel_meta)

	var skills_grid := GridContainer.new()
	skills_grid.columns = 2
	skills_grid.add_theme_constant_override("h_separation", 6)
	skills_grid.add_theme_constant_override("v_separation", 4)
	skills_grid.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	page_skills.add_child(skills_grid)
	skill_bars.clear()
	skill_lvls.clear()
	skill_passions.clear()
	for sk_id in I18n.SKILL_ORDER:
		var scell := _make_insp_card(Color(0.955, 0.930, 0.890), Color(0.84, 0.79, 0.72), 6, 3)
		var sh := HBoxContainer.new()
		sh.add_theme_constant_override("separation", 4)
		scell.add_child(sh)
		var sn := Label.new()
		sn.text = I18n.skill_name(sk_id)
		sh.add_child(sn)
		var sp_l := Label.new()
		sp_l.text = ""
		sp_l.add_theme_color_override("font_color", COL_VERMILION)
		sh.add_child(sp_l)
		var sbar := _make_bar(Color(0.357, 0.498, 0.651))
		sbar.custom_minimum_size = Vector2(0, 6)
		sbar.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		sbar.size_flags_vertical = Control.SIZE_SHRINK_CENTER
		sh.add_child(sbar)
		var slv := Label.new()
		slv.text = "0"
		slv.add_theme_color_override("font_color", COL_INK)
		sh.add_child(slv)
		skills_grid.add_child(scell)
		skill_passions[sk_id] = sp_l
		skill_lvls[sk_id] = slv
		skill_bars[sk_id] = sbar

	# -- Tab 4: AI (dedicated tab: direction, 3x3 commands, dialogue) --
	var page_ai := VBoxContainer.new()
	page_ai.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	page_ai.add_theme_constant_override("separation", 4)
	insp_pawn_box.add_child(page_ai)
	insp_tab_pages["ai"] = page_ai

	btn_ai_orders_toggle = null
	ai_orders_detail_box = VBoxContainer.new()
	ai_orders_detail_box.visible = true
	ai_orders_detail_box.add_theme_constant_override("separation", 4)
	page_ai.add_child(ai_orders_detail_box)
	lbl_sel_dir = Label.new()
	lbl_sel_dir.text = tr_key("ui.hud.direction_none")
	lbl_sel_dir.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
	lbl_sel_dir.add_theme_color_override("font_color", Color(0.42, 0.30, 0.58))
	ai_orders_detail_box.add_child(lbl_sel_dir)
	lbl_sel_dir_meta = Label.new()
	lbl_sel_dir_meta.text = ""
	lbl_sel_dir_meta.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
	lbl_sel_dir_meta.add_theme_color_override("font_color", COL_MUTED)
	ai_orders_detail_box.add_child(lbl_sel_dir_meta)
	var dir_btns := HBoxContainer.new()
	dir_btns.add_theme_constant_override("separation", 6)
	ai_orders_detail_box.add_child(dir_btns)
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
	var qa_grid := GridContainer.new()
	qa_grid.columns = 3
	qa_grid.add_theme_constant_override("h_separation", 6)
	qa_grid.add_theme_constant_override("v_separation", 6)
	ai_orders_detail_box.add_child(qa_grid)
	for aid in QUICK_ACTIONS:
		var ab := Button.new()
		ab.custom_minimum_size = Vector2(0, 30)
		ab.text = I18n.action_name(aid)
		ab.tooltip_text = aid
		ab.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		ab.focus_mode = Control.FOCUS_NONE
		var act_id: String = aid
		ab.pressed.connect(func() -> void: send_intent(act_id))
		qa_grid.add_child(ab)
		action_buttons.append(ab)
	var soc_hdr := Label.new()
	soc_hdr.text = tr_key("ui.hud.social_title")
	soc_hdr.add_theme_color_override("font_color", Color(0.30, 0.42, 0.28))
	ai_orders_detail_box.add_child(soc_hdr)
	lbl_social = Label.new()
	lbl_social.text = tr_key("ui.hud.social_empty")
	lbl_social.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
	ai_orders_detail_box.add_child(lbl_social)

	_switch_insp_tab(insp_active_tab)

	# -- Separate Anchored Cell / Object / Item Popover (no bottom-left permanent box) --
	cell_inspector_panel = _make_nuwa_window("cell_inspector", "br", Vector2(220, 60), false)
	cell_inspector_panel.draggable = false
	cell_inspector_panel.visible = false
	cell_inspector_panel.z_index = 40
	root.add_child(cell_inspector_panel)

	var cell_outer: VBoxContainer = cell_inspector_panel.setup_chrome(
		tr_key("ui.s0031"), true, 8, func() -> void:
			selected_animal_id = -1
			inspect_cell = Vector2i(-1, -1)
			cell_inspector_panel.visible = false
			hud_dirty = true
			queue_redraw(),
		Color(COL_WASHI, 0.96), COL_WOOD, true)
	cell_outer.add_theme_constant_override("separation", 5)

	insp_cell_box = VBoxContainer.new()
	insp_cell_box.visible = true
	insp_cell_box.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	insp_cell_box.add_theme_constant_override("separation", 5)
	cell_outer.add_child(insp_cell_box)

	lbl_cell_title = Label.new()
	lbl_cell_title.visible = false
	insp_cell_box.add_child(lbl_cell_title)

	lbl_cell_body = Label.new()
	lbl_cell_body.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
	insp_cell_box.add_child(lbl_cell_body)

	cell_actions_box = VBoxContainer.new()
	cell_actions_box.add_theme_constant_override("separation", 4)
	insp_cell_box.add_child(cell_actions_box)

	cell_btns_flow = HFlowContainer.new()
	cell_btns_flow.add_theme_constant_override("h_separation", 4)
	cell_btns_flow.add_theme_constant_override("v_separation", 4)
	insp_cell_box.add_child(cell_btns_flow)

	# -- Right-click context menu --
	ctx_menu_panel = PanelContainer.new()
	ctx_menu_panel.visible = false
	ctx_menu_panel.z_index = 200
	ctx_menu_panel.mouse_filter = Control.MOUSE_FILTER_STOP
	ctx_menu_panel.add_theme_stylebox_override("panel", _make_panel_style(Color(COL_WASHI, 0.98), COL_WOOD, 6))
	root.add_child(ctx_menu_panel)
	ctx_menu_box = VBoxContainer.new()
	ctx_menu_box.add_theme_constant_override("separation", 3)
	ctx_menu_panel.add_child(ctx_menu_box)

	# 8. Bottom-right: Clock / Season / Weather / Speed (draggable)
	clock_panel = _make_nuwa_window("clock", "br", Vector2(240, 100), false)
	clock_panel.anchor_left = 0.0; clock_panel.anchor_right = 0.0
	clock_panel.anchor_top = 0.0; clock_panel.anchor_bottom = 0.0
	clock_panel.grow_horizontal = Control.GROW_DIRECTION_END
	clock_panel.grow_vertical = Control.GROW_DIRECTION_END
	clock_panel.offset_left = 6.0
	clock_panel.add_theme_stylebox_override("panel", _make_panel_style(Color(COL_WASHI, 0.95), COL_WOOD, 6))
	root.add_child(clock_panel)

	var clk_v := VBoxContainer.new()
	clk_v.add_theme_constant_override("separation", 2)
	clock_panel.add_child(clk_v)

	lbl_clock_time = Label.new()
	lbl_clock_time.text = tr_key("ui.s0032")
	lbl_clock_time.horizontal_alignment = HORIZONTAL_ALIGNMENT_LEFT
	clk_v.add_child(lbl_clock_time)

	lbl_clock_sub = Label.new()
	lbl_clock_sub.text = tr_key("ui.s0033") + tr_key("ui.hud.weather_placeholder")
	lbl_clock_sub.horizontal_alignment = HORIZONTAL_ALIGNMENT_LEFT
	lbl_clock_sub.add_theme_color_override("font_color", COL_MUTED)
	clk_v.add_child(lbl_clock_sub)

	var nav_row := HBoxContainer.new()
	nav_row.add_theme_constant_override("separation", 4)
	clk_v.add_child(nav_row)
	var btn_ctr := Button.new()
	btn_ctr.text = tr_key("ui.hud.btn_center")
	btn_ctr.focus_mode = Control.FOCUS_NONE
	btn_ctr.pressed.connect(center_on_camp)
	nav_row.add_child(btn_ctr)
	btn_follow = Button.new()
	btn_follow.text = tr_key("ui.hud.btn_follow")
	btn_follow.focus_mode = Control.FOCUS_NONE
	btn_follow.pressed.connect(toggle_follow)
	nav_row.add_child(btn_follow)

	var sp_row := HBoxContainer.new()
	sp_row.alignment = BoxContainer.ALIGNMENT_BEGIN
	sp_row.add_theme_constant_override("separation", 4)
	clk_v.add_child(sp_row)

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
	bottom_bar_panel.anchor_left = 0.5; bottom_bar_panel.anchor_right = 0.5
	bottom_bar_panel.anchor_top = 1.0; bottom_bar_panel.anchor_bottom = 1.0
	bottom_bar_panel.grow_horizontal = Control.GROW_DIRECTION_BOTH
	bottom_bar_panel.grow_vertical = Control.GROW_DIRECTION_BEGIN
	bottom_bar_panel.add_theme_stylebox_override("panel", _make_panel_style(Color(COL_WASHI, 0.96), COL_WOOD, 4))
	root.add_child(bottom_bar_panel)

	var b_row := HBoxContainer.new()
	b_row.alignment = BoxContainer.ALIGNMENT_CENTER
	b_row.add_theme_constant_override("separation", 4)
	bottom_bar_panel.add_child(b_row)

	for mdef in I18n.MENU_DEFS:
		var mid: String = mdef["id"]
		var mlabel: String = I18n.menu_label(mid)
		var mb := Button.new()
		mb.text = mlabel
		mb.size_flags_horizontal = Control.SIZE_SHRINK_CENTER
		mb.focus_mode = Control.FOCUS_NONE
		mb.pressed.connect(func() -> void: _on_menu_button(mid, mlabel))
		b_row.add_child(mb)
		menu_buttons[mid] = mb

	# 9b. Tab build toolbar (spec 5.5): categories + items above main tabs.
	build_bar_panel = PanelContainer.new()
	build_bar_panel.visible = false
	build_bar_panel.anchor_left = 0.5; build_bar_panel.anchor_right = 0.5
	build_bar_panel.anchor_top = 1.0; build_bar_panel.anchor_bottom = 1.0
	build_bar_panel.grow_horizontal = Control.GROW_DIRECTION_BOTH
	build_bar_panel.grow_vertical = Control.GROW_DIRECTION_BEGIN
	build_bar_panel.offset_bottom = -62.0
	build_bar_panel.offset_top = -62.0
	build_bar_panel.custom_minimum_size = Vector2(0, 0)
	build_bar_panel.add_theme_stylebox_override("panel",
		_make_panel_style(Color(COL_WASHI, 0.97), COL_WOOD, 5))
	root.add_child(build_bar_panel)
	var build_v := VBoxContainer.new()
	build_v.add_theme_constant_override("separation", 4)
	build_bar_panel.add_child(build_v)
	build_cat_row = HBoxContainer.new()
	build_cat_row.alignment = BoxContainer.ALIGNMENT_CENTER
	build_cat_row.add_theme_constant_override("separation", 4)
	build_v.add_child(build_cat_row)
	build_item_row = HBoxContainer.new()
	build_item_row.alignment = BoxContainer.ALIGNMENT_CENTER
	build_item_row.add_theme_constant_override("separation", 4)
	build_v.add_child(build_item_row)

	# 10. Tool banner & Toast
	tool_banner = PanelContainer.new()
	tool_banner.visible = false
	tool_banner.anchor_left = 0.5; tool_banner.anchor_right = 0.5
	tool_banner.anchor_top = 0.0; tool_banner.anchor_bottom = 0.0
	tool_banner.grow_horizontal = Control.GROW_DIRECTION_BOTH
	tool_banner.mouse_filter = Control.MOUSE_FILTER_IGNORE
	tool_banner.add_theme_stylebox_override("panel", _make_panel_style(COL_CHARCOAL, COL_VERMILION, 5))
	root.add_child(tool_banner)
	tool_banner_label = Label.new()
	tool_banner_label.add_theme_color_override("font_color", COL_PAPER_TEXT)
	tool_banner.add_child(tool_banner_label)

	toast_panel = PanelContainer.new()
	toast_panel.visible = false
	toast_panel.anchor_left = 0.5; toast_panel.anchor_right = 0.5
	toast_panel.anchor_top = 1.0; toast_panel.anchor_bottom = 1.0
	toast_panel.grow_horizontal = Control.GROW_DIRECTION_BOTH
	toast_panel.mouse_filter = Control.MOUSE_FILTER_IGNORE
	toast_panel.add_theme_stylebox_override("panel", _make_panel_style(COL_CHARCOAL, COL_WOOD, 6))
	root.add_child(toast_panel)
	toast_label = Label.new()
	toast_panel.add_child(toast_label)

	# 10b. Tutorial panel (snapshot.tutorial): mid-right, hidden when the
	# core sends no tutorial block. Skip/reset send tutorial commands.
	tutorial_panel = _make_nuwa_window("tutorial", "bl", Vector2(320, 150), true)
	tutorial_panel.visible = false
	tutorial_panel.anchor_left = 1.0; tutorial_panel.anchor_right = 1.0
	tutorial_panel.anchor_top = 0.5; tutorial_panel.anchor_bottom = 0.5
	tutorial_panel.grow_horizontal = Control.GROW_DIRECTION_BEGIN
	tutorial_panel.grow_vertical = Control.GROW_DIRECTION_BOTH
	tutorial_panel.offset_right = -6.0
	tutorial_panel.custom_minimum_size = Vector2(320, 150)
	root.add_child(tutorial_panel)
	var tut_v: VBoxContainer = tutorial_panel.setup_chrome(
		tr_key("ui.s0034"), true, 8, func() -> void:
			tutorial_dismissed = true
			tutorial_panel.visible = false,
		Color(0.98, 0.93, 0.80, 0.96), Color(0.85, 0.62, 0.20), true)
	tut_v.add_theme_constant_override("separation", 5)
	lbl_tutorial_title = tutorial_panel.title_label
	lbl_tutorial_body = Label.new()
	lbl_tutorial_body.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
	tut_v.add_child(lbl_tutorial_body)
	lbl_tutorial_progress = Label.new()
	lbl_tutorial_progress.add_theme_color_override("font_color", COL_MUTED)
	tut_v.add_child(lbl_tutorial_progress)
	var tut_btns := HBoxContainer.new()
	tut_btns.add_theme_constant_override("separation", 6)
	tut_v.add_child(tut_btns)
	btn_tutorial_skip = Button.new()
	btn_tutorial_skip.text = tr_key("ui.s0035")
	btn_tutorial_skip.focus_mode = Control.FOCUS_NONE
	btn_tutorial_skip.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	btn_tutorial_skip.pressed.connect(func() -> void:
		if btn_tutorial_skip.text == tr_key("ui.s0036"):
			tutorial_dismissed = true
			tutorial_panel.visible = false
			return
		if not _send_json_line({"type": "tutorial", "op": "skip"}):
			_show_toast(tr_key("ui.s0037"), true)
		else:
			tutorial_local_state = "skipped"
			tutorial_dismissed = true
			tutorial_panel.visible = false
			_show_toast(tr_key("ui.s0038"))
		hud_dirty = true)
	tut_btns.add_child(btn_tutorial_skip)
	btn_tutorial_reset = Button.new()
	btn_tutorial_reset.text = tr_key("ui.s0039")
	btn_tutorial_reset.focus_mode = Control.FOCUS_NONE
	btn_tutorial_reset.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	btn_tutorial_reset.pressed.connect(func() -> void:
		if not _send_json_line({"type": "tutorial", "op": "reset"}):
			_show_toast(tr_key("ui.s0040"), true)
		else:
			tutorial_local_state = ""
			tutorial_dismissed = false
			_show_toast(tr_key("ui.s0041"))
		hud_dirty = true)
	tut_btns.add_child(btn_tutorial_reset)

	# Build Modals
	_setup_architect_window(root)
	_setup_prefab_window(root)
	_setup_work_window(root)
	_setup_research_window(root)
	_setup_debug_window(root)
	_setup_menu_window(root)
	_setup_warehouse_window(root)
	_setup_systems_window(root)
	_setup_save_window(root)
	_setup_pause_overlay(root)
	_setup_main_menu_overlay(root)
	_setup_char_select_overlay(root)
	_setup_quit_confirm_overlay(root)

func _on_menu_button(mid: String, mlabel: String) -> void:
	match mid:
		"orders":
			if build_bar_panel.visible and build_bar_mode == "orders":
				_set_build_bar_visible(false)
			else:
				build_bar_mode = "orders"
				_set_build_bar_visible(true)
		"architect":
			if build_bar_panel.visible and build_bar_mode == "architect":
				_set_build_bar_visible(false)
			else:
				build_bar_mode = "architect"
				var arch_cats := _build_categories()
				if not arch_cats.is_empty() and not arch_cats.has(build_category):
					build_category = str(arch_cats[0])
				_set_build_bar_visible(true)
		"prefab":
			if build_bar_panel.visible and build_bar_mode == "prefab":
				_set_build_bar_visible(false)
			else:
				build_bar_mode = "prefab"
				_set_build_bar_visible(true)
		"work":
			if work_win.visible and work_mode_tab != "priorities":
				work_mode_tab = "priorities"
				work_built_sig = ""
				_rebuild_work_window()
				work_win.move_to_front()
			else:
				work_mode_tab = "priorities"
				work_built_sig = ""
				_toggle_modal(work_win)
		"schedule":
			if work_win.visible and work_mode_tab == "schedule":
				_hide_modal(work_win)
			else:
				work_mode_tab = "schedule"
				work_built_sig = ""
				_show_modal(work_win)
		"animals": _open_systems("animals")
		"wildlife": _open_systems("wildlife")
		"world": _open_systems("trade")
		"factions": _open_systems("factions")
		"production": _open_systems("production")
		"expedition": _open_systems("expedition")
		"research": _toggle_modal(research_win)
		"ai": _open_settings("ai")
		"debug": _open_settings("debug")
		"menu": _toggle_modal(menu_win)
		_: _show_toast(tr_key("ui.hud.placeholder_msg").format({"name": mlabel}))

# ---- Tab build toolbar ----
func _update_bottom_menu_highlights() -> void:
	var active_id := build_bar_mode if (build_bar_panel and build_bar_panel.visible) else ""
	for mid_v in ["orders", "architect", "prefab"]:
		var mid: String = str(mid_v)
		if not menu_buttons.has(mid):
			continue
		var mb: Button = menu_buttons[mid]
		if mid == active_id:
			mb.add_theme_color_override("font_color", COL_VERMILION)
			mb.add_theme_stylebox_override("normal",
				_make_panel_style(Color(0.98, 0.90, 0.80, 0.97), COL_VERMILION, 3))
		else:
			mb.remove_theme_color_override("font_color")
			mb.remove_theme_stylebox_override("normal")

func _set_build_bar_visible(show: bool) -> void:
	if not build_bar_panel:
		return
	build_bar_panel.visible = show
	if show:
		if build_bar_mode == "":
			build_bar_mode = "architect"
		build_built_sig = ""
		_rebuild_build_bar()
		build_bar_panel.move_to_front()
	else:
		build_bar_mode = ""
	_update_bottom_menu_highlights()

func _build_categories() -> Array:
	var cats: Array = []
	var seen: Dictionary = {}
	for d in snap.get("blueprint_defs", []):
		if d is Dictionary:
			var cat := str(d.get("category", "misc"))
			if not seen.has(cat):
				seen[cat] = true
				cats.append(cat)
	return cats

func _rebuild_build_bar() -> void:
	if not build_cat_row or not build_item_row:
		return
	var defs: Array = snap.get("blueprint_defs", []) \
		if snap.get("blueprint_defs") is Array else []
	var stock_v: Dictionary = snap.get("stock", {}) if snap.get("stock") is Dictionary else {}
	var packed_bags := _stock_val(stock_v, "sleeping_bag")
	var sig := build_bar_mode + "|" + build_category + "|" \
		+ tool_mode + "|" + tool_designate_kind + "|" + tool_structure + "|" + tool_prefab + "|" \
		+ str(defs.size()) + "|" \
		+ str((snap.get("research", {}) as Dictionary).get("unlocked", []).size()
			if snap.get("research") is Dictionary else 0) + "|" \
		+ str((snap.get("prefabs", []) as Array).size()
			if snap.get("prefabs") is Array else 0) + "|" + str(packed_bags)
	if sig == build_built_sig and build_item_row.get_child_count() > 0:
		return
	build_built_sig = sig
	for ch in build_cat_row.get_children():
		build_cat_row.remove_child(ch)
		ch.queue_free()
	for ch in build_item_row.get_children():
		build_item_row.remove_child(ch)
		ch.queue_free()
	var add_item := func(label: String, tip: String, on_press: Callable, locked_flag: bool = false, active_flag: bool = false) -> void:
		var b := Button.new()
		b.text = label
		b.tooltip_text = tip
		b.focus_mode = Control.FOCUS_NONE
		if locked_flag:
			b.icon = _get_lock_icon()
			b.modulate.a = 0.55
		if active_flag:
			b.add_theme_color_override("font_color", COL_VERMILION)
			b.add_theme_stylebox_override("normal",
				_make_panel_style(Color(0.98, 0.90, 0.80, 0.97), COL_VERMILION, 3))
		b.pressed.connect(on_press)
		build_item_row.add_child(b)
	match build_bar_mode:
		"orders":
			build_cat_row.visible = false
			for kind_v in ["chop", "gather", "mine", "fetch_water", "haul", "demolish"]:
				var cap_kind: String = str(kind_v)
				add_item.call("%s %s" % [I18n.designation_icon(cap_kind),
					I18n.action_name("core:" + cap_kind)],
					tr_key("ui.s0042") + I18n.action_name("core:" + cap_kind),
					func() -> void:
						_enter_tool_mode("designate", "", "", cap_kind),
					false, tool_mode == "designate" and tool_designate_kind == cap_kind)
			add_item.call(tr_key("ui.s0043"), tr_key("ui.s0044"),
				func() -> void: _enter_tool_mode("cancel_designation", "", "", ""),
				false, tool_mode == "cancel_designation")
			add_item.call(tr_key("ui.s0045"), tr_key("ui.s0046"),
				func() -> void: _enter_tool_mode("erase", "", "", ""),
				false, tool_mode == "erase")
		"prefab":
			build_cat_row.visible = false
			for pf in snap.get("prefabs", []):
				if not (pf is Dictionary):
					continue
				var pid := str(pf.get("id", ""))
				var cap_pid := pid
				add_item.call(tr_key("ui.s0047") + I18n.structure_name(pid),
					tr_key("ui.s0048") % [int(pf.get("w", 1)), int(pf.get("h", 1))],
					func() -> void:
						tool_prefab_rot = 0
						_enter_tool_mode("prefab", "", cap_pid, ""),
					false, tool_mode == "prefab" and tool_prefab == cap_pid)
		_:
			build_cat_row.visible = true
			var cats := _build_categories()
			if not cats.is_empty() and not cats.has(build_category):
				build_category = str(cats[0])
			for cat_v in cats:
				var cat := str(cat_v)
				var b := Button.new()
				b.text = I18n.category_name(cat)
				b.focus_mode = Control.FOCUS_NONE
				if cat == build_category:
					b.add_theme_color_override("font_color", COL_VERMILION)
					b.add_theme_stylebox_override("normal",
						_make_panel_style(Color(0.98, 0.90, 0.80, 0.97), COL_VERMILION, 3))
				var cap_cat: String = cat
				b.pressed.connect(func() -> void:
					build_category = cap_cat
					build_built_sig = ""
					_rebuild_build_bar())
				build_cat_row.add_child(b)
			if build_category == "furniture" and packed_bags > 0:
				var bag_btn := Button.new()
				bag_btn.text = tr_key("ui.s0049") % packed_bags
				bag_btn.tooltip_text = tr_key("ui.s0050")
				bag_btn.focus_mode = Control.FOCUS_NONE
				bag_btn.add_theme_color_override("font_color", COL_MOSS)
				bag_btn.pressed.connect(func() -> void:
					_enter_tool_mode("deploy_sleeping_bag", "", "", ""))
				build_item_row.add_child(bag_btn)
			if build_category == "zone":
				# RW Architect > Zone extras (T-WEB-67)
				for pair in [["area", "home"], ["area", "build_roof"], ["area", "remove_roof"], ["area", "clear_snow"], ["shrink", ""], ["allowed", ""]]:
					var cap_mode := str(pair[0])
					var cap_kind := str(pair[1])
					var lbl := tr_key("area." + cap_kind) if cap_mode == "area" else (tr_key("area.shrink") if cap_mode == "shrink" else tr_key("area.allowed"))
					add_item.call(lbl, "", func() -> void:
						_enter_tool_mode(cap_mode, "", "", cap_kind), false,
						tool_mode == cap_mode and tool_designate_kind == cap_kind)
			for d in defs:
				if not (d is Dictionary):
					continue
				if not bool(d.get("unlocked", true)):
					continue  # locked/unimplemented: hidden, not greyed
				if str(d.get("category", "misc")) != build_category:
					continue
				var st := str(d.get("structure", ""))
				var cost_parts: Array[String] = []
				var needs = d.get("needs", {})
				if needs is Dictionary:
					var nk: Array = needs.keys()
					nk.sort()
					for k in nk:
						cost_parts.append("%s×%d" % [I18n.item_name(str(k)), int(needs[k])])
				var locked := not bool(d.get("unlocked", true))
				var cap_st := st
				add_item.call(I18n.structure_name(st),
					" ".join(cost_parts) + (tr_key("ui.s0051") if locked else "")
					+ (tr_key("ui.s0052") if st == "wire" else ""),
					func() -> void:
						_enter_tool_mode("blueprint", cap_st, "", ""), locked,
					tool_mode == "blueprint" and tool_structure == cap_st)
	if build_item_row.get_child_count() == 0:
		var empty := Label.new()
		empty.text = tr_key("ui.s0053")
		empty.add_theme_color_override("font_color", COL_MUTED)
		build_item_row.add_child(empty)
	if build_bar_panel:
		build_bar_panel.reset_size()

# ---- Architect Modal ----

# ---- Warehouse & production balance (spec 3.1/3.2, 6.2.6) ----
func _setup_warehouse_window(root: Control) -> void:
	warehouse_win = _make_modal("warehouse", 560.0)
	root.add_child(warehouse_win)
	var v: VBoxContainer = warehouse_win.setup_chrome(
		tr_key("ui.s0054"), true, 12, func() -> void: _hide_modal(warehouse_win))
	v.add_theme_constant_override("separation", 6)
	var scroll := ScrollContainer.new()
	scroll.custom_minimum_size = Vector2(0, 460)
	scroll.size_flags_vertical = Control.SIZE_EXPAND_FILL
	scroll.horizontal_scroll_mode = ScrollContainer.SCROLL_MODE_DISABLED
	v.add_child(scroll)
	warehouse_box = VBoxContainer.new()
	warehouse_box.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	warehouse_box.add_theme_constant_override("separation", 4)
	scroll.add_child(warehouse_box)
	var foot := Label.new()
	foot.text = tr_key("ui.s0055")
	foot.add_theme_color_override("font_color", COL_MUTED)
	v.add_child(foot)

func _open_systems(mode: String) -> void:
	sys_mode = mode
	sys_built_sig = ""
	_show_modal(sys_win)

func _setup_systems_window(root: Control) -> void:
	sys_win = _make_modal("systems", 620.0)
	root.add_child(sys_win)
	var v: VBoxContainer = sys_win.setup_chrome(
		tr_key("ui.s0056"), true, 12, func() -> void: _hide_modal(sys_win))
	v.add_theme_constant_override("separation", 6)
	sys_title = sys_win.title_label
	var tabs := HBoxContainer.new()
	tabs.add_theme_constant_override("separation", 6)
	v.add_child(tabs)
	sys_tab_btns.clear()
	for tab in [["animals", tr_key("ui.s0057")], ["wildlife", tr_key("ui.s0058")],
			["production", tr_key("ui.s0059")], ["trade", tr_key("ui.s0060")],
			["factions", tr_key("ui.s0061")], ["expedition", tr_key("ui.s0062")]]:
		var tb := Button.new()
		tb.text = tab[1]
		tb.focus_mode = Control.FOCUS_NONE
		var mode: String = tab[0]
		tb.pressed.connect(func() -> void: _open_systems(mode))
		tabs.add_child(tb)
		sys_tab_btns[mode] = tb
	var scroll := ScrollContainer.new()
	scroll.custom_minimum_size = Vector2(0, 440)
	scroll.size_flags_vertical = Control.SIZE_EXPAND_FILL
	scroll.horizontal_scroll_mode = ScrollContainer.SCROLL_MODE_DISABLED
	v.add_child(scroll)
	sys_box = VBoxContainer.new()
	sys_box.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	sys_box.add_theme_constant_override("separation", 4)
	scroll.add_child(sys_box)

func _sys_cmd(d: Dictionary) -> void:
	if not _send_json_line(d):
		_show_toast(tr_key("ui.s0063"), true)
	sys_built_sig = ""

func _sys_row(text: String, buttons: Array) -> void:
	var row := HBoxContainer.new()
	row.add_theme_constant_override("separation", 6)
	var lbl := Label.new()
	lbl.text = text
	lbl.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
	lbl.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	row.add_child(lbl)
	for bdef in buttons:
		var b := Button.new()
		b.text = str(bdef[0])
		b.focus_mode = Control.FOCUS_NONE
		var cmd: Dictionary = bdef[1]
		if bdef.size() > 2:
			b.disabled = bool(bdef[2])
		if bdef.size() > 3:
			b.tooltip_text = str(bdef[3])
		b.pressed.connect(func() -> void: _sys_cmd(cmd))
		row.add_child(b)
	sys_box.add_child(row)

# ---- Shared defensive formatters (new core fields may be absent) ----
func _item_map_text(d: Variant) -> String:
	if not (d is Dictionary) or (d as Dictionary).is_empty():
		return "—"
	var parts: Array[String] = []
	var keys: Array = (d as Dictionary).keys()
	keys.sort()
	for k in keys:
		parts.append("%s×%s" % [I18n.item_name(str(k)),
			_fmt_num((d as Dictionary)[k])])
	return "、".join(parts)

func _blocked_text(b: Variant) -> String:
	var txt := str(b) if b != null else ""
	if txt in ["", "<null>", "none"]:
		return ""
	if txt == "suspended": return tr_key("ui.s0064")
	if txt == "done": return tr_key("ui.s0065")
	if txt == "stock_reached": return tr_key("ui.s0066")
	if txt.begins_with("locked:"):
		return tr_key("ui.s0067") % I18n.tech_name(txt.substr(7))
	if txt.begins_with("missing_tool:"):
		return tr_key("ui.s0068") % I18n.item_name(txt.substr(13))
	if txt.begins_with("missing_input:"):
		return tr_key("ui.s0069") % I18n.item_name(txt.substr(14))
	if txt.begins_with("no_"):
		return tr_key("ui.s0070") % I18n.structure_name(txt.substr(3))
	return txt

# pawn.prosthetics may be ["prosthetic_arm", ...],
# [{item/kind: ...}, ...] or {arm: true, leg: ..., implant: ...}.
func _prosthetics_list(pawn: Dictionary) -> Array[String]:
	var out: Array[String] = []
	var v = pawn.get("prosthetics", null)
	if v is Array:
		for e in v:
			if e is Dictionary:
				for k in ["item", "kind", "id", "type", "name"]:
					if str(e.get(k, "")) not in ["", "<null>"]:
						out.append(str(e.get(k, "")))
						break
			elif str(e) not in ["", "<null>"]:
				out.append(str(e))
	elif v is Dictionary:
		var alias := {"arm": "prosthetic_arm", "leg": "prosthetic_leg",
			"implant": "neural_implant", "neural": "neural_implant"}
		for k in v.keys():
			var val = v[k]
			if val == null or val == false:
				continue
			if val is String and str(val) not in ["", "<null>"]:
				out.append(str(val))
			else:
				out.append(str(alias.get(str(k), str(k))))
	return out

# leader_assignment / assignments entry may be a string or a dict.
func _assignment_text(v: Variant) -> String:
	if v == null:
		return ""
	if v is Dictionary:
		var parts: Array[String] = []
		var aid := str(v.get("action_id", ""))
		if aid not in ["", "<null>"]:
			parts.append(I18n.action_name(aid))
		else:
			for k in ["task", "assignment", "group", "role", "kind"]:
				if str(v.get(k, "")) not in ["", "<null>"]:
					parts.append(I18n.work_group_name(str(v.get(k, ""))))
					break
		var reason := str(v.get("reason", ""))
		if reason not in ["", "<null>"]:
			parts.append(I18n.reason_name(reason))
		elif str(v.get("detail", "")) not in ["", "<null>"]:
			parts.append(I18n.reason_name(str(v.get("detail", ""))))
		return " ".join(parts)
	var txt := str(v)
	return "" if txt in ["", "<null>"] else I18n.work_group_name(txt)


# ---- Combat / refugee / expedition-preview / seed / tutorial ----
# Core contract (parallel core work; every field optional):
#   snap.hostiles[] {id,kind/type,name,x,y,hp,max_hp|health,weapon}
#   pawn.weapon (string id or {id/item,name,damage,range,ammo,...}),
#     fallback pawn.gear.weapon; equip cmd {type:combat,op:equip,...}
#   incidents[].preview {name,background,species,skills,traits} or
#     {pawns:[...]} or [person, ...]
#   expeditions[].map_preview {w,h,terrain[]|rows[],biome,seed,
#     resources[]/pois[]/markers[]}
#   snap.share_code / snap.world_seed; import {type:seed,op:import,code}
#   snap.tutorial {active,step/title,body/text,step_index,total,
#     steps[],done/skipped}; cmds {type:tutorial,op:skip|reset}
func _str_field(d: Dictionary, keys: Array) -> String:
	for k in keys:
		var v = d.get(k, null)
		if v != null and str(v) not in ["", "<null>"]:
			return str(v)
	return ""

func _weapon_id_of(v: Variant) -> String:
	if v is Dictionary:
		return _str_field(v, ["id", "item", "kind", "weapon", "name"])
	if v == null:
		return ""
	var txt := str(v)
	return "" if txt in ["", "<null>", "none"] else txt

# Equipped weapon display: pawn.weapon first, gear.weapon fallback.
func _weapon_detail_text(pawn: Dictionary) -> String:
	var gear: Dictionary = pawn.get("gear", {}) \
		if pawn.get("gear") is Dictionary else {}
	var v = pawn.get("weapon", null)
	if _weapon_id_of(v) == "":
		v = gear.get("weapon", null)
	var wid := _weapon_id_of(v)
	var combat := _pawn_combat(pawn)
	var cover := _cover_pct(combat.get("cover", null))
	if wid == "":
		return tr_key("ui.s0071") + ((tr_key("ui.s0072") % cover) if cover >= 0 else "")
	var out := I18n.weapon_name(wid)
	if true:
		var parts: Array[String] = []
		if v is Dictionary and v.get("damage", null) != null:
			parts.append(tr_key("ui.s0073") % _fmt_num(v.get("damage")))
		if v is Dictionary and v.get("range", null) != null:
			parts.append(tr_key("ui.s0074") % _fmt_num(v.get("range")))
		if combat.get("ammo", null) != null:
			parts.append(tr_key("ui.s0075") % _fmt_num(combat.get("ammo")))
		if combat.get("quiver", null) != null:
			parts.append(tr_key("ui.s0076") % _fmt_num(combat.get("quiver")))
		if cover >= 0:
			parts.append(tr_key("ui.s0077") % cover)
		if v is Dictionary and v.get("quality", null) != null:
			var q = v.get("quality")
			parts.append(tr_key("ui.s0078") % (str(q) if q is String
				else "%d%%" % int(round(_pct(q)))))
		if not parts.is_empty():
			out += "（" + "、".join(parts) + "）"
	return out

# ---- wires / power networks / ammo+cover / expedition detail ----
# Contract (core parallel, all optional): snap.wires[{x,y,
# network_id,powered}], power.networks[{id,gen,use,stored,cap,
# outage,wire_cells,devices,consumers}], power.wire_count,
# objects[].network_id; pawn.ammo, pawn.weapon_detail{ammo,quiver},
# pawn.combat{ammo,quiver,cover}, hostiles[].cover, reload
# {type:combat,op:reload,pawn_id}; expeditions[].party_members/
# nodes/loot/log/phase. Missing -> absent, never crash.
func _cover_pct(v: Variant) -> int:
	if v == null:
		return -1
	var n := float(v)
	return int(round(clampf(n * 100.0 if n <= 1.0 else n, 0.0, 100.0)))

func _pawn_combat(pawn: Dictionary) -> Dictionary:
	var wd: Dictionary = pawn.get("weapon_detail", {}) \
		if pawn.get("weapon_detail") is Dictionary else {}
	var cb: Dictionary = pawn.get("combat", {}) \
		if pawn.get("combat") is Dictionary else {}
	var gear: Dictionary = pawn.get("gear", {}) \
		if pawn.get("gear") is Dictionary else {}
	var w = pawn.get("weapon", null)
	if _weapon_id_of(w) == "":
		w = gear.get("weapon", null)
	var wo: Dictionary = w if w is Dictionary else {}
	var ammo = pawn.get("ammo", null)
	if ammo == null: ammo = wd.get("ammo", null)
	if ammo == null: ammo = cb.get("ammo", null)
	if ammo == null: ammo = wo.get("ammo", null)
	var quiver = wd.get("quiver", null)
	if quiver == null: quiver = cb.get("quiver", null)
	if quiver == null: quiver = pawn.get("quiver", null)
	if quiver == null: quiver = wo.get("quiver", null)
	var cover = cb.get("cover", null)
	if cover == null: cover = pawn.get("cover", null)
	if cover == null: cover = wd.get("cover", null)
	return {"ammo": ammo, "quiver": quiver, "cover": cover}

func _power_networks() -> Array:
	var pw = snap.get("power", null)
	if pw is Dictionary and pw.get("networks") is Array:
		return pw.get("networks")
	return []

func _network_by_id(nid: Variant) -> Dictionary:
	for n in _power_networks():
		if n is Dictionary and str(n.get("id", "")) == str(nid):
			return n
	return {}

func _object_network_text(o: Dictionary) -> String:
	if not POWER_OBJ_KINDS.has(int(o.get("kind", 0))):
		return ""
	var wire: Dictionary = {}
	var wires = snap.get("wires", [])
	if wires is Array:
		for w in wires:
			if w is Dictionary and int(w.get("x", -999)) == int(o.get("x", -1)) \
					and int(w.get("y", -999)) == int(o.get("y", -1)):
				wire = w
				break
	var nid = o.get("network_id", wire.get("network_id", null))
	if nid == null and o.get("powered", null) == null and wire.is_empty():
		return ""
	var net := _network_by_id(nid) if nid != null else {}
	var powered = o.get("powered", wire.get("powered", null))
	if powered == null and not net.is_empty():
		powered = not bool(net.get("outage", false))
	if powered != null and not bool(powered) and not net.is_empty() \
			and int(net.get("wire_cells", 0)) == 0 \
			and int(net.get("gen", 0)) == 0 \
			and int(net.get("cap", 0)) == 0:
		return tr_key("ui.s0079")
	var txt := tr_key("ui.s0080") % [
		(tr_key("ui.s0081") % (int(nid) + 1)) if nid != null else tr_key("ui.s0082"),
		"—" if powered == null else (tr_key("ui.s0083") if bool(powered) else tr_key("ui.s0084"))]
	if not net.is_empty():
		txt += tr_key("ui.s0085") % [
			int(net.get("gen", 0)), int(net.get("use", 0)),
			int(net.get("stored", 0)), int(net.get("cap", 0)),
			_fmt_num(net.get("wire_cells", null)),
			_fmt_num(net.get("devices", null)),
			_fmt_num(net.get("consumers", null)),
			tr_key("ui.s0086") if bool(net.get("outage", false)) else ""]
	return txt

func _exp_party_members(e: Dictionary) -> Array:
	if e.get("party_members") is Array:
		return e.get("party_members")
	var mp = e.get("map_preview", null)
	if mp is Dictionary:
		if mp.get("members") is Array:
			return mp.get("members")
		if mp.get("party") is Array:
			return mp.get("party")
	return []

func _exp_nodes(e: Dictionary) -> Array:
	if e.get("nodes") is Array and not (e.get("nodes") as Array).is_empty():
		return e.get("nodes")
	var mp = e.get("map_preview", null)
	if mp is Dictionary and mp.get("resources") is Array:
		return mp.get("resources")
	return []

func _exp_action_zh(a: Variant) -> String:
	var key := str(a)
	return str({"move": tr_key("ui.s0020"), "moving": tr_key("ui.s0020"), "travel": tr_key("ui.s0087"),
		"gather": tr_key("ui.s0088"), "gathering": tr_key("ui.s0088"), "mine": tr_key("ui.s0089"),
		"chop": tr_key("ui.s0090"), "haul": tr_key("ui.s0091"), "eat": tr_key("ui.s0092"),
		"sleep": tr_key("ui.s0093"), "rest": tr_key("ui.s0094"), "return": tr_key("ui.s0095"),
		"returning": tr_key("ui.s0095"), "idle": tr_key("ui.s0096"), "explore": tr_key("ui.s0097"),
		"exploring": tr_key("ui.s0097"), "fight": tr_key("ui.s0098"), "flee": tr_key("ui.s0099"),
		"load": tr_key("ui.s0100"), "unload": tr_key("ui.s0101")}.get(key,
		I18n.action_name(key) if key != "" else tr_key("ui.s0096")))

func _exp_phase_zh(e: Dictionary) -> String:
	var phase := str(e.get("phase", e.get("status", "")))
	return str({"travelling": tr_key("ui.s0102"), "traveling": tr_key("ui.s0102"),
		"exploring": tr_key("ui.s0103"), "gathering": tr_key("ui.s0104"),
		"working": tr_key("ui.s0105"), "returning": tr_key("ui.s0106"),
		"completed": tr_key("ui.s0065"), "recalled": tr_key("ui.s0107"),
		"cancelled": tr_key("ui.s0108"), "pending": tr_key("ui.s0109"),
		"active": tr_key("ui.s0110"), "arrived": tr_key("ui.s0111")}.get(phase, phase))

func _exp_detail_lines(e: Dictionary) -> Array[String]:
	var lines: Array[String] = []
	lines.append(tr_key("ui.s0112") % _exp_phase_zh(e))
	var members := _exp_party_members(e)
	for m in members:
		if not (m is Dictionary):
			continue
		var line := "● %s（%s,%s）%s" % [
			str(m.get("name", "#" + str(m.get("pawn_id", "?")))),
			_fmt_num(m.get("x", null)), _fmt_num(m.get("y", null)),
			_exp_action_zh(m.get("action", ""))]
		if m.get("target_x", null) != null:
			line += " → (%s,%s)" % [_fmt_num(m.get("target_x")),
				_fmt_num(m.get("target_y"))]
		if str(m.get("carrying", "")) not in ["", "<null>"]:
			line += tr_key("ui.s0113") % I18n.item_name(str(m.get("carrying")))
		if m.get("hunger", null) != null:
			line += tr_key("ui.s0114") % int(round(float(m.get("hunger"))))
		if m.get("sleep", null) != null:
			line += tr_key("ui.s0115") % int(round(float(m.get("sleep"))))
		lines.append(line)
	var node_parts: Array[String] = []
	for nd in _exp_nodes(e):
		if nd is Dictionary:
			node_parts.append(tr_key("ui.s0116") % [
				I18n.item_name(str(nd.get("kind", nd.get("item", tr_key("ui.s0117"))))),
				_fmt_num(nd.get("x", null)), _fmt_num(nd.get("y", null)),
				_fmt_num(nd.get("quantity", nd.get("count", null)))])
	if not node_parts.is_empty():
		lines.append(tr_key("ui.s0118") + "、".join(node_parts))
	var loot_parts: Array[String] = []
	var loot = e.get("loot", null)
	if loot is Dictionary:
		var lk: Array = loot.keys()
		lk.sort()
		for k in lk:
			if int(loot[k]) > 0:
				loot_parts.append("%s×%d" % [I18n.item_name(str(k)), int(loot[k])])
	elif loot is Array:
		for it in loot:
			if it is Dictionary:
				loot_parts.append("%s×%s" % [
					I18n.item_name(str(it.get("item", it.get("kind", "")))),
					_fmt_num(it.get("count", it.get("quantity", 1)))])
			elif str(it) != "":
				loot_parts.append(I18n.item_name(str(it)))
	lines.append(tr_key("ui.s0119") + ("、".join(loot_parts)
		if not loot_parts.is_empty() else tr_key("ui.s0120")))
	var log = e.get("log", null)
	if log is Array and not (log as Array).is_empty():
		lines.append(tr_key("ui.s0121"))
		var start := maxi(0, (log as Array).size() - 5)
		for i in range((log as Array).size() - 1, start - 1, -1):
			var le = log[i]
			if le is Dictionary:
				var who := ""
				if le.get("pawn_id", null) != null:
					var q := _find_pawn(int(le.get("pawn_id")))
					who = str(q.get("name", "#" + str(le.get("pawn_id")))) \
						if not q.is_empty() else "#" + str(le.get("pawn_id"))
				lines.append("tick %s %s %s%s" % [
					_fmt_num(le.get("tick", null)), who,
					_exp_action_zh(le.get("action", ""))
						if str(le.get("action", "")) != "" else "",
					("：" + str(le.get("text"))) \
						if str(le.get("text", "")) not in ["", "<null>"] else ""])
	return lines

# Wires under objects: centre dot + segment toward each connected
# neighbour (wire cell, or object on the same network). Powered
# bright amber, unpowered dark brown-grey.
func _draw_wires(x0: int, y0: int, x1: int, y1: int) -> void:
	var wires = snap.get("wires", [])
	if not (wires is Array) or (wires as Array).is_empty():
		return
	var wire_map: Dictionary = {}
	for w in wires:
		if w is Dictionary:
			wire_map[Vector2i(int(w.get("x", 0)), int(w.get("y", 0)))] = w
	for w in wires:
		if not (w is Dictionary):
			continue
		var wx: float = int(w.get("x", 0))
		var wy: float = int(w.get("y", 0))
		if wx < x0 - 1 or wx > x1 + 1 or wy < y0 - 1 or wy > y1 + 1:
			continue
		var centre := Vector2(wx + 0.5, wy + 0.5) * TILE
		var on := bool(w.get("powered", true))
		var col := Color(1.0, 0.72, 0.28, 0.95) if on \
			else Color(0.30, 0.26, 0.21, 0.9)
		var linked := false
		for d in [Vector2i(1, 0), Vector2i(-1, 0),
				Vector2i(0, 1), Vector2i(0, -1)]:
			var nk: Vector2i = Vector2i(wx, wy) + d
			var to_wire := wire_map.has(nk)
			var to_obj := net_objs.has(nk) and w.get("network_id", null) != null \
				and str(net_objs[nk]) == str(w.get("network_id"))
			if not to_wire and not to_obj:
				continue
			linked = true
			draw_line(centre, centre + Vector2(d) * TILE * 0.5,
				col, maxf(2.0, TILE * 0.13), true)
		if on:
			draw_circle(centre, maxf(3.0, TILE * 0.24),
				Color(1.0, 0.84, 0.37, 0.25))
		draw_circle(centre, maxf(2.0, TILE * (0.11 if linked else 0.16)),
			Color(1.0, 0.84, 0.37) if on else Color(0.35, 0.29, 0.23))


func _hostile_name_text(h: Dictionary) -> String:
	var nm := _str_field(h, ["name"])
	if nm != "":
		return nm
	var kind := _str_field(h, ["kind", "type", "species"])
	return I18n.hostile_name(kind) if kind != "" else tr_key("ui.s0122")

# HP fraction 0..1, or -1 when core sends no usable health field.
func _hostile_hp_frac(h: Dictionary) -> float:
	var hp = h.get("hp", h.get("health_points", null))
	var max_hp = h.get("max_hp", h.get("hp_max", null))
	if hp != null and max_hp != null and float(max_hp) > 0.0:
		return clampf(float(hp) / float(max_hp), 0.0, 1.0)
	var health = h.get("health", null)
	if health is Dictionary:
		var pct := _pct(health.get("overall", null))
		return pct / 100.0 if pct >= 0.0 else -1.0
	if health != null:
		var pct2 := _pct(health)
		return pct2 / 100.0 if pct2 >= 0.0 else -1.0
	if hp != null:
		var pct3 := _pct(hp)
		return pct3 / 100.0 if pct3 >= 0.0 else -1.0
	return -1.0

func _skills_preview_text(skills: Variant) -> String:
	if not (skills is Dictionary) or (skills as Dictionary).is_empty():
		return ""
	var rows: Array = []  # [level, text]
	for sid in (skills as Dictionary).keys():
		var info = skills[sid]
		var lv := 0
		var pas := 0
		if info is Dictionary:
			lv = int(info.get("level", 0))
			pas = int(info.get("passion", 0))
		elif info != null:
			lv = int(info)
		var sym := "★" if pas >= 2 else ("☆" if pas == 1 else "")
		rows.append([lv, "%s %d%s" % [I18n.skill_name(str(sid)), lv, sym]])
	rows.sort_custom(func(a: Array, b: Array) -> bool:
		return int(a[0]) > int(b[0]))
	var parts: Array[String] = []
	for i in range(mini(rows.size(), 5)):
		parts.append(str(rows[i][1]))
	return "、".join(parts)

func _preview_person_text(person: Dictionary) -> String:
	var lines: Array[String] = []
	var head: Array[String] = []
	var nm := _str_field(person, ["name"])
	if nm != "":
		head.append("「%s」" % nm)
	var bg := _str_field(person, ["background"])
	if bg != "":
		head.append(tr_key("ui.s0123") % I18n.background_name(bg))
	var sp := _str_field(person, ["species"])
	if sp != "" and sp != "Human":
		head.append(I18n.species_name(sp))
	if person.get("age", null) != null:
		head.append(tr_key("ui.s0124") % _fmt_num(person.get("age")))
	var pers := _str_field(person, ["personality"])
	if pers != "":
		head.append(pers)
	if not head.is_empty():
		lines.append(" · ".join(head))
	var sk := _skills_preview_text(person.get("skills", null))
	if sk != "":
		lines.append(tr_key("ui.s0125") + sk)
	var traits = person.get("traits", null)
	if traits is Array and not (traits as Array).is_empty():
		var tnames: Array[String] = []
		for t in traits:
			if t is Dictionary:
				var tid := _str_field(t, ["id", "kind", "name"])
				if tid != "":
					tnames.append(I18n.trait_name(tid))
			elif str(t) not in ["", "<null>"]:
				tnames.append(I18n.trait_name(str(t)))
		if not tnames.is_empty():
			lines.append(tr_key("ui.s0126") + "、".join(tnames))
	return "\n".join(lines)

# incidents[].preview -> multi-line card detail ("" when absent).
func _incident_preview_text(preview: Variant) -> String:
	if preview is Array:
		var blocks: Array[String] = []
		for person in preview:
			if person is Dictionary:
				var txt := _preview_person_text(person)
				if txt != "":
					blocks.append(txt)
		return "\n".join(blocks)
	if preview is Dictionary:
		for key in ["pawns", "people", "members", "refugees"]:
			if preview.get(key) is Array:
				return _incident_preview_text(preview.get(key))
		return _preview_person_text(preview)
	return ""

# [share_code, world_seed] as display strings ("" when core omits).
func _seed_values() -> Array:
	var code := ""
	var seed := ""
	if snap.get("share_code", null) != null:
		code = str(snap.get("share_code"))
	if snap.get("world_seed", null) != null:
		seed = str(snap.get("world_seed"))
	var world = snap.get("world", null)
	if world is Dictionary:
		if code == "" and world.get("share_code", null) != null:
			code = str(world.get("share_code"))
		if seed == "" and world.get("seed", null) != null:
			seed = str(world.get("seed"))
	if code in ["<null>"]:
		code = ""
	if seed in ["<null>"]:
		seed = ""
	return [code, seed]

func _refresh_seed_section() -> void:
	if not lbl_seed_code:
		return
	var vals := _seed_values()
	var code := str(vals[0])
	var seed := str(vals[1])
	if code == "" and seed == "":
		lbl_seed_code.text = tr_key("ui.s0127")
	else:
		var lines: Array[String] = []
		if seed != "":
			lines.append(tr_key("ui.s0128") % seed)
		if code != "":
			lines.append(tr_key("ui.s0129") % code)
		lbl_seed_code.text = "\n".join(lines)
	if btn_seed_copy:
		btn_seed_copy.disabled = code == "" and seed == ""
	if btn_seed_import:
		btn_seed_import.disabled = not live_connected

func _refresh_tutorial() -> void:
	if not tutorial_panel:
		return
	if tutorial_dismissed:
		tutorial_panel.visible = false
		return
	var tut = snap.get("tutorial", null)
	if not (tut is Dictionary) or (tut as Dictionary).is_empty() \
			or (main_menu_overlay and main_menu_overlay.visible):
		tutorial_panel.visible = false
		return
	var t: Dictionary = tut
	var done := bool(t.get("done", false)) \
		or bool(t.get("completed", false)) \
		or bool(t.get("skipped", false)) \
		or tutorial_local_state == "skipped" \
		or (t.has("active") and not bool(t.get("active", true)))
	# Current step may be inline or steps[step_index].
	var step: Dictionary = {}
	var steps = t.get("steps", null)
	var idx := int(t.get("step_index", t.get("index",
		t.get("current_step", 0))))
	if steps is Array and idx >= 0 and idx < (steps as Array).size() \
			and steps[idx] is Dictionary:
		step = steps[idx]
	var title := _str_field(t, ["title", "step_title", "name"])
	if title == "":
		title = _str_field(step, ["title", "name", "id"])
	var body := _str_field(t, ["body", "text", "hint", "description"])
	if body == "":
		body = _str_field(step, ["body", "text", "hint", "description"])
	tutorial_panel.visible = true
	if done:
		lbl_tutorial_title.text = tr_key("ui.s0130")
		lbl_tutorial_body.text = tr_key("ui.s0131")
		lbl_tutorial_progress.text = ""
	else:
		lbl_tutorial_title.text = tr_key("ui.s0034") + (("：" + title)
			if title != "" else "")
		lbl_tutorial_body.text = body if body != "" \
			else tr_key("ui.s0132")
		var total := int(t.get("total", t.get("step_count",
			(steps as Array).size() if steps is Array else 0)))
		if total > 0:
			lbl_tutorial_progress.text = tr_key("ui.s0133") % [
				clampi(idx + 1, 1, total), total]
			# quantity quest progress (collect/build goals)
			var target := int(step.get("target", 0))
			if target > 1:
				lbl_tutorial_progress.text += "　%d/%d" % [
					mini(int(step.get("progress", 0)), target),
					target]
		elif t.get("progress", null) != null:
			lbl_tutorial_progress.text = tr_key("ui.s0134") % int(round(
				_pct(t.get("progress"))))
		else:
			lbl_tutorial_progress.text = ""
	if btn_tutorial_skip:
		if done:
			btn_tutorial_skip.text = tr_key("ui.s0036")
			btn_tutorial_skip.disabled = false
		else:
			btn_tutorial_skip.text = tr_key("ui.s0035")
			btn_tutorial_skip.disabled = not live_connected
	if btn_tutorial_reset:
		btn_tutorial_reset.disabled = not live_connected

# map_preview -> [Texture2D|null, caption]. Terrain codes share
# TERRAIN_COLORS; char rows and marker points are also accepted.
func _map_preview_texture(preview: Variant, exp: Dictionary = {}) -> Array:
	var caption_parts: Array[String] = []
	var grid: Array = []  # rows of Color
	var markers: Array = []
	var mw := 0
	var mh := 0
	if preview is Dictionary:
		var pv: Dictionary = preview
		var pname := _str_field(pv, ["name"])
		if pname != "":
			caption_parts.append(pname)
		var biome := _str_field(pv, ["biome"])
		if biome != "":
			caption_parts.append(tr_key("ui.s0135") % I18n.biome_name(biome))
		if pv.get("seed", null) != null:
			caption_parts.append(tr_key("ui.s0136") % str(pv.get("seed")))
		for key in ["resources", "pois", "markers", "objects"]:
			if pv.get(key) is Array:
				markers.append_array(pv.get(key))
		var rows = pv.get("rows", null)
		var flat = pv.get("terrain", pv.get("tiles",
			pv.get("codes", null)))
		mw = int(pv.get("w", pv.get("width", 0)))
		mh = int(pv.get("h", pv.get("height", 0)))
		if rows is Array and not (rows as Array).is_empty():
			preview = rows
		elif flat is Array and mw > 0 and mh > 0:
			for y in range(mini(mh, 512)):
				var row: Array = []
				for x in range(mini(mw, 512)):
					var ci := y * mw + x
					var code := int(flat[ci]) \
						if ci < (flat as Array).size() else 0
					row.append(TERRAIN_COLORS.get(code,
						Color(0.45, 0.50, 0.40)))
				grid.append(row)
	elif preview is Array:
		pass
	else:
		return [null, ""]
	if grid.is_empty() and preview is Array:
		var char_colors := {
			".": TERRAIN_COLORS[0], ",": TERRAIN_COLORS[1],
			"#": Color(0.45, 0.42, 0.40), "~": TERRAIN_COLORS[5],
			"W": TERRAIN_COLORS[6], "T": Color(0.20, 0.38, 0.20),
			"^": Color(0.55, 0.50, 0.48), "*": Color(0.88, 0.72, 0.24),
			"s": TERRAIN_COLORS[4], " ": TERRAIN_COLORS[0],
		}
		for r in preview:
			var row2: Array = []
			if r is String:
				for i in range(mini((r as String).length(), 512)):
					row2.append(char_colors.get(r[i],
						Color(0.45, 0.50, 0.40)))
			elif r is Array:
				for code_v in r:
					if row2.size() >= 512:
						break
					row2.append(TERRAIN_COLORS.get(int(code_v),
						Color(0.45, 0.50, 0.40)))
			if not row2.is_empty():
				grid.append(row2)
			if grid.size() >= 512:
				break
	if grid.is_empty():
		return [null, "　".join(caption_parts)]
	mh = grid.size()
	mw = 0
	for row3 in grid:
		mw = maxi(mw, (row3 as Array).size())
	if mw <= 0:
		return [null, "　".join(caption_parts)]
	var img := Image.create(mw, mh, false, Image.FORMAT_RGB8)
	for y in range(mh):
		for x in range(mw):
			var row4: Array = grid[y]
			img.set_pixel(x, y, row4[x] if x < row4.size()
				else Color(0.45, 0.50, 0.40))
	var res_names: Array[String] = []
	for mk in markers:
		if not (mk is Dictionary):
			continue
		var mx := int(mk.get("x", -1))
		var my := int(mk.get("y", -1))
		var mkind := _str_field(mk, ["kind", "type", "item", "label"])
		var mkind_zh := str({"camp": tr_key("ui.s0137"), "home": tr_key("ui.s0137"),
			"landing": tr_key("ui.s0138"), "poi": tr_key("ui.s0139"),
			"ruin": tr_key("ui.s0140"), "ruins": tr_key("ui.s0140")}.get(mkind,
			I18n.item_name(mkind)))
		if mkind != "" and not res_names.has(mkind_zh):
			res_names.append(mkind_zh)
		if mx < 0 or my < 0 or mx >= mw or my >= mh:
			continue
		var mcol := Color(0.88, 0.72, 0.24)
		if mkind in ["camp", "home", "landing"]:
			mcol = COL_MOSS
		elif mkind.contains("hostile") or mkind.contains("raid"):
			mcol = COL_VERMILION
		elif mkind.contains("poi") or mkind.contains("ruin"):
			mcol = Color(0.98, 0.55, 0.30)
		img.set_pixel(mx, my, mcol)
	# Expedition live state: nodes (remaining qty), each party
	# member as a distinct 2x2 block, party average ring pixel.
	if not exp.is_empty():
		var node_parts: Array[String] = []
		for nd in _exp_nodes(exp):
			if not (nd is Dictionary):
				continue
			var nx := int(nd.get("x", -1))
			var ny := int(nd.get("y", -1))
			var qty = nd.get("quantity", nd.get("count", null))
			node_parts.append(tr_key("ui.s0141") % [
				I18n.item_name(str(nd.get("kind", nd.get("item", tr_key("ui.s0117"))))),
				_fmt_num(qty)])
			if nx >= 0 and ny >= 0 and nx < mw and ny < mh:
				img.set_pixel(nx, ny, Color(0.45, 0.42, 0.36)
					if qty != null and int(qty) <= 0
					else Color(1.0, 0.72, 0.30))
		if not node_parts.is_empty():
			caption_parts.append(tr_key("ui.s0142") + "、".join(node_parts))
		var mp2 = exp.get("map_preview", null)
		if mp2 is Dictionary and mp2.get("party") is Dictionary:
			var pp: Dictionary = mp2.get("party")
			var px := int(pp.get("x", -1))
			var py := int(pp.get("y", -1))
			if px >= 0 and py >= 0 and px < mw and py < mh:
				img.set_pixel(px, py, Color(0.98, 0.95, 0.92))
			caption_parts.append(tr_key("ui.s0143") % [
				_fmt_num(pp.get("x", null)), _fmt_num(pp.get("y", null))])
		var member_cols := [Color(0.78, 0.35, 0.27),
			Color(0.24, 0.49, 0.69), Color(0.42, 0.56, 0.39),
			Color(0.73, 0.50, 0.18), Color(0.48, 0.37, 0.66)]
		var mi := 0
		for m in _exp_party_members(exp):
			if m is Dictionary:
				var mx2 := int(m.get("x", -1))
				var my2 := int(m.get("y", -1))
				if mx2 >= 0 and my2 >= 0 and mx2 < mw and my2 < mh:
					var mc: Color = member_cols[mi % member_cols.size()]
					for oy2 in range(2):
						for ox2 in range(2):
							if mx2 + ox2 < mw and my2 + oy2 < mh:
								img.set_pixel(mx2 + ox2, my2 + oy2, mc)
				caption_parts.append("● %s·%s" % [
					str(m.get("name", "#" + str(m.get("pawn_id", "?")))),
					_exp_action_zh(m.get("action", ""))])
			mi += 1
	caption_parts.append("%d×%d" % [mw, mh])
	if not res_names.is_empty():
		caption_parts.append(tr_key("ui.s0144") + "、".join(res_names))
	return [ImageTexture.create_from_image(img),
		"　".join(caption_parts)]

# Append a map_preview mini-map (texture + caption) to sys_box.
func _add_map_preview_row(preview: Variant, label: String, exp: Dictionary = {}) -> void:
	var built := _map_preview_texture(preview, exp)
	var tex: Texture2D = built[0]
	var caption := str(built[1])
	if tex == null and caption == "":
		return
	var row := HBoxContainer.new()
	row.add_theme_constant_override("separation", 8)
	var rect := TextureRect.new()
	rect.custom_minimum_size = Vector2(168, 126)
	rect.expand_mode = TextureRect.EXPAND_IGNORE_SIZE
	rect.stretch_mode = TextureRect.STRETCH_KEEP_ASPECT_CENTERED
	rect.texture_filter = CanvasItem.TEXTURE_FILTER_NEAREST
	rect.texture = tex
	row.add_child(rect)
	var lbl := Label.new()
	lbl.text = label + (("\n" + caption) if caption != "" else "")
	lbl.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
	lbl.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	row.add_child(lbl)
	sys_box.add_child(row)

func _item_category_id(item_id: String) -> String:
	if item_id in ["raw_water", "clean_water", "food", "preserved_food", "potato", "rice", "egg", "milk", "meat", "meal", "cheese", "beer"]:
		return "food"
	if item_id in ["wool", "leather", "cloth", "clothing", "leather_clothing"]:
		return "textile"
	if item_id in ["herb", "medicine", "advanced_medicine", "prosthetic_arm", "prosthetic_leg", "neural_implant"]:
		return "medical"
	if item_id in ["club", "bow", "arrow"]:
		return "combat"
	return "material"

func _item_category_label(cat: String) -> String:
	return str({
		"all": tr_key("ui.s0145"),
		"food": tr_key("ui.s0146"),
		"material": tr_key("ui.s0147"),
		"textile": tr_key("ui.s0148"),
		"medical": tr_key("ui.s0149"),
		"combat": tr_key("ui.s0150"),
	}.get(cat, cat))

func _make_info_banner() -> Array:
	var panel := PanelContainer.new()
	panel.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	var fsb := StyleBoxFlat.new()
	fsb.bg_color = Color(0.93, 0.90, 0.84, 0.95)
	fsb.border_color = Color(0.65, 0.58, 0.48, 0.80)
	fsb.set_border_width_all(1)
	fsb.set_corner_radius_all(4)
	fsb.content_margin_left = 10
	fsb.content_margin_right = 10
	fsb.content_margin_top = 6
	fsb.content_margin_bottom = 6
	panel.add_theme_stylebox_override("panel", fsb)
	var vbox := VBoxContainer.new()
	vbox.add_theme_constant_override("separation", 5)
	panel.add_child(vbox)
	return [panel, vbox]

func _sys_section_title(text: String) -> void:
	var lbl := Label.new()
	lbl.text = text
	lbl.add_theme_color_override("font_color", COL_VERMILION)
	lbl.add_theme_font_size_override("font_size", clampi(content_font_size + 1, 13, 22))
	sys_box.add_child(lbl)

func _recipe_category(r: Dictionary) -> String:
	var rid := str(r.get("id", ""))
	if rid in ["purify_water", "preserve_food", "cook_meal", "make_cheese", "cook_potato_meal", "cook_rice_meal"]:
		return "food"
	if rid in ["weave_cloth", "tailor_clothing", "make_leather_clothing"]:
		return "textile"
	if rid in ["make_medicine", "make_advanced_medicine", "make_prosthetic_arm", "make_prosthetic_leg", "make_neural_implant"]:
		return "medical"
	if rid in ["make_club", "make_bow", "make_arrows"]:
		return "combat"
	var prods = r.get("produces", {})
	if prods is Dictionary:
		for pk in prods.keys():
			var ks := str(pk)
			if ks in ["clean_water", "food", "preserved_food", "meal", "cheese"]:
				return "food"
			if ks in ["cloth", "clothing", "leather_clothing"]:
				return "textile"
			if ks in ["medicine", "advanced_medicine", "prosthetic_arm", "prosthetic_leg", "neural_implant"]:
				return "medical"
			if ks in ["club", "bow", "arrow"]:
				return "combat"
	return "material"

func _recipe_icon_tex(r: Dictionary) -> Texture2D:
	var prods = r.get("produces", {})
	if prods is Dictionary:
		for pk in prods.keys():
			var ks := str(pk)
			if item_textures.has(ks):
				return item_textures[ks]
	var tname := str(r.get("tool", ""))
	if tname not in ["", "<null>"] and item_textures.has(tname):
		return item_textures[tname]
	var cons = r.get("consumes", {})
	if cons is Dictionary:
		for ck in cons.keys():
			var cks := str(ck)
			if item_textures.has(cks):
				return item_textures[cks]
	return null

func _make_table_panel() -> Array:
	var panel := PanelContainer.new()
	panel.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	var sb := StyleBoxFlat.new()
	sb.bg_color = Color(0.97, 0.95, 0.90, 0.98)
	sb.border_color = Color(0.55, 0.48, 0.39, 0.90)
	sb.set_border_width_all(1)
	sb.set_corner_radius_all(4)
	panel.add_theme_stylebox_override("panel", sb)
	var vbox := VBoxContainer.new()
	vbox.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	vbox.add_theme_constant_override("separation", 0)
	panel.add_child(vbox)
	return [panel, vbox]

func _style_filter_btn(b: Button, active: bool) -> void:
	var sb := StyleBoxFlat.new()
	if active:
		sb.bg_color = COL_VERMILION
		sb.border_color = Color(0.46, 0.19, 0.12, 1.0)
		b.add_theme_color_override("font_color", Color(0.99, 0.97, 0.92))
		b.add_theme_color_override("font_hover_color", Color(0.99, 0.97, 0.92))
		b.add_theme_color_override("font_pressed_color", Color(0.99, 0.97, 0.92))
	else:
		sb.bg_color = Color(0.94, 0.91, 0.84, 0.95)
		sb.border_color = Color(0.62, 0.54, 0.44, 0.85)
		b.add_theme_color_override("font_color", COL_INK)
	sb.set_border_width_all(1)
	sb.set_corner_radius_all(4)
	sb.content_margin_left = 10
	sb.content_margin_right = 10
	sb.content_margin_top = 4
	sb.content_margin_bottom = 4
	b.add_theme_stylebox_override("normal", sb)
	if not active:
		var sbh := sb.duplicate() as StyleBoxFlat
		sbh.bg_color = Color(0.90, 0.85, 0.76, 1.0)
		b.add_theme_stylebox_override("hover", sbh)
	else:
		b.add_theme_stylebox_override("hover", sb)

func _add_grid_row(parent: VBoxContainer, cells: Array, is_header: bool, row_idx: int, dimmed: bool = false) -> void:
	var row_panel := PanelContainer.new()
	row_panel.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	if dimmed and not is_header:
		row_panel.modulate.a = 0.55
	var rsb := StyleBoxFlat.new()
	if is_header:
		rsb.bg_color = Color(0.86, 0.81, 0.72, 0.96)
		rsb.border_color = Color(0.55, 0.48, 0.39, 0.95)
		rsb.border_width_bottom = 2
	else:
		rsb.bg_color = Color(0.97, 0.95, 0.90, 0.96) if row_idx % 2 == 0 else Color(0.92, 0.89, 0.82, 0.96)
		rsb.border_color = Color(0.76, 0.70, 0.60, 0.85)
		rsb.border_width_bottom = 1
	rsb.content_margin_left = 2
	rsb.content_margin_right = 2
	rsb.content_margin_top = 0
	rsb.content_margin_bottom = 0
	row_panel.add_theme_stylebox_override("panel", rsb)

	var hbox := HBoxContainer.new()
	hbox.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	hbox.add_theme_constant_override("separation", 0)
	row_panel.add_child(hbox)

	var text_col_default := Color(0.28, 0.22, 0.16) if is_header else (Color(0.45, 0.42, 0.38, 0.88) if dimmed else COL_INK)
	for ci in range(cells.size()):
		if ci > 0:
			var div := ColorRect.new()
			div.color = Color(0.70, 0.63, 0.53, 0.75) if is_header else Color(0.74, 0.68, 0.58, 0.70)
			div.custom_minimum_size = Vector2(1, 0)
			div.size_flags_vertical = Control.SIZE_EXPAND_FILL
			hbox.add_child(div)
		var spec: Dictionary = cells[ci]
		var margin := MarginContainer.new()
		margin.add_theme_constant_override("margin_left", 7)
		margin.add_theme_constant_override("margin_right", 7)
		margin.add_theme_constant_override("margin_top", 5 if is_header else 4)
		margin.add_theme_constant_override("margin_bottom", 5 if is_header else 4)
		var min_w := float(spec.get("min_w", 64))
		if min_w > 0.0:
			margin.custom_minimum_size = Vector2(min_w, 0)
		if bool(spec.get("expand", false)):
			margin.size_flags_horizontal = Control.SIZE_EXPAND_FILL
			margin.size_flags_stretch_ratio = float(spec.get("ratio", 1.0))

		if spec.has("buttons"):
			var bh := HBoxContainer.new()
			bh.add_theme_constant_override("separation", 4)
			bh.alignment = BoxContainer.ALIGNMENT_CENTER
			bh.size_flags_vertical = Control.SIZE_SHRINK_CENTER
			var btns: Array = spec["buttons"]
			for bspec in btns:
				var b := Button.new()
				b.text = str(bspec[0])
				b.focus_mode = Control.FOCUS_NONE
				b.add_theme_font_size_override("font_size", clampi(content_font_size - 1, 11, 20))
				if bspec.size() >= 3 and bool(bspec[2]):
					b.disabled = true
				if bspec.size() >= 4 and str(bspec[3]) != "":
					b.tooltip_text = str(bspec[3])
				var action = bspec[1]
				if action is Callable:
					var cb_fn: Callable = action
					b.pressed.connect(func() -> void:
						cb_fn.call()
						sys_built_sig = "")
				else:
					var payload: Dictionary = action
					b.pressed.connect(func() -> void:
						_sys_cmd(payload))
				bh.add_child(b)
			margin.add_child(bh)
		elif spec.has("progress"):
			var pr: Dictionary = spec["progress"]
			var pv := VBoxContainer.new()
			pv.add_theme_constant_override("separation", 3)
			pv.size_flags_horizontal = Control.SIZE_EXPAND_FILL
			pv.size_flags_vertical = Control.SIZE_SHRINK_CENTER
			var pcol: Color = pr.get("color", Color(0.357, 0.498, 0.651))
			var pb := _make_bar(pcol)
			pb.max_value = maxf(float(pr.get("max", 1.0)), 1.0)
			pb.value = clampf(float(pr.get("val", 0.0)), 0.0, pb.max_value)
			pb.custom_minimum_size = Vector2(0, 8)
			var pbg := StyleBoxFlat.new()
			pbg.bg_color = Color(0.867, 0.831, 0.773)
			pbg.set_corner_radius_all(4)
			pb.add_theme_stylebox_override("background", pbg)
			pv.add_child(pb)
			var plbl := Label.new()
			plbl.text = str(pr.get("text", ""))
			plbl.add_theme_font_size_override("font_size", clampi(content_font_size - 2, 11, 18))
			plbl.add_theme_color_override("font_color", COL_MUTED)
			plbl.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER if bool(spec.get("center", false)) else HORIZONTAL_ALIGNMENT_LEFT
			pv.add_child(plbl)
			margin.add_child(pv)
		elif spec.has("io_maps"):
			var io: Dictionary = spec["io_maps"]
			var flow := HFlowContainer.new()
			flow.add_theme_constant_override("h_separation", 4)
			flow.add_theme_constant_override("v_separation", 2)
			flow.size_flags_horizontal = Control.SIZE_EXPAND_FILL
			flow.size_flags_vertical = Control.SIZE_SHRINK_CENTER
			var append_io := func(m_v, fallback_txt: String) -> void:
				if not (m_v is Dictionary) or (m_v as Dictionary).is_empty():
					var empty_l := Label.new()
					empty_l.text = fallback_txt
					empty_l.add_theme_font_size_override("font_size", clampi(content_font_size - 2, 11, 18))
					empty_l.add_theme_color_override("font_color", COL_MUTED)
					flow.add_child(empty_l)
					return
				var m: Dictionary = m_v
				var ks: Array = m.keys()
				ks.sort()
				for k in ks:
					var kid := str(k)
					var chip := HBoxContainer.new()
					chip.add_theme_constant_override("separation", 2)
					if item_textures.has(kid):
						var itr := TextureRect.new()
						itr.texture = item_textures[kid]
						itr.custom_minimum_size = Vector2(18, 18)
						itr.expand_mode = TextureRect.EXPAND_IGNORE_SIZE
						itr.stretch_mode = TextureRect.STRETCH_KEEP_ASPECT_CENTERED
						chip.add_child(itr)
					var kl := Label.new()
					kl.text = "%s×%d" % [I18n.item_name(kid), int(m[k])]
					kl.add_theme_font_size_override("font_size", clampi(content_font_size - 2, 11, 18))
					kl.add_theme_color_override("font_color", text_col_default)
					chip.add_child(kl)
					flow.add_child(chip)
			append_io.call(io.get("in", {}), "—")
			var arr_l := Label.new()
			arr_l.text = "→"
			arr_l.add_theme_font_size_override("font_size", clampi(content_font_size - 1, 11, 19))
			arr_l.add_theme_color_override("font_color", COL_WOOD)
			flow.add_child(arr_l)
			append_io.call(io.get("out", {}), "—")
			margin.add_child(flow)
		elif spec.has("badge") or (spec.has("badges") and not spec.has("text")):
			var bwrap := HBoxContainer.new()
			bwrap.add_theme_constant_override("separation", 4)
			bwrap.size_flags_vertical = Control.SIZE_SHRINK_CENTER
			bwrap.alignment = BoxContainer.ALIGNMENT_CENTER if bool(spec.get("center", false)) else BoxContainer.ALIGNMENT_BEGIN
			var blist: Array = [spec["badge"]] if spec.has("badge") else (spec.get("badges", []) as Array)
			for bd in blist:
				if bd is Dictionary:
					var bdd: Dictionary = bd
					bwrap.add_child(_make_badge(
						str(bdd.get("text", "")),
						bdd.get("bg", Color(0.937, 0.902, 0.847)),
						bdd.get("fg", COL_INK),
						bdd.get("border", Color(0, 0, 0, 0))))
			margin.add_child(bwrap)
		else:
			var icon_tex: Texture2D = _get_lock_icon() if bool(spec.get("lock_icon", false)) else spec.get("icon", null)
			var trailing_badges: Array = spec.get("badges", []) if spec.get("badges") is Array else []
			if icon_tex != null or not trailing_badges.is_empty():
				var ih := HBoxContainer.new()
				ih.add_theme_constant_override("separation", 6)
				ih.size_flags_vertical = Control.SIZE_SHRINK_CENTER
				if icon_tex != null:
					var tr := TextureRect.new()
					tr.texture = icon_tex
					tr.custom_minimum_size = Vector2(16, 16) if bool(spec.get("lock_icon", false)) else Vector2(20, 20)
					tr.expand_mode = TextureRect.EXPAND_IGNORE_SIZE
					tr.stretch_mode = TextureRect.STRETCH_KEEP_ASPECT_CENTERED
					ih.add_child(tr)
				var lbl := Label.new()
				lbl.text = str(spec.get("text", ""))
				lbl.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
				lbl.size_flags_horizontal = Control.SIZE_EXPAND_FILL
				lbl.size_flags_vertical = Control.SIZE_SHRINK_CENTER
				lbl.add_theme_font_size_override("font_size", clampi(content_font_size - 1, 11, 20))
				var tcol_v = spec.get("color", null)
				lbl.add_theme_color_override("font_color", tcol_v if tcol_v is Color else text_col_default)
				ih.add_child(lbl)
				for bd in trailing_badges:
					if bd is Dictionary:
						var bdd: Dictionary = bd
						ih.add_child(_make_badge(
							str(bdd.get("text", "")),
							bdd.get("bg", Color(0.937, 0.902, 0.847)),
							bdd.get("fg", COL_INK),
							bdd.get("border", Color(0, 0, 0, 0))))
				margin.add_child(ih)
			else:
				var lbl := Label.new()
				lbl.text = str(spec.get("text", ""))
				lbl.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
				lbl.size_flags_vertical = Control.SIZE_SHRINK_CENTER
				if bool(spec.get("center", false)):
					lbl.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
				lbl.add_theme_font_size_override("font_size", clampi(content_font_size - 1, 11, 20))
				var tcol_v = spec.get("color", null)
				lbl.add_theme_color_override("font_color", tcol_v if tcol_v is Color else text_col_default)
				margin.add_child(lbl)
		hbox.add_child(margin)
	parent.add_child(row_panel)

func _rebuild_systems_window(force: bool = false) -> void:
	if not sys_box:
		return
	for tk in sys_tab_btns.keys():
		var tbtn: Button = sys_tab_btns[tk]
		if is_instance_valid(tbtn):
			_style_filter_btn(tbtn, str(tk) == sys_mode)
	var extra_sig := ""
	if sys_mode == "production":
		extra_sig = "|" + prod_station_filter + "|" + prod_cat_filter + "|" + str(prod_bench_x) + "," + str(prod_bench_y)
	elif sys_mode == "animals" or sys_mode == "wildlife":
		extra_sig = "|" + animal_species_filter
	elif sys_mode == "trade":
		extra_sig = "|" + trade_cat_filter
	var sig := sys_mode + "|" + str(int(snap.get("tick", 0)) / 30) + extra_sig
	if not force and sig == sys_built_sig:
		return
	sys_built_sig = sig
	for ch in sys_box.get_children():
		ch.queue_free()
	sys_title.text = {"animals": tr_key("ui.s0151"),
		"wildlife": tr_key("ui.s0152"), "trade": tr_key("ui.s0153"),
		"production": tr_key("ui.s0154"),
		"expedition": tr_key("ui.s0155"),
		"factions": tr_key("ui.s0156")}.get(sys_mode, tr_key("ui.s0056"))
	var pawn_name := func(pid: int) -> String:
		var q := _find_pawn(pid)
		return str(q.get("name", "#" + str(pid))) \
			if not q.is_empty() else "#" + str(pid)
	if sys_mode == "animals" or sys_mode == "wildlife":
		var want_tamed := sys_mode == "animals"
		var matched: Array = []
		var sp_counts: Dictionary = {}
		var sp_order: Array[String] = []
		for pref in ["rabbit", "chicken", "goat", "fox", "deer", "wolf"]:
			sp_order.append(pref)
			sp_counts[pref] = 0
		for a in snap.get("animals", []):
			if not (a is Dictionary):
				continue
			if bool(a.get("tamed", false)) != want_tamed:
				continue
			matched.append(a)
			var asp := str(a.get("species", ""))
			if not sp_counts.has(asp):
				sp_counts[asp] = 0
				sp_order.append(asp)
			sp_counts[asp] = int(sp_counts[asp]) + 1
		if animal_species_filter != "all" and int(sp_counts.get(animal_species_filter, 0)) <= 0:
			animal_species_filter = "all"

		var af_banner := _make_info_banner()
		var af_row := HFlowContainer.new()
		af_row.add_theme_constant_override("h_separation", 6)
		af_row.add_theme_constant_override("v_separation", 4)
		var af_lbl := Label.new()
		af_lbl.text = tr_key("ui.s0157")
		af_lbl.custom_minimum_size = Vector2(48, 0)
		af_lbl.size_flags_vertical = Control.SIZE_SHRINK_CENTER
		af_lbl.add_theme_color_override("font_color", COL_WOOD)
		af_row.add_child(af_lbl)
		var all_sp_btn := Button.new()
		all_sp_btn.text = tr_key("ui.s0158") % matched.size()
		all_sp_btn.focus_mode = Control.FOCUS_NONE
		_style_filter_btn(all_sp_btn, animal_species_filter == "all")
		all_sp_btn.pressed.connect(func() -> void:
			animal_species_filter = "all"
			sys_built_sig = ""
			_rebuild_systems_window(true))
		af_row.add_child(all_sp_btn)
		for sp_k in sp_order:
			var sc := int(sp_counts.get(sp_k, 0))
			if sc <= 0:
				continue
			var cap_sp: String = sp_k
			var spb := Button.new()
			spb.text = "%s (%d)" % [I18n.animal_name(sp_k), sc]
			spb.focus_mode = Control.FOCUS_NONE
			_style_filter_btn(spb, animal_species_filter == sp_k)
			spb.pressed.connect(func() -> void:
				animal_species_filter = cap_sp
				sys_built_sig = ""
				_rebuild_systems_window(true))
			af_row.add_child(spb)
		(af_banner[1] as VBoxContainer).add_child(af_row)
		sys_box.add_child(af_banner[0])

		var filtered_a: Array = []
		for a in matched:
			if animal_species_filter != "all" and str(a.get("species", "")) != animal_species_filter:
				continue
			filtered_a.append(a)

		_sys_section_title(tr_key("ui.s0159") % [
			tr_key("ui.s0160") if want_tamed else tr_key("ui.s0152"), filtered_a.size(), matched.size()])
		var atbl := _make_table_panel()
		var avbox: VBoxContainer = atbl[1]
		if want_tamed:
			_add_grid_row(avbox, [
				{"text": tr_key("ui.s0057"), "min_w": 130, "expand": true, "ratio": 1.0},
				{"text": tr_key("ui.s0161"), "min_w": 96, "center": true},
				{"text": tr_key("ui.s0162"), "min_w": 125, "expand": true, "ratio": 0.9},
				{"text": tr_key("ui.s0163"), "min_w": 108},
				{"text": tr_key("ui.s0164"), "min_w": 115, "center": true},
				{"text": tr_key("ui.s0022"), "min_w": 170, "center": true},
			], true, 0)
		else:
			_add_grid_row(avbox, [
				{"text": tr_key("ui.s0057"), "min_w": 130, "expand": true, "ratio": 1.0},
				{"text": tr_key("ui.s0161"), "min_w": 96, "center": true},
				{"text": tr_key("ui.s0165"), "min_w": 92, "center": true},
				{"text": tr_key("ui.s0164"), "min_w": 115, "center": true},
				{"text": tr_key("ui.s0166"), "min_w": 96, "center": true},
				{"text": tr_key("ui.s0022"), "min_w": 225, "center": true},
			], true, 0)
		if filtered_a.is_empty():
			_add_grid_row(avbox, [
				{"text": tr_key("ui.s0167"), "min_w": 200, "expand": true, "color": Color(0.48, 0.44, 0.38)},
			], false, 0)
		else:
			for ai in range(filtered_a.size()):
				var a: Dictionary = filtered_a[ai]
				var aid := int(a.get("id", -1))
				var sp := str(a.get("species", ""))
				var a_frames: Dictionary = animal_frames.get(sp, {})
				var a_icon: Texture2D = a_frames.get("idle", null)
				var name_txt := "%s #%d" % [I18n.animal_name(sp), aid]
				var pos_txt := "(%d, %d)" % [int(a.get("x", 0)), int(a.get("y", 0))]
				var yield_parts: Array[String] = []
				if a.get("meat_yield", null) != null:
					yield_parts.append(tr_key("ui.s0168") + _fmt_num(a.get("meat_yield")))
				if a.get("leather_yield", null) != null:
					yield_parts.append(tr_key("ui.s0169") + _fmt_num(a.get("leather_yield")))
				var yield_txt := " ".join(yield_parts) if not yield_parts.is_empty() else "—"
				var hunt_des := bool(a.get("hunt_designated", false))
				var slaughter_des := bool(a.get("slaughter_designated", false))
				var tame_des := bool(a.get("tame_designated", false))
				if want_tamed:
					var owner = a.get("owner_id", null)
					var extra := tr_key("ui.s0170") if bool(a.get("pet", false)) else tr_key("ui.s0171")
					if str(a.get("product", "")) != "":
						extra += tr_key("ui.s0172") + I18n.item_name(str(a.get("product", "")))
					if slaughter_des:
						extra += tr_key("ui.s0173")
					var tbuttons: Array = []
					if slaughter_des:
						tbuttons.append([tr_key("ui.s0174"), {"type": "animal", "op": "cancel_slaughter", "animal_id": aid}])
					else:
						tbuttons.append([tr_key("ui.s0175"), {"type": "animal", "op": "designate_slaughter", "animal_id": aid}])
					tbuttons.append([tr_key("ui.s0176"), {"type": "animal", "op": "release", "animal_id": aid}])
					_add_grid_row(avbox, [
						{"text": name_txt, "min_w": 130, "expand": true, "ratio": 1.0, "icon": a_icon},
						{"text": pos_txt, "min_w": 96, "center": true},
						{"text": extra, "min_w": 125, "expand": true, "ratio": 0.9},
						{"text": pawn_name.call(int(owner)) if owner != null else tr_key("ui.s0177"), "min_w": 108},
						{"text": yield_txt, "min_w": 115, "center": true},
						{"min_w": 170, "buttons": tbuttons},
					], false, ai)
				else:
					var prog_txt := "%d%%" % int(round(float(a.get("tame_progress", 0.0)) * 100.0))
					var st_badges: Array = []
					if hunt_des:
						st_badges.append({"text": tr_key("ui.s0178"), "bg": COL_VERMILION, "fg": COL_PAPER_TEXT})
					if tame_des:
						st_badges.append({"text": tr_key("ui.s0179"), "bg": COL_MOSS, "fg": COL_PAPER_TEXT})
					var wbuttons: Array = []
					if hunt_des:
						wbuttons.append([tr_key("ui.s0180"), {"type": "animal", "op": "cancel_hunt", "animal_id": aid}])
					else:
						wbuttons.append([tr_key("ui.s0181"), {"type": "animal", "op": "designate_hunt", "animal_id": aid}])
					if tame_des:
						wbuttons.append([tr_key("ui.s0182"), {"type": "animal", "op": "cancel_tame", "animal_id": aid}])
					else:
						wbuttons.append([tr_key("ui.s0183"), {"type": "animal", "op": "designate_tame", "animal_id": aid}])
					_add_grid_row(avbox, [
						{"text": name_txt, "min_w": 130, "expand": true, "ratio": 1.0, "icon": a_icon},
						{"text": pos_txt, "min_w": 96, "center": true},
						{"text": prog_txt, "min_w": 92, "center": true},
						{"text": yield_txt, "min_w": 115, "center": true},
						{"badges": st_badges, "min_w": 96, "center": true} if not st_badges.is_empty() else {"text": "—", "min_w": 96, "center": true, "color": Color(0.48, 0.44, 0.38)},
						{"min_w": 225, "buttons": wbuttons},
					], false, ai)
		sys_box.add_child(atbl[0])
		var atip := Label.new()
		atip.text = tr_key("ui.s0184")
		atip.add_theme_color_override("font_color", Color(0.45, 0.40, 0.34))
		atip.add_theme_font_size_override("font_size", clampi(content_font_size - 2, 11, 18))
		atip.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
		sys_box.add_child(atip)
		return
	if sys_mode == "production":
		var stock_p: Dictionary = snap.get("stock", {}) \
			if snap.get("stock") is Dictionary else {}
		var recipes: Array = snap.get("recipes", []) \
			if snap.get("recipes") is Array else []
		var bills: Array = snap.get("bills", []) \
			if snap.get("bills") is Array else []

		var recipe_by_id: Dictionary = {}
		var station_counts: Dictionary = {}
		var station_order: Array[String] = []
		for pref in ["crafting_bench", "stove"]:
			station_order.append(pref)
			station_counts[pref] = 0
		for rv in recipes:
			if not (rv is Dictionary):
				continue
			var rid_m := str(rv.get("id", ""))
			if rid_m == "":
				continue
			recipe_by_id[rid_m] = rv
			var st := str(rv.get("station", ""))
			if not station_counts.has(st):
				station_counts[st] = 0
				station_order.append(st)
			station_counts[st] = int(station_counts[st]) + 1
		if prod_station_filter != "all" and not station_counts.has(prod_station_filter):
			prod_station_filter = "all"

		# Category counts under the currently selected station filter.
		var cat_order := [
			["all", tr_key("ui.s0145")],
			["food", tr_key("ui.s0146")],
			["material", tr_key("ui.s0147")],
			["textile", tr_key("ui.s0148")],
			["medical", tr_key("ui.s0149")],
			["combat", tr_key("ui.s0150")],
		]
		var cat_counts: Dictionary = {"all": 0, "food": 0, "material": 0, "textile": 0, "medical": 0, "combat": 0}
		for rv in recipes:
			if not (rv is Dictionary) or str(rv.get("id", "")) == "":
				continue
			if prod_station_filter != "all" and str(rv.get("station", "")) != prod_station_filter:
				continue
			var ckey := _recipe_category(rv)
			cat_counts["all"] = int(cat_counts["all"]) + 1
			cat_counts[ckey] = int(cat_counts.get(ckey, 0)) + 1

		# Filter bar panel (Station + Category)
		var filter_wrap := PanelContainer.new()
		filter_wrap.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		var fsb := StyleBoxFlat.new()
		fsb.bg_color = Color(0.93, 0.90, 0.84, 0.95)
		fsb.border_color = Color(0.65, 0.58, 0.48, 0.80)
		fsb.set_border_width_all(1)
		fsb.set_corner_radius_all(4)
		fsb.content_margin_left = 8
		fsb.content_margin_right = 8
		fsb.content_margin_top = 6
		fsb.content_margin_bottom = 6
		filter_wrap.add_theme_stylebox_override("panel", fsb)
		var filter_v := VBoxContainer.new()
		filter_v.add_theme_constant_override("separation", 5)
		filter_wrap.add_child(filter_v)

		# T-CORE-19: bench instances, each with its own queue (RW)
		var bench_kind_name := {4: "workbench", 15: "stove",
			16: "crafting_bench", 37: "drying_rack", 41: "machining_bench"}
		var benches: Array = []
		var bench_tot := {}
		for o in snap.get("objects", []):
			if o is Dictionary and bench_kind_name.has(int(o.get("kind", -1))):
				bench_tot[int(o.kind)] = int(bench_tot.get(int(o.kind), 0)) + 1
		var bench_seen := {}
		for o in snap.get("objects", []):
			if o is Dictionary and bench_kind_name.has(int(o.get("kind", -1))):
				var bk := int(o.kind)
				bench_seen[bk] = int(bench_seen.get(bk, 0)) + 1
				var blabel := I18n.structure_name(bench_kind_name[bk])
				if int(bench_tot[bk]) > 1:
					blabel += " " + str(int(bench_seen[bk]))
				benches.append({"x": int(o.x), "y": int(o.y),
					"station": bench_kind_name[bk], "label": blabel})
		if prod_bench_x != -999999 and not benches.any(func(b):
			return b.x == prod_bench_x and b.y == prod_bench_y):
			prod_bench_x = -999999
			prod_bench_y = -999999
		var bench_row := HFlowContainer.new()
		bench_row.add_theme_constant_override("h_separation", 6)
		var bench_all := Button.new()
		bench_all.text = tr_key("ui.s0145")
		bench_all.focus_mode = Control.FOCUS_NONE
		_style_filter_btn(bench_all, prod_bench_x == -999999)
		bench_all.pressed.connect(func() -> void:
			prod_bench_x = -999999
			prod_bench_y = -999999
			sys_built_sig = ""
			_rebuild_systems_window(true))
		bench_row.add_child(bench_all)
		for b in benches:
			var cap_b: Dictionary = b
			var bb := Button.new()
			bb.text = str(b.label)
			bb.focus_mode = Control.FOCUS_NONE
			_style_filter_btn(bb, prod_bench_x == int(b.x)
				and prod_bench_y == int(b.y))
			bb.pressed.connect(func() -> void:
				prod_bench_x = int(cap_b.x)
				prod_bench_y = int(cap_b.y)
				sys_built_sig = ""
				_rebuild_systems_window(true))
			bench_row.add_child(bb)
		filter_v.add_child(bench_row)

		var st_row := HFlowContainer.new()
		st_row.add_theme_constant_override("h_separation", 6)
		st_row.add_theme_constant_override("v_separation", 4)
		var st_lbl := Label.new()
		st_lbl.text = tr_key("ui.s0185")
		st_lbl.custom_minimum_size = Vector2(48, 0)
		st_lbl.size_flags_vertical = Control.SIZE_SHRINK_CENTER
		st_lbl.add_theme_color_override("font_color", COL_WOOD)
		st_row.add_child(st_lbl)
		var all_st_btn := Button.new()
		all_st_btn.text = tr_key("ui.s0186") % recipes.size()
		all_st_btn.focus_mode = Control.FOCUS_NONE
		_style_filter_btn(all_st_btn, prod_station_filter == "all")
		all_st_btn.pressed.connect(func() -> void:
			prod_station_filter = "all"
			sys_built_sig = ""
			_rebuild_systems_window(true))
		st_row.add_child(all_st_btn)
		for st_k in station_order:
			var scnt := int(station_counts.get(st_k, 0))
			if scnt <= 0:
				continue
			var cap_st: String = st_k
			var sb_btn := Button.new()
			sb_btn.text = "%s (%d)" % [I18n.structure_name(st_k), scnt]
			sb_btn.focus_mode = Control.FOCUS_NONE
			_style_filter_btn(sb_btn, prod_station_filter == st_k)
			sb_btn.pressed.connect(func() -> void:
				prod_station_filter = cap_st
				sys_built_sig = ""
				_rebuild_systems_window(true))
			st_row.add_child(sb_btn)
		filter_v.add_child(st_row)

		var cat_row := HFlowContainer.new()
		cat_row.add_theme_constant_override("h_separation", 6)
		cat_row.add_theme_constant_override("v_separation", 4)
		var cat_lbl := Label.new()
		cat_lbl.text = tr_key("ui.s0187")
		cat_lbl.custom_minimum_size = Vector2(48, 0)
		cat_lbl.size_flags_vertical = Control.SIZE_SHRINK_CENTER
		cat_lbl.add_theme_color_override("font_color", COL_WOOD)
		cat_row.add_child(cat_lbl)
		for pair in cat_order:
			var ck: String = pair[0]
			var cname: String = pair[1]
			var ccnt := int(cat_counts.get(ck, 0))
			var cap_ck: String = ck
			var cb := Button.new()
			cb.text = "%s (%d)" % [cname, ccnt]
			cb.focus_mode = Control.FOCUS_NONE
			_style_filter_btn(cb, prod_cat_filter == ck)
			cb.pressed.connect(func() -> void:
				prod_cat_filter = cap_ck
				sys_built_sig = ""
				_rebuild_systems_window(true))
			cat_row.add_child(cb)
		filter_v.add_child(cat_row)
		sys_box.add_child(filter_wrap)

		# Section 1: Bills queue table (filtered by station when selected)
		var filtered_bills: Array = []
		for b in bills:
			if not (b is Dictionary):
				continue
			var b_rid := str(b.get("recipe_id", ""))
			var b_rec: Dictionary = recipe_by_id.get(b_rid, {})
			var b_st := str(b_rec.get("station", ""))
			if prod_bench_x != -999999:
				if int(b.get("x", -999998)) != prod_bench_x \
					or int(b.get("y", -999998)) != prod_bench_y:
					continue
			elif prod_station_filter != "all" and b_st != prod_station_filter:
				continue
			filtered_bills.append(b)

		filtered_bills.sort_custom(func(a, b):
			return int(a.get("ord", 0)) < int(b.get("ord", 0)))
		var bill_head := Label.new()
		bill_head.text = tr_key("ui.s0188") % filtered_bills.size() \
			+ ("" if prod_station_filter == "all" else tr_key("ui.s0189") % I18n.structure_name(prod_station_filter))
		bill_head.add_theme_color_override("font_color", COL_VERMILION)
		bill_head.add_theme_font_size_override("font_size", clampi(content_font_size + 1, 13, 22))
		sys_box.add_child(bill_head)

		var bill_tbl := _make_table_panel()
		var bill_vbox: VBoxContainer = bill_tbl[1]
		_add_grid_row(bill_vbox, [
			{"text": tr_key("ui.s0190"), "min_w": 170, "expand": true, "ratio": 1.3},
			{"text": tr_key("ui.s0191"), "min_w": 70, "center": true},
			{"text": tr_key("ui.s0192"), "min_w": 165, "expand": true, "ratio": 1.0},
			{"text": tr_key("ui.s0016"), "min_w": 108, "center": true},
			{"text": tr_key("ui.s0022"), "min_w": 310, "center": true},
		], true, 0)
		if filtered_bills.is_empty():
			_add_grid_row(bill_vbox, [
				{"text": tr_key("ui.s0193"), "min_w": 200, "expand": true, "color": Color(0.48, 0.44, 0.38)},
			], false, 0)
		else:
			for bi in range(filtered_bills.size()):
				var b: Dictionary = filtered_bills[bi]
				var bid := int(b.get("id", -1))
				var b_rid := str(b.get("recipe_id", ""))
				var b_rec: Dictionary = recipe_by_id.get(b_rid, {})
				var st_text := I18n.structure_name(str(b_rec.get("station", ""))) if not b_rec.is_empty() else "—"
				var mode_raw := str(b.get("mode", ""))
				var done_n := int(b.get("done_count", 0))
				var amt_n := int(b.get("amount", 0))
				var rem_n := int(b.get("remaining", 0))
				var title_txt := "#%d %s" % [bid, I18n.recipe_name(b_rid)]
				var title_badges: Array = []
				if bool(b.get("auto", false)):
					title_badges.append({"text": tr_key("ui.s0194"), "bg": Color(0.95, 0.86, 0.64), "fg": COL_INK, "border": Color(0.75, 0.56, 0.22)})
				var prog_spec: Dictionary
				if mode_raw == "count":
					var pmax := float(maxi(maxi(done_n + rem_n, amt_n), 1))
					prog_spec = {"val": float(done_n), "max": pmax,
						"text": tr_key("ui.s0195") % [amt_n, done_n, rem_n],
						"color": Color(0.357, 0.498, 0.651)}
				elif mode_raw == "until":
					var cur_stock := 0
					var prod_map = b_rec.get("produces", {})
					if prod_map is Dictionary and not (prod_map as Dictionary).is_empty():
						var first_k := str((prod_map as Dictionary).keys()[0])
						cur_stock = int(stock_p.get(first_k, 0))
					var umax := float(maxi(amt_n, 1))
					prog_spec = {"val": float(mini(cur_stock, maxi(amt_n, 1))), "max": umax,
						"text": tr_key("ui.s0196") % [amt_n, cur_stock],
						"color": COL_MOSS if cur_stock >= amt_n else Color(0.831, 0.604, 0.227)}
				else:
					prog_spec = {"val": 1.0, "max": 1.0,
						"text": tr_key("ui.s0197") % done_n,
						"color": COL_MOSS}
				var suspended := bool(b.get("suspended", false))
				var blocked := _blocked_text(b.get("blocked", null))
				var st_badge := {"text": tr_key("ui.s0198"), "bg": Color(0.90, 0.86, 0.80), "fg": COL_INK}
				if bool(b.get("active", false)):
					st_badge = {"text": tr_key("ui.s0199"), "bg": Color(0.357, 0.498, 0.651), "fg": COL_PAPER_TEXT}
				elif suspended:
					st_badge = {"text": tr_key("ui.s0200"), "bg": Color(0.86, 0.82, 0.76), "fg": COL_MUTED}
				elif blocked != "":
					st_badge = {"text": blocked, "bg": COL_VERMILION, "fg": COL_PAPER_TEXT}
				_add_grid_row(bill_vbox, [
					{"text": title_txt, "min_w": 170, "expand": true, "ratio": 1.3, "icon": _recipe_icon_tex(b_rec), "badges": title_badges},
					{"badge": {"text": st_text, "bg": Color(0.937, 0.902, 0.847), "fg": COL_INK, "border": Color(0.835, 0.784, 0.710)}, "min_w": 76, "center": true},
					{"progress": prog_spec, "min_w": 165, "expand": true, "ratio": 1.0},
					{"badge": st_badge, "min_w": 108, "center": true},
					{"min_w": 310, "buttons": [
						[{"count": "做N", "until": "做到庫存", "forever": "無限"}.get(mode_raw, mode_raw),
							{"type": "bill", "op": "set", "id": bid,
								"mode": {"count": "until", "until": "forever", "forever": "count"}.get(mode_raw, "count"),
								"amount": maxi(amt_n, 1)}],
						["−", {"type": "bill", "op": "set", "id": bid, "mode": mode_raw, "amount": maxi(amt_n - 1, 1)}],
						["＋", {"type": "bill", "op": "set", "id": bid, "mode": mode_raw, "amount": amt_n + 1}],
						["↑", {"type": "bill", "op": "up", "id": bid}],
						["↓", {"type": "bill", "op": "down", "id": bid}],
						[tr_key("ui.s0201") if suspended else tr_key("ui.s0200"),
							{"type": "bill", "id": bid, "op": "resume" if suspended else "suspend"}],
						[tr_key("ui.s0202"), {"type": "bill", "op": "delete", "id": bid}],
					]},
				], false, bi)
		sys_box.add_child(bill_tbl[0])

		# Section 2: Recipes table (grouped by station -> category when unfiltered)
		var filtered_recipes: Array = []
		for r in recipes:
			if not (r is Dictionary) or str(r.get("id", "")) == "":
				continue
			if prod_bench_x != -999999:
				var bst := ""
				for b in benches:
					if int(b.x) == prod_bench_x and int(b.y) == prod_bench_y:
						bst = str(b.station)
				var rst := str(r.get("station", ""))
				if not (rst == bst or (bst == "workbench"
					and rst in ["stove", "crafting_bench"])):
					continue
			elif prod_station_filter != "all" and str(r.get("station", "")) != prod_station_filter:
				continue
			if prod_cat_filter != "all" and _recipe_category(r) != prod_cat_filter:
				continue
			filtered_recipes.append(r)

		var cat_rank := {"food": 0, "material": 1, "textile": 2, "medical": 3, "combat": 4}
		filtered_recipes.sort_custom(func(a: Dictionary, b: Dictionary) -> bool:
			var sa := station_order.find(str(a.get("station", "")))
			var sb := station_order.find(str(b.get("station", "")))
			if sa != sb:
				return sa < sb
			var ca := int(cat_rank.get(_recipe_category(a), 9))
			var cb := int(cat_rank.get(_recipe_category(b), 9))
			if ca != cb:
				return ca < cb
			return I18n.recipe_name(str(a.get("id", ""))) < I18n.recipe_name(str(b.get("id", ""))))

		var rec_head := Label.new()
		rec_head.text = tr_key("ui.s0203") % [filtered_recipes.size(), recipes.size()]
		rec_head.add_theme_color_override("font_color", COL_VERMILION)
		rec_head.add_theme_font_size_override("font_size", clampi(content_font_size + 1, 13, 22))
		sys_box.add_child(rec_head)

		var rec_tbl := _make_table_panel()
		var rec_vbox: VBoxContainer = rec_tbl[1]
		_add_grid_row(rec_vbox, [
			{"text": tr_key("ui.s0204"), "min_w": 155, "expand": true, "ratio": 1.0},
			{"text": tr_key("ui.s0191"), "min_w": 70, "center": true},
			{"text": tr_key("ui.s0205"), "min_w": 210, "expand": true, "ratio": 1.45},
			{"text": tr_key("ui.s0206"), "min_w": 145, "expand": true, "ratio": 0.95},
			{"text": tr_key("ui.s0207"), "min_w": 154, "center": true},
		], true, 0)
		if recipes.is_empty():
			_add_grid_row(rec_vbox, [
				{"text": tr_key("ui.s0208"), "min_w": 200, "expand": true, "color": Color(0.48, 0.44, 0.38)},
			], false, 0)
		elif filtered_recipes.is_empty():
			_add_grid_row(rec_vbox, [
				{"text": tr_key("ui.s0209"), "min_w": 200, "expand": true, "color": Color(0.48, 0.44, 0.38)},
			], false, 0)
		else:
			for ri in range(filtered_recipes.size()):
				var r: Dictionary = filtered_recipes[ri]
				var rid := str(r.get("id", ""))
				var unlocked := bool(r.get("unlocked", true))
				var cond_parts: Array[String] = []
				var tool_id := str(r.get("tool", ""))
				if tool_id not in ["", "<null>"]:
					cond_parts.append(tr_key("ui.s0210") % [I18n.item_name(tool_id), int(stock_p.get(tool_id, 0))])
				if not unlocked:
					cond_parts.append(tr_key("ui.s0067") % I18n.tech_name(str(r.get("required_tech", ""))))
				var cond_txt := "｜".join(cond_parts) if not cond_parts.is_empty() else "—"
				var cond_col := Color(0.68, 0.42, 0.16) if not unlocked else (COL_INK if not cond_parts.is_empty() else Color(0.55, 0.50, 0.44))
				_add_grid_row(rec_vbox, [
					{"text": I18n.recipe_name(rid), "min_w": 155, "expand": true, "ratio": 1.0, "icon": _recipe_icon_tex(r)},
					{"badge": {"text": I18n.structure_name(str(r.get("station", ""))), "bg": Color(0.937, 0.902, 0.847), "fg": COL_INK, "border": Color(0.835, 0.784, 0.710)}, "min_w": 76, "center": true},
					{"io_maps": {"in": r.get("consumes", {}), "out": r.get("produces", {})}, "min_w": 210, "expand": true, "ratio": 1.45},
					{"text": cond_txt, "min_w": 145, "expand": true, "ratio": 0.95, "color": cond_col, "lock_icon": not unlocked},
					{"min_w": 230, "buttons": [
						[tr_key("ui.s0211"), {"type": "bill", "op": "add", "recipe_id": rid, "mode": "count", "amount": 1, "x": prod_bench_x, "y": prod_bench_y}, not unlocked, tr_key("ui.s0212")],
						[tr_key("ui.s0213"), {"type": "bill", "op": "add", "recipe_id": rid, "mode": "count", "amount": 5, "x": prod_bench_x, "y": prod_bench_y}, not unlocked, tr_key("ui.s0212")],
						["做到庫存10", {"type": "bill", "op": "add", "recipe_id": rid, "mode": "until", "amount": 10, "x": prod_bench_x, "y": prod_bench_y}, not unlocked, tr_key("ui.s0212")],
						[tr_key("ui.s0214"), {"type": "bill", "op": "add", "recipe_id": rid, "mode": "forever", "amount": 0, "x": prod_bench_x, "y": prod_bench_y}, not unlocked, tr_key("ui.s0212")],
					]},
				], false, ri, not unlocked)
		sys_box.add_child(rec_tbl[0])

		var tip := Label.new()
		tip.text = tr_key("ui.s0215")
		tip.add_theme_color_override("font_color", Color(0.45, 0.40, 0.34))
		tip.add_theme_font_size_override("font_size", clampi(content_font_size - 2, 11, 18))
		tip.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
		sys_box.add_child(tip)
		return
	if sys_mode == "expedition":
		var maps: Array = snap.get("maps", []) \
			if snap.get("maps") is Array else []
		var exps: Array = snap.get("expeditions", []) \
			if snap.get("expeditions") is Array else []
		_sys_section_title(tr_key("ui.s0216") % maps.size())
		var mtbl := _make_table_panel()
		var mvbox: VBoxContainer = mtbl[1]
		_add_grid_row(mvbox, [
			{"text": tr_key("ui.s0217"), "min_w": 165, "expand": true, "ratio": 1.1},
			{"text": tr_key("ui.s0218"), "min_w": 125, "center": true},
			{"text": tr_key("ui.s0219"), "min_w": 180, "expand": true, "ratio": 1.2},
			{"text": tr_key("ui.s0022"), "min_w": 92, "center": true},
		], true, 0)
		if maps.is_empty():
			_add_grid_row(mvbox, [
				{"text": tr_key("ui.s0220"), "min_w": 200, "expand": true, "color": Color(0.48, 0.44, 0.38)},
			], false, 0)
		# T-CORE-36 world map: nearest site first, home
		# pinned on top; preselect nearest unexplored
		maps.sort_custom(func(a, b) -> bool:
			var ah := str(a.get("status", "")) == "home"
			var bh := str(b.get("status", "")) == "home"
			if ah != bh:
				return ah
			return float(a.get("travel_ticks", 1e9)) \
				< float(b.get("travel_ticks", 1e9)))
		if exp_selected_map_id == null:
			for m in maps:
				if str(m.get("status", "")) == "unexplored":
					exp_selected_map_id = m.get("id")
					break
		var m_idx := 0
		var map_previews: Array = []
		for m in maps:
			if not (m is Dictionary):
				continue
			var mid = m.get("id", m.get("map_id", null))
			if mid == null:
				continue
			var mname := str(m.get("name", ""))
			if mname in ["", "<null>"]:
				mname = tr_key("ui.s0221") % str(mid)
			else:
				mname = I18n.map_name(mname)
			var is_sel := str(exp_selected_map_id) == str(mid)
			var mkind := str(m.get("kind", m.get("type", "")))
			var type_parts: Array[String] = []
			if mkind not in ["", "<null>", "main"]:
				type_parts.append(tr_key(
					"ui.world.kind." + mkind))
			if m.get("travel_days", null) != null \
					and str(m.get("status", "")) != "home":
				type_parts.append(tr_key("ui.world.days")
					% _fmt_num(m.get("travel_days")))
			var info_parts: Array[String] = []
			var mstatus := str(m.get("status", ""))
			if mstatus in ["unexplored", "explored"]:
				info_parts.append(tr_key(
					"ui.world." + mstatus))
			if int(m.get("danger", 0)) > 0:
				info_parts.append(tr_key("ui.world.danger")
					% str(int(m.get("danger", 0))))
			# T-WEB-112 river feature (maps[].river_feature;
			# home falls back to world_map.home.river_feature)
			var river_feat := str(m.get("river_feature", ""))
			if river_feat == "" and mstatus == "home":
				var wm_home: Dictionary = snap.get("world_map", {}) \
					.get("home", {}) if snap.get("world_map") is Dictionary else {}
				river_feat = str(wm_home.get("river_feature", ""))
			if river_feat in ["river", "confluence", "delta",
					"source", "island", "glacier", "canyon"]:
				info_parts.append(tr_key("ui.world.river." + river_feat))
			if str(m.get("detail", "")) not in ["", "<null>"]:
				info_parts.append(str(m.get("detail", "")))
			var cap_mid = mid
			_add_grid_row(mvbox, [
				{"text": ("▶ " if is_sel else "") + mname, "min_w": 165, "expand": true, "ratio": 1.1, "color": COL_VERMILION if is_sel else COL_INK},
				{"text": "｜".join(type_parts) if not type_parts.is_empty() else "—", "min_w": 125, "center": true},
				{"text": "｜".join(info_parts) if not info_parts.is_empty() else "—", "min_w": 180, "expand": true, "ratio": 1.2},
				{"min_w": 92, "buttons": [
					[tr_key("ui.s0224") if is_sel else tr_key("ui.s0225"), func() -> void: exp_selected_map_id = cap_mid, is_sel or str(m.get("status", "")) == "home"],
				]},
			], false, m_idx)
			m_idx += 1
			if m.get("map_preview", null) != null:
				var mp_title := tr_key("ui.s0226") % mname
				var mp_feat := str(m.get("map_preview", {}).get("river_feature", "")) \
					if m.get("map_preview") is Dictionary else ""
				if mp_feat in ["river", "confluence", "delta",
						"source", "island", "glacier", "canyon"]:
					mp_title += "・" + tr_key("ui.world.river." + mp_feat)
				map_previews.append([m.get("map_preview"), mp_title])
		sys_box.add_child(mtbl[0])
		for mp in map_previews:
			_add_map_preview_row(mp[0], mp[1])

		_sys_section_title(tr_key("ui.s0227"))
		var ptbl := _make_table_panel()
		var pvbox: VBoxContainer = ptbl[1]
		_add_grid_row(pvbox, [
			{"text": tr_key("ui.s0228"), "min_w": 56, "center": true},
			{"text": tr_key("ui.s0229"), "min_w": 170, "expand": true, "ratio": 1.0},
			{"text": tr_key("ui.s0016"), "min_w": 150, "expand": true, "ratio": 0.9},
			{"text": tr_key("ui.s0022"), "min_w": 96, "center": true},
		], true, 0)
		var p_idx := 0
		var member_ids: Array = []
		for p in snap.get("pawns", []):
			if not (p is Dictionary) or not bool(p.get("alive", true)):
				continue
			var pid := int(p.get("id", -1))
			var away := bool(p.get("away", false))
			var picked := bool(exp_selected_members.get(pid, false)) and not away
			if picked:
				member_ids.append(pid)
			var cap_pid := pid
			_add_grid_row(pvbox, [
				{"text": "☑" if picked else "☐", "min_w": 56, "center": true, "color": Color(0.20, 0.50, 0.30) if picked else Color(0.45, 0.42, 0.38)},
				{"text": str(p.get("name", "?")), "min_w": 170, "expand": true, "ratio": 1.0},
				{"badge": {"text": tr_key("ui.s0230") % str(p.get("expedition_id", "?")), "bg": Color(0.831, 0.604, 0.227), "fg": COL_PAPER_TEXT} if away else {"text": tr_key("ui.s0231"), "bg": COL_MOSS, "fg": COL_PAPER_TEXT}, "min_w": 150, "expand": true, "ratio": 0.9, "center": true},
				{"min_w": 96, "buttons": [
					[tr_key("ui.s0232") if picked else tr_key("ui.s0233"), func() -> void:
						if bool(exp_selected_members.get(cap_pid, false)):
							exp_selected_members.erase(cap_pid)
						else:
							exp_selected_members[cap_pid] = true, away],
				]},
			], false, p_idx, away)
			p_idx += 1
		if p_idx == 0:
			_add_grid_row(pvbox, [
				{"text": tr_key("ui.s0234"), "min_w": 200, "expand": true, "color": Color(0.48, 0.44, 0.38)},
			], false, 0)
		sys_box.add_child(ptbl[0])

		var can_launch := exp_selected_map_id != null and not member_ids.is_empty()
		var launch_bar := _make_info_banner()
		var lrow := HBoxContainer.new()
		lrow.add_theme_constant_override("separation", 8)
		var llbl := Label.new()
		llbl.text = tr_key("ui.s0235") % [member_ids.size(),
			tr_key("ui.s0221") % str(exp_selected_map_id) if exp_selected_map_id != null else tr_key("ui.s0236")]
		llbl.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		llbl.size_flags_vertical = Control.SIZE_SHRINK_CENTER
		lrow.add_child(llbl)
		var lb := Button.new()
		lb.text = tr_key("ui.s0237")
		lb.focus_mode = Control.FOCUS_NONE
		lb.disabled = not can_launch
		lb.tooltip_text = tr_key("ui.s0238")
		lb.pressed.connect(func() -> void:
			_sys_cmd({"type": "expedition", "op": "launch",
				"map_id": exp_selected_map_id,
				"site_id": exp_selected_map_id,
				"members": member_ids, "pawn_ids": member_ids}))
		lrow.add_child(lb)
		(launch_bar[1] as VBoxContainer).add_child(lrow)
		sys_box.add_child(launch_bar[0])

		_sys_section_title(tr_key("ui.s0239") % exps.size())
		var etbl := _make_table_panel()
		var evbox: VBoxContainer = etbl[1]
		_add_grid_row(evbox, [
			{"text": tr_key("ui.s0240"), "min_w": 72, "center": true},
			{"text": tr_key("ui.s0016"), "min_w": 96, "center": true},
			{"text": tr_key("ui.s0229"), "min_w": 175, "expand": true, "ratio": 1.1},
			{"text": tr_key("ui.s0241"), "min_w": 200, "expand": true, "ratio": 1.2},
			{"text": tr_key("ui.s0022"), "min_w": 84, "center": true},
		], true, 0)
		if exps.is_empty():
			_add_grid_row(evbox, [
				{"text": tr_key("ui.s0242"), "min_w": 200, "expand": true, "color": Color(0.48, 0.44, 0.38)},
			], false, 0)
		var exp_extras: Array = []
		for ei in range(exps.size()):
			var e = exps[ei]
			if not (e is Dictionary):
				continue
			var eid = e.get("id", e.get("expedition_id", -1))
			var estatus := str(e.get("status", ""))
			var estatus_zh := str({"traveling": tr_key("ui.s0243"), "travelling": tr_key("ui.s0243"),
				"exploring": tr_key("ui.s0103"), "returning": tr_key("ui.s0244"),
				"arrived": tr_key("ui.s0111"), "completed": tr_key("ui.s0065"),
				"done": tr_key("ui.s0065"), "recalled": tr_key("ui.s0107"),
				"pending": tr_key("ui.s0109"), "active": tr_key("ui.s0110")}.get(estatus, estatus))
			var names: Array[String] = []
			for pm in _exp_party_members(e):
				if pm is Dictionary:
					names.append(str(pm.get("name", "#" + str(pm.get("pawn_id", "?")))))
			var emembers = e.get("members", e.get("member_ids", e.get("pawn_ids", [])))
			if emembers is Array and names.is_empty():
				for mid2 in emembers:
					names.append(pawn_name.call(int(mid2)) if mid2 is int or mid2 is float else str(mid2))
			var d_parts: Array[String] = []
			var emap = e.get("map_id", e.get("destination", null))
			if emap != null:
				d_parts.append(tr_key("ui.s0245") % str(emap))
			var eta = e.get("eta_tick", e.get("return_tick", null))
			if eta != null:
				d_parts.append(tr_key("ui.s0246") % [str(eta), maxi(0, int(eta) - int(snap.get("tick", 0)))])
			if str(e.get("detail", "")) not in ["", "<null>"]:
				d_parts.append(str(e.get("detail", "")))
			var ebuttons: Array = []
			if estatus not in ["completed", "done", "recalled"]:
				ebuttons.append([tr_key("ui.s0247"), {"type": "expedition", "op": "recall", "expedition_id": eid, "id": eid}])
			_add_grid_row(evbox, [
				{"text": "#" + str(eid), "min_w": 72, "center": true},
				{"text": _exp_phase_zh(e) if str(e.get("phase", "")) != "" else estatus_zh, "min_w": 96, "center": true},
				{"text": "、".join(names) if not names.is_empty() else "—", "min_w": 175, "expand": true, "ratio": 1.1},
				{"text": "｜".join(d_parts) if not d_parts.is_empty() else "—", "min_w": 200, "expand": true, "ratio": 1.2},
				{"min_w": 84, "buttons": ebuttons},
			], false, ei)
			exp_extras.append([e, eid])
		sys_box.add_child(etbl[0])
		for pair in exp_extras:
			var e: Dictionary = pair[0]
			var eid = pair[1]
			for dline in _exp_detail_lines(e):
				_sys_row(dline, [])
			if e.get("map_preview", null) != null:
				_add_map_preview_row(e.get("map_preview"),
					tr_key("ui.s0248") % str(eid), e)
			elif not _exp_party_members(e).is_empty():
				_add_map_preview_row({"w": 40, "h": 40, "terrain": []},
					tr_key("ui.s0248") % str(eid), e)
		return
	if sys_mode == "trade":
		var trade: Dictionary = snap.get("trade", {}) \
			if snap.get("trade") is Dictionary else {}
		var stock: Dictionary = snap.get("stock", {}) \
			if snap.get("stock") is Dictionary else {}
		var caravan = trade.get("caravan", null)
		var batteries := int(trade.get("batteries", 0))
		var comm_avail := bool(trade.get("comm_available", false))
		var comm_kind := str(trade.get("comm_kind", ""))
		var comm_name := str({"terminal": tr_key("ui.s0249"), "relay": tr_key("ui.s0250"), "none": tr_key("ui.s0177"), "": tr_key("ui.s0177")}.get(comm_kind, comm_kind))
		var catalogue: Array = trade.get("remote_catalogue", []) \
			if trade.get("remote_catalogue") is Array else []
		var orders: Array = trade.get("remote_orders", []) \
			if trade.get("remote_orders") is Array else []

		# Status banner
		var tb := _make_info_banner()
		var tv: VBoxContainer = tb[1]
		var top_line := HBoxContainer.new()
		top_line.add_theme_constant_override("separation", 8)
		if item_textures.has("standard_battery"):
			var bico := TextureRect.new()
			bico.texture = item_textures["standard_battery"]
			bico.custom_minimum_size = Vector2(20, 20)
			bico.expand_mode = TextureRect.EXPAND_IGNORE_SIZE
			bico.stretch_mode = TextureRect.STRETCH_KEEP_ASPECT_CENTERED
			top_line.add_child(bico)
		var tl := Label.new()
		var c_state := tr_key("ui.s0251") % [int(caravan.get("leaves_tick", 0)), int(snap.get("tick", 0))] \
			if caravan is Dictionary \
			else tr_key("ui.s0252") % [int(trade.get("next_arrival_tick", 0)), int(snap.get("tick", 0))]
		tl.text = tr_key("ui.s0253") % [batteries, c_state]
		tl.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
		tl.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		top_line.add_child(tl)
		tv.add_child(top_line)

		var rmeta: Array[String] = []
		if comm_avail:
			rmeta.append(tr_key("ui.s0254") % comm_name)
		else:
			rmeta.append(tr_key("ui.s0255"))
		if trade.get("remote_markup", null) != null:
			rmeta.append(tr_key("ui.s0256") + _markup_text(float(trade.get("remote_markup", 0.0))))
		if trade.get("remote_delivery_ticks", null) != null:
			rmeta.append(tr_key("ui.s0257") % int(trade.get("remote_delivery_ticks", 0)))
		if trade.get("remote_fee", null) != null:
			rmeta.append(tr_key("ui.s0258") % _fmt_num(trade.get("remote_fee")))
		var ml := Label.new()
		ml.text = "｜".join(rmeta)
		ml.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
		ml.add_theme_color_override("font_color", Color(0.24, 0.46, 0.28) if comm_avail else Color(0.62, 0.40, 0.20))
		ml.add_theme_font_size_override("font_size", clampi(content_font_size - 1, 11, 19))
		tv.add_child(ml)

		# Category filter counts across caravan + remote catalogue
		var t_cats := ["all", "food", "material", "textile", "medical", "combat"]
		var t_counts: Dictionary = {"all": 0, "food": 0, "material": 0, "textile": 0, "medical": 0, "combat": 0}
		var seen_items: Dictionary = {}
		if caravan is Dictionary and caravan.get("prices") is Dictionary:
			for it_k in (caravan["prices"] as Dictionary).keys():
				var ks := str(it_k)
				seen_items[ks] = true
				t_counts["all"] = int(t_counts["all"]) + 1
				var ck := _item_category_id(ks)
				t_counts[ck] = int(t_counts.get(ck, 0)) + 1
		for entry in catalogue:
			if entry is Dictionary:
				var ks := str(entry.get("item", ""))
				if ks != "" and not seen_items.has(ks):
					seen_items[ks] = true
					t_counts["all"] = int(t_counts["all"]) + 1
					var ck := _item_category_id(ks)
					t_counts[ck] = int(t_counts.get(ck, 0)) + 1
		var tcat_row := HFlowContainer.new()
		tcat_row.add_theme_constant_override("h_separation", 6)
		tcat_row.add_theme_constant_override("v_separation", 4)
		var tc_lbl := Label.new()
		tc_lbl.text = tr_key("ui.s0187")
		tc_lbl.custom_minimum_size = Vector2(48, 0)
		tc_lbl.size_flags_vertical = Control.SIZE_SHRINK_CENTER
		tc_lbl.add_theme_color_override("font_color", COL_WOOD)
		tcat_row.add_child(tc_lbl)
		for ck in t_cats:
			var cap_ck: String = ck
			var tcb := Button.new()
			tcb.text = "%s (%d)" % [_item_category_label(ck), int(t_counts.get(ck, 0))]
			tcb.focus_mode = Control.FOCUS_NONE
			_style_filter_btn(tcb, trade_cat_filter == ck)
			tcb.pressed.connect(func() -> void:
				trade_cat_filter = cap_ck
				sys_built_sig = ""
				_rebuild_systems_window(true))
			tcat_row.add_child(tcb)
		tv.add_child(tcat_row)
		sys_box.add_child(tb[0])

		var cat_rank_t := {"food": 0, "material": 1, "textile": 2, "medical": 3, "combat": 4}

		# Caravan trade table (when caravan is present)
		if caravan is Dictionary:
			var prices: Dictionary = caravan.get("prices", {}) if caravan.get("prices") is Dictionary else {}
			var cstock: Dictionary = caravan.get("stock", {}) if caravan.get("stock") is Dictionary else {}
			var c_items: Array = []
			for it_k in prices.keys():
				var ks := str(it_k)
				if trade_cat_filter != "all" and _item_category_id(ks) != trade_cat_filter:
					continue
				c_items.append(ks)
			c_items.sort_custom(func(a: String, b: String) -> bool:
				var ra := int(cat_rank_t.get(_item_category_id(a), 9))
				var rb := int(cat_rank_t.get(_item_category_id(b), 9))
				return ra < rb if ra != rb else I18n.item_name(a) < I18n.item_name(b))
			_sys_section_title(tr_key("ui.s0259") % c_items.size())
			var ctbl := _make_table_panel()
			var cvbox: VBoxContainer = ctbl[1]
			_add_grid_row(cvbox, [
				{"text": tr_key("ui.s0260"), "min_w": 150, "expand": true, "ratio": 1.2},
				{"text": tr_key("ui.s0261"), "min_w": 78, "center": true},
				{"text": tr_key("ui.s0262"), "min_w": 64, "center": true},
				{"text": tr_key("ui.s0263"), "min_w": 64, "center": true},
				{"text": tr_key("ui.s0264"), "min_w": 78, "center": true},
				{"text": tr_key("ui.s0022"), "min_w": 200, "center": true},
			], true, 0)
			if c_items.is_empty():
				_add_grid_row(cvbox, [
					{"text": tr_key("ui.s0265"), "min_w": 200, "expand": true, "color": Color(0.48, 0.44, 0.38)},
				], false, 0)
			for ci in range(c_items.size()):
				var item: String = c_items[ci]
				var pr: Dictionary = prices[item] if prices[item] is Dictionary else {}
				_add_grid_row(cvbox, [
					{"text": I18n.item_name(item), "min_w": 150, "expand": true, "ratio": 1.2, "icon": item_textures.get(item, null)},
					{"text": str(int(cstock.get(item, 0))), "min_w": 78, "center": true},
					{"text": str(int(pr.get("buy", 0))), "min_w": 64, "center": true},
					{"text": str(int(pr.get("sell", 0))), "min_w": 64, "center": true},
					{"text": str(int(stock.get(item, 0))), "min_w": 78, "center": true},
					{"min_w": 200, "buttons": [
						[tr_key("ui.s0266"), {"type": "trade", "op": "buy", "item": item, "amount": 1}],
						[tr_key("ui.s0267"), {"type": "trade", "op": "buy", "item": item, "amount": 5}],
						[tr_key("ui.s0268"), {"type": "trade", "op": "sell", "item": item, "amount": 1}],
						[tr_key("ui.s0269"), {"type": "trade", "op": "sell", "item": item, "amount": 5}],
					]},
				], false, ci)
			sys_box.add_child(ctbl[0])

		# Remote catalogue table
		var f_cat: Array = []
		for entry in catalogue:
			if not (entry is Dictionary):
				continue
			var ritem := str(entry.get("item", ""))
			if ritem == "":
				continue
			if trade_cat_filter != "all" and _item_category_id(ritem) != trade_cat_filter:
				continue
			f_cat.append(entry)
		f_cat.sort_custom(func(a: Dictionary, b: Dictionary) -> bool:
			var ia := str(a.get("item", ""))
			var ib := str(b.get("item", ""))
			var ra := int(cat_rank_t.get(_item_category_id(ia), 9))
			var rb := int(cat_rank_t.get(_item_category_id(ib), 9))
			return ra < rb if ra != rb else I18n.item_name(ia) < I18n.item_name(ib))
		_sys_section_title(tr_key("ui.s0270") % [f_cat.size(), catalogue.size()])
		var rtbl := _make_table_panel()
		var rvbox: VBoxContainer = rtbl[1]
		_add_grid_row(rvbox, [
			{"text": tr_key("ui.s0260"), "min_w": 165, "expand": true, "ratio": 1.3},
			{"text": tr_key("ui.s0271"), "min_w": 100, "center": true},
			{"text": tr_key("ui.s0272"), "min_w": 115, "center": true},
			{"text": tr_key("ui.s0264"), "min_w": 82, "center": true},
			{"text": tr_key("ui.s0207"), "min_w": 145, "center": true},
		], true, 0)
		if catalogue.is_empty():
			_add_grid_row(rvbox, [
				{"text": tr_key("ui.s0273"), "min_w": 200, "expand": true, "color": Color(0.48, 0.44, 0.38)},
			], false, 0)
		elif f_cat.is_empty():
			_add_grid_row(rvbox, [
				{"text": tr_key("ui.s0274"), "min_w": 200, "expand": true, "color": Color(0.48, 0.44, 0.38)},
			], false, 0)
		else:
			for ri in range(f_cat.size()):
				var entry: Dictionary = f_cat[ri]
				var ritem := str(entry.get("item", ""))
				_add_grid_row(rvbox, [
					{"text": I18n.item_name(ritem), "min_w": 165, "expand": true, "ratio": 1.3, "icon": item_textures.get(ritem, null)},
					{"text": _item_category_label(_item_category_id(ritem)), "min_w": 100, "center": true},
					{"text": _fmt_num(entry.get("price", null)) + tr_key("ui.s0275"), "min_w": 115, "center": true},
					{"text": str(int(stock.get(ritem, 0))), "min_w": 82, "center": true},
					{"min_w": 145, "buttons": [
						[tr_key("ui.s0276"), {"type": "trade", "op": "order", "item": ritem, "amount": 1, "count": 1}, not comm_avail, tr_key("ui.s0277")],
						[tr_key("ui.s0278"), {"type": "trade", "op": "order", "item": ritem, "amount": 5, "count": 5}, not comm_avail, tr_key("ui.s0277")],
					]},
				], false, ri, not comm_avail)
		sys_box.add_child(rtbl[0])

		# Remote orders table
		_sys_section_title(tr_key("ui.s0279") % orders.size())
		var otbl := _make_table_panel()
		var ovbox: VBoxContainer = otbl[1]
		_add_grid_row(ovbox, [
			{"text": tr_key("ui.s0190"), "min_w": 165, "expand": true, "ratio": 1.2},
			{"text": tr_key("ui.s0280"), "min_w": 64, "center": true},
			{"text": tr_key("ui.s0281"), "min_w": 88, "center": true},
			{"text": tr_key("ui.s0016"), "min_w": 88, "center": true},
			{"text": tr_key("ui.s0282"), "min_w": 145, "center": true},
			{"text": tr_key("ui.s0022"), "min_w": 96, "center": true},
		], true, 0)
		if orders.is_empty():
			_add_grid_row(ovbox, [
				{"text": tr_key("ui.s0283"), "min_w": 200, "expand": true, "color": Color(0.48, 0.44, 0.38)},
			], false, 0)
		else:
			for oi in range(orders.size()):
				var o = orders[oi]
				if not (o is Dictionary):
					continue
				var oid := int(o.get("id", -1))
				var oitem := str(o.get("item", ""))
				var ostatus := str(o.get("status", ""))
				var ostatus_zh := str({"pending": tr_key("ui.s0284"), "ordered": tr_key("ui.s0285"), "in_transit": tr_key("ui.s0286"),
					"shipping": tr_key("ui.s0286"), "delivered": tr_key("ui.s0287"), "arrived": tr_key("ui.s0287"),
					"completed": tr_key("ui.s0065"), "cancelled": tr_key("ui.s0108"), "canceled": tr_key("ui.s0108"),
					"failed": tr_key("ui.s0288")}.get(ostatus, ostatus))
				var eta := int(o.get("eta_tick", 0))
				var eta_text := tr_key("ui.s0289") % [eta, maxi(0, eta - int(snap.get("tick", 0)))] if eta > 0 else "—"
				var obuttons: Array = []
				if ostatus not in ["delivered", "arrived", "completed", "cancelled", "canceled", "failed"]:
					obuttons.append([tr_key("ui.s0290"), {"type": "trade", "op": "cancel_order", "order_id": oid}])
				_add_grid_row(ovbox, [
					{"text": "#%d %s" % [oid, I18n.item_name(oitem)], "min_w": 165, "expand": true, "ratio": 1.2, "icon": item_textures.get(oitem, null)},
					{"text": "×%d" % int(o.get("count", 0)), "min_w": 64, "center": true},
					{"text": _fmt_num(o.get("cost", null)) + tr_key("ui.s0275"), "min_w": 88, "center": true},
					{"text": ostatus_zh, "min_w": 88, "center": true},
					{"text": eta_text, "min_w": 145, "center": true},
					{"min_w": 96, "buttons": obuttons},
				], false, oi)
		sys_box.add_child(otbl[0])
		return
	# Factions & Leader tab
	_sys_section_title(tr_key("ui.s0291"))
	var leader: Dictionary = snap.get("leader", {}) \
		if snap.get("leader") is Dictionary else {}
	var leader_id := int(leader.get("id", -1)) if leader.get("id", null) != null else -1
	var leader_name := str(leader.get("name", ""))
	if leader_name == "" or leader_name == "<null>":
		leader_name = pawn_name.call(leader_id) if leader_id >= 0 else tr_key("ui.s0120")
	var leader_mode := str(leader.get("mode", ""))
	var leader_mode_zh := str({"appointed": tr_key("ui.s0292"), "appointment": tr_key("ui.s0292"),
		"manual": tr_key("ui.s0292"), "elected": tr_key("ui.s0293"), "election": tr_key("ui.s0293"),
		"vote": tr_key("ui.s0293"), "voting": tr_key("ui.s0293"), "none": tr_key("ui.s0294"),
		"": tr_key("ui.s0294")}.get(leader_mode, leader_mode))
	var appointed_id := int(leader.get("appointed_id", -1)) if leader.get("appointed_id", null) != null else -1
	var leader_line := tr_key("ui.s0295") % [leader_name, leader_mode_zh]
	if appointed_id >= 0:
		leader_line += tr_key("ui.s0296") % pawn_name.call(appointed_id)
	if leader.get("work_bonus", null) != null:
		leader_line += tr_key("ui.s0297") + _bonus_text(float(leader.get("work_bonus", 0.0)))
	if leader.is_empty():
		leader_line += tr_key("ui.s0298")
	var lbanner := _make_info_banner()
	var lh := HBoxContainer.new()
	lh.add_theme_constant_override("separation", 6)
	var ltxt := Label.new()
	ltxt.text = leader_line
	ltxt.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
	ltxt.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	ltxt.size_flags_vertical = Control.SIZE_SHRINK_CENTER
	lh.add_child(ltxt)
	var b_clear := Button.new()
	b_clear.text = tr_key("ui.s0299")
	b_clear.focus_mode = Control.FOCUS_NONE
	b_clear.disabled = appointed_id < 0 and leader_mode != "appointed"
	b_clear.tooltip_text = tr_key("ui.s0300")
	b_clear.pressed.connect(func() -> void: _sys_cmd({"type": "leader", "op": "clear_appointment"}))
	lh.add_child(b_clear)
	var b_elect := Button.new()
	b_elect.text = tr_key("ui.s0301")
	b_elect.focus_mode = Control.FOCUS_NONE
	b_elect.pressed.connect(func() -> void: _sys_cmd({"type": "leader", "op": "elect"}))
	lh.add_child(b_elect)
	(lbanner[1] as VBoxContainer).add_child(lh)
	sys_box.add_child(lbanner[0])

	var votes: Array = leader.get("votes", []) if leader.get("votes") is Array else []
	var vtbl := _make_table_panel()
	var vvbox: VBoxContainer = vtbl[1]
	_add_grid_row(vvbox, [
		{"text": tr_key("ui.s0229"), "min_w": 180, "expand": true, "ratio": 1.3},
		{"text": tr_key("ui.s0302"), "min_w": 80, "center": true},
		{"text": tr_key("ui.s0303"), "min_w": 90, "center": true},
		{"text": tr_key("ui.s0022"), "min_w": 120, "center": true},
	], true, 0)
	if votes.is_empty():
		_add_grid_row(vvbox, [
			{"text": tr_key("ui.s0304"), "min_w": 200, "expand": true, "color": Color(0.48, 0.44, 0.38)},
		], false, 0)
	else:
		for vi in range(votes.size()):
			var v = votes[vi]
			if not (v is Dictionary):
				continue
			var vpid := int(v.get("pawn_id", -1))
			var vname := str(v.get("name", ""))
			if vname == "" or vname == "<null>":
				vname = pawn_name.call(vpid)
			var is_ldr := vpid >= 0 and vpid == leader_id
			_add_grid_row(vvbox, [
				{"text": ("★ " if is_ldr else "") + vname, "min_w": 180, "expand": true, "ratio": 1.3, "color": COL_VERMILION if is_ldr else COL_INK},
				{"text": _fmt_num(v.get("votes", null)), "min_w": 80, "center": true},
				{"text": _fmt_num(v.get("score", null)) if v.get("score", null) != null else "—", "min_w": 90, "center": true},
				{"min_w": 120, "buttons": [
					[tr_key("ui.s0305"), {"type": "leader", "op": "appoint", "pawn_id": vpid}, vpid < 0 or vpid == appointed_id, tr_key("ui.s0306") if vpid == appointed_id else ""],
				]},
			], false, vi)
	sys_box.add_child(vtbl[0])

	# Leader work assignments (reads action_id, reason, status — never pawn name!)
	_sys_section_title(tr_key("ui.s0307"))
	var assignments = leader.get("assignments", null)
	var assign_rows: Array = []  # [pawn_id, task_text, reason_text, status_text]
	var status_map := {"active": tr_key("ui.s0199"), "accepted": tr_key("ui.s0308"), "refused": tr_key("ui.s0309"),
		"pending": tr_key("ui.s0310"), "done": tr_key("ui.s0065"), "expired": tr_key("ui.s0311")}
	if assignments is Dictionary:
		for k in assignments.keys():
			var av = assignments[k]
			var task_t := ""
			var rsn_t := "—"
			var st_t := "—"
			if av is Dictionary:
				task_t = _assignment_text({"action_id": av.get("action_id", ""), "task": av.get("task", ""), "group": av.get("group", ""), "role": av.get("role", ""), "kind": av.get("kind", "")})
				if str(av.get("reason", "")) not in ["", "<null>"]:
					rsn_t = str(av.get("reason", ""))
				elif str(av.get("detail", "")) not in ["", "<null>"]:
					rsn_t = str(av.get("detail", ""))
				var raw_st := str(av.get("status", ""))
				if raw_st not in ["", "<null>"]:
					st_t = str(status_map.get(raw_st, raw_st))
			else:
				task_t = _assignment_text(av)
			assign_rows.append([int(k), task_t, rsn_t, st_t])
	elif assignments is Array:
		for a in assignments:
			if a is Dictionary:
				var task_t := _assignment_text({"action_id": a.get("action_id", ""), "task": a.get("task", ""), "group": a.get("group", ""), "role": a.get("role", ""), "kind": a.get("kind", "")})
				var rsn_t := str(a.get("reason", a.get("detail", "")))
				if rsn_t in ["", "<null>"]:
					rsn_t = "—"
				var raw_st := str(a.get("status", ""))
				var st_t := str(status_map.get(raw_st, raw_st)) if raw_st not in ["", "<null>"] else "—"
				assign_rows.append([int(a.get("pawn_id", a.get("id", -1))), task_t, rsn_t, st_t])
	if assign_rows.is_empty():
		for p in snap.get("pawns", []):
			if p is Dictionary and p.get("leader_assignment", null) is Dictionary:
				var la: Dictionary = p["leader_assignment"]
				var task_t := _assignment_text({"action_id": la.get("action_id", ""), "task": la.get("task", ""), "group": la.get("group", ""), "role": la.get("role", ""), "kind": la.get("kind", "")})
				var rsn_t := str(la.get("reason", la.get("detail", "")))
				if rsn_t in ["", "<null>"]:
					rsn_t = "—"
				var raw_st := str(la.get("status", ""))
				var st_t := str(status_map.get(raw_st, raw_st)) if raw_st not in ["", "<null>"] else "—"
				if task_t != "" or rsn_t != "—":
					assign_rows.append([int(p.get("id", -1)), task_t, rsn_t, st_t])
	assign_rows.sort_custom(func(a: Array, b: Array) -> bool:
		return int(a[0]) < int(b[0]))
	var astbl := _make_table_panel()
	var asvbox: VBoxContainer = astbl[1]
	_add_grid_row(asvbox, [
		{"text": tr_key("ui.s0229"), "min_w": 150, "expand": true, "ratio": 0.9},
		{"text": tr_key("ui.s0312"), "min_w": 140, "expand": true, "ratio": 0.9},
		{"text": tr_key("ui.s0313"), "min_w": 180, "expand": true, "ratio": 1.3},
		{"text": tr_key("ui.s0016"), "min_w": 84, "center": true},
	], true, 0)
	if assign_rows.is_empty():
		_add_grid_row(asvbox, [
			{"text": tr_key("ui.s0314"), "min_w": 200, "expand": true, "color": Color(0.48, 0.44, 0.38)},
		], false, 0)
	else:
		for ai in range(assign_rows.size()):
			var ar: Array = assign_rows[ai]
			var apid := int(ar[0])
			var ap := _find_pawn(apid)
			var amark := "★ " if apid >= 0 and apid == leader_id else ""
			var aaway := tr_key("ui.s0315") if bool(ap.get("away", false)) else ""
			var task_disp := str(ar[1]) if str(ar[1]) != "" else "—"
			_add_grid_row(asvbox, [
				{"text": amark + pawn_name.call(apid) + aaway, "min_w": 150, "expand": true, "ratio": 0.9},
				{"text": task_disp, "min_w": 140, "expand": true, "ratio": 0.9},
				{"text": str(ar[2]), "min_w": 180, "expand": true, "ratio": 1.3},
				{"text": str(ar[3]), "min_w": 84, "center": true},
			], false, ai)
	sys_box.add_child(astbl[0])

	# Factions & grievances table
	_sys_section_title(tr_key("ui.s0316"))
	var factions: Dictionary = snap.get("factions", {}) if snap.get("factions") is Dictionary else {}
	var groups: Array = factions.get("groups", []) if factions.get("groups") is Array else []
	var ftbl := _make_table_panel()
	var fvbox: VBoxContainer = ftbl[1]
	_add_grid_row(fvbox, [
		{"text": tr_key("ui.s0317"), "min_w": 115},
		{"text": tr_key("ui.s0229"), "min_w": 280, "expand": true, "ratio": 1.8},
		{"text": tr_key("ui.s0318"), "min_w": 90, "center": true},
	], true, 0)
	if groups.is_empty():
		_add_grid_row(fvbox, [
			{"text": tr_key("ui.s0319"), "min_w": 200, "expand": true, "color": Color(0.48, 0.44, 0.38)},
		], false, 0)
	else:
		for gi in range(groups.size()):
			var g = groups[gi]
			if not (g is Dictionary):
				continue
			var names: Array[String] = []
			for mid in g.get("members", []):
				names.append(pawn_name.call(int(mid)))
			var gr := int(round(float(g.get("grievance", 0.0))))
			var gr_col := Color(0.72, 0.22, 0.16) if gr >= 60 else (Color(0.72, 0.44, 0.14) if gr >= 30 else Color(0.24, 0.50, 0.28))
			_add_grid_row(fvbox, [
				{"text": I18n.faction_name(str(g.get("faction", ""))), "min_w": 115},
				{"text": "、".join(names) if not names.is_empty() else "—", "min_w": 280, "expand": true, "ratio": 1.8},
				{"text": str(gr), "min_w": 90, "center": true, "color": gr_col},
			], false, gi)
	sys_box.add_child(ftbl[0])

	# Faction demands table
	var demands: Array = factions.get("demands", []) if factions.get("demands") is Array else []
	_sys_section_title(tr_key("ui.s0320") % demands.size())
	var dtbl := _make_table_panel()
	var dvbox: VBoxContainer = dtbl[1]
	_add_grid_row(dvbox, [
		{"text": tr_key("ui.s0317"), "min_w": 110},
		{"text": tr_key("ui.s0321"), "min_w": 115},
		{"text": tr_key("ui.s0016"), "min_w": 80, "center": true},
		{"text": tr_key("ui.s0322"), "min_w": 220, "expand": true, "ratio": 1.5},
		{"text": tr_key("ui.s0022"), "min_w": 118, "center": true},
	], true, 0)
	if demands.is_empty():
		_add_grid_row(dvbox, [
			{"text": tr_key("ui.s0323"), "min_w": 200, "expand": true, "color": Color(0.48, 0.44, 0.38)},
		], false, 0)
	else:
		for di in range(demands.size()):
			var d = demands[di]
			if not (d is Dictionary):
				continue
			var did := int(d.get("id", -1))
			var status := str(d.get("status", ""))
			var st_zh := str({"pending": tr_key("ui.s0310"), "accepted": tr_key("ui.s0308"),
				"met": tr_key("ui.s0324"), "fulfilled": tr_key("ui.s0324"),
				"refused": tr_key("ui.s0309"), "expired": tr_key("ui.s0311")}.get(status, status))
			var d_col := Color(0.72, 0.24, 0.16) if status in ["expired", "refused"] else (Color(0.24, 0.50, 0.28) if status in ["met", "fulfilled"] else Color(0.68, 0.44, 0.14))
			var detail_txt := tr_key("ui.s0325") % int(d.get("deadline_tick", 0))
			var tgt_cnt := int(d.get("target_count", 0))
			if tgt_cnt > 0:
				detail_txt += "｜%s %d/%d" % [I18n.demand_name(str(d.get("kind", ""))),
					int(d.get("current_count", 0)), tgt_cnt]
			var buttons: Array = []
			if status == "pending":
				buttons = [
					[tr_key("ui.s0326"), {"type": "faction", "op": "accept", "demand_id": did}],
					[tr_key("ui.s0327"), {"type": "faction", "op": "refuse", "demand_id": did}],
				]
			_add_grid_row(dvbox, [
				{"text": I18n.faction_name(str(d.get("faction", ""))), "min_w": 110},
				{"text": I18n.demand_name(str(d.get("kind", ""))), "min_w": 115},
				{"text": st_zh, "min_w": 80, "center": true, "color": d_col},
				{"text": detail_txt, "min_w": 220, "expand": true, "ratio": 1.5},
				{"min_w": 118, "buttons": buttons},
			], false, di)
	sys_box.add_child(dtbl[0])

func _draw_animal(a: Dictionary) -> void:
	var sp := str(a.get("species", ""))
	var v := _animal_visual_state("a" + str(a.get("id", sp)),
		float(a.get("x", 0)), float(a.get("y", 0)))
	var pos: Vector2 = v["pos"]
	var moving := elapsed_total - float(v["last_move"]) < 0.7
	var frame := _animal_frame_name(a, moving)
	var c := Vector2(pos.x + 0.5, pos.y + 0.88) * TILE
	var col: Color = ANIMAL_COLORS.get(sp, Color(0.8, 0.8, 0.8))
	var r := TILE * (0.34 if sp == "deer" else 0.26)
	_draw_ellipse_shadow(c + Vector2(0, 2), TILE * 0.4, 0.26)
	if int(a.get("id", -1)) == selected_animal_id and selected_animal_id >= 0:
		draw_arc(c + Vector2(0, -r * 0.5), TILE * 0.58, 0.0, TAU, 24, Color(0.96, 0.78, 0.28, 0.95), 2.2)
	var frames: Dictionary = animal_frames.get(sp, {})
	var tex: Texture2D = frames.get(frame, frames.get("idle", null))
	if tex:
		var w_px := TILE * float({"rabbit": 0.8, "chicken": 0.78,
			"fox": 1.05, "deer": 1.12, "goat": 1.05,
			"wolf": 1.1}.get(sp, 0.9))
		var h_px := w_px * float(tex.get_height()) / float(maxi(tex.get_width(), 1))
		if h_px > TILE * 1.12:
			h_px = TILE * 1.12
			w_px = h_px * float(tex.get_width()) / float(maxi(tex.get_height(), 1))
		var dst := Rect2(c.x - w_px * 0.5, c.y - h_px, w_px, h_px)
		if float(v["face"]) < 0.0:
			dst = Rect2(dst.end.x, dst.position.y, -dst.size.x, dst.size.y)
		draw_texture_rect(tex, dst, false)
		if frame == "sleep":
			draw_string(ui_font, c + Vector2(TILE * 0.3, -TILE * 0.72),
				tr_key("ui.s0328"), HORIZONTAL_ALIGNMENT_LEFT, -1,
				clampi(content_font_size - 2, 10, 22), Color.WHITE)
	else:
		# Fallback shapes until animal PNGs are committed.
		var bc := c + Vector2(0, -r * 0.9)
		draw_circle(bc, r, col)
		draw_arc(bc, r, 0.0, TAU, 16, col.darkened(0.4), 1.5)
		draw_circle(bc + Vector2(r * 0.75, -r * 0.45), r * 0.48, col)
		if sp == "goat" or sp == "deer":
			draw_line(bc + Vector2(r * 0.6, -r * 0.85),
				bc + Vector2(r * 0.45, -r * 1.35), Color(0.45, 0.38, 0.30), 2.0)
			draw_line(bc + Vector2(r * 0.9, -r * 0.85),
				bc + Vector2(r * 1.05, -r * 1.35), Color(0.45, 0.38, 0.30), 2.0)
		if sp == "chicken":
			draw_circle(bc + Vector2(r * 1.05, -r * 0.55), r * 0.22,
				Color(0.85, 0.30, 0.22))
	if bool(a.get("tamed", false)):
		draw_string(ui_font, c + Vector2(r * 0.7, -r * 1.1),
			tr_key("ui.s0329") if bool(a.get("pet", false)) else tr_key("ui.s0330"),
			HORIZONTAL_ALIGNMENT_LEFT, -1,
			clampi(content_font_size - 2, 10, 22), Color.WHITE)
	elif bool(a.get("tame_designated", false)):
		draw_string(ui_font, c + Vector2(r * 0.7, -r * 1.1), tr_key("ui.s0331"),
			HORIZONTAL_ALIGNMENT_LEFT, -1,
			clampi(content_font_size - 2, 10, 22), Color.WHITE)
	if bool(a.get("hunt_designated", false)) \
			or bool(a.get("slaughter_designated", false)):
		draw_string(ui_font, c + Vector2(-r * 1.5, -r * 1.1),
			tr_key("ui.s0332") if bool(a.get("hunt_designated", false)) else tr_key("ui.s0333"),
			HORIZONTAL_ALIGNMENT_LEFT, -1,
			clampi(content_font_size - 2, 10, 22), Color.WHITE)
	if cam.zoom.x >= 0.85:
		var fs := clampi(content_font_size - 3, 9, 22)
		draw_string_outline(ui_font, c + Vector2(-14, r + 13),
			I18n.animal_name(sp),
			HORIZONTAL_ALIGNMENT_LEFT, -1, fs, 4,
			Color(0.16, 0.13, 0.10, 0.85))
		draw_string(ui_font, c + Vector2(-14, r + 13),
			I18n.animal_name(sp),
			HORIZONTAL_ALIGNMENT_LEFT, -1, fs, COL_PAPER_TEXT)

func _draw_caravan(cdata: Dictionary) -> void:
	# T-WEB-102 (Hu: pack animal wrong size/cargo): merchant at pawn
	# height (1.5 TILE) beside a full-size pack donkey (obj_caravan,
	# saddlebags+crates+bedroll strapped on) 1.65 TILE wide; the old
	# lone 1.45-TILE sprite had no merchant and read undersized.
	var c := Vector2(float(cdata.get("x", 0)) + 0.5,
		float(cdata.get("y", 0)) + 0.6) * TILE
	var base_y := c.y + TILE * 0.28
	_draw_ellipse_shadow(c + Vector2(0, TILE * 0.28),
		TILE * 1.05, 0.32)
	if caravan_tex != null:
		var cw := TILE * 1.65
		var ch := cw * float(caravan_tex.get_height()) / maxf(1.0, float(caravan_tex.get_width()))
		# content bottom pad ~6% of the square sprite
		draw_texture_rect(caravan_tex, Rect2(c.x + TILE * 0.55 - cw * 0.5, base_y - ch * 0.94, cw, ch), false)
	else:
		draw_string(ui_font, c + Vector2(-TILE * 0.32, TILE * 0.22),
			tr_key("ui.s0334"), HORIZONTAL_ALIGNMENT_LEFT, -1,
			clampi(int(TILE * 0.85), 16, 40), Color.WHITE)
	var man_tex: Texture2D = pawn_textures.get(0, null)
	if man_tex != null:
		var mh := TILE * 1.5
		var mw := mh * float(man_tex.get_width()) / maxf(1.0, float(man_tex.get_height()))
		draw_texture_rect(man_tex, Rect2(c.x - TILE * 0.72 - mw * 0.5, base_y - mh, mw, mh), false)
	var fs := clampi(content_font_size - 2, 10, 22)
	draw_string_outline(ui_font, c + Vector2(-16, -TILE * 1.05),
		tr_key("ui.s0335"), HORIZONTAL_ALIGNMENT_LEFT, -1, fs, 4,
		Color(0.16, 0.13, 0.10, 0.85))
	draw_string(ui_font, c + Vector2(-16, -TILE * 1.05), tr_key("ui.s0335"),
		HORIZONTAL_ALIGNMENT_LEFT, -1, fs, COL_PAPER_TEXT)


# Hostile (snapshot.hostiles): dark-red body, marker, name and HP
# bar above the head. Dead hostiles render faded with an ✕.
func _draw_hostile(hdata: Dictionary) -> void:
	var alive := bool(hdata.get("alive", true))
	var c := Vector2(float(hdata.get("x", 0)) + 0.5,
		float(hdata.get("y", 0)) + 0.55) * TILE
	var body := Color(0.62, 0.20, 0.16) if alive \
		else Color(0.45, 0.42, 0.40, 0.55)
	_draw_ellipse_shadow(c + Vector2(0, TILE * 0.34), TILE * 0.36, 0.34)
	if alive and targeted_hostile_id != null \
			and str(hdata.get("id", "")) == str(targeted_hostile_id):
		draw_arc(c, TILE * 0.58, 0.0, TAU, 24, COL_VERMILION, 2.5)
	# Wolf hostiles use the animal wolf walk frames; raiders keep
	# the pawn-scale body + weapon slash below.
	var wolf_frames: Dictionary = animal_frames.get("wolf", {})
	var wolf_tex: Texture2D = null
	if alive and str(hdata.get("kind", "")) == "wolf":
		var wframe := "walk1" if fmod(elapsed_total / 0.24 \
			+ float(int(hdata.get("id", 0))), 2.0) < 1.0 else "walk2"
		wolf_tex = wolf_frames.get(wframe, wolf_frames.get("idle", null))
	elif hostile_raider_tex != null and str(hdata.get("kind", "")) != "wolf":
		wolf_tex = hostile_raider_tex
	if wolf_tex:
		var ww := TILE * 1.15
		var wh := ww * float(wolf_tex.get_height()) / float(maxi(wolf_tex.get_width(), 1))
		var hmod := Color.WHITE if alive else Color(0.55, 0.50, 0.48, 0.55)
		draw_texture_rect(wolf_tex,
			Rect2(c.x - ww * 0.5, c.y + TILE * 0.3 - wh, ww, wh), false, hmod)
	else:
		draw_circle(c + Vector2(0, 2), TILE * 0.34, body)
	if not wolf_tex:
		draw_arc(c + Vector2(0, 2), TILE * 0.34, 0.0, TAU, 18,
			body.darkened(0.45), 1.8)
		draw_circle(c + Vector2(0, -TILE * 0.42), TILE * 0.22,
			Color(0.92, 0.74, 0.60) if alive else body)
		draw_arc(c + Vector2(0, -TILE * 0.42), TILE * 0.22, 0.0, TAU, 16,
			body.darkened(0.45), 1.5)
		if alive:
			draw_line(c + Vector2(TILE * 0.22, -TILE * 0.05),
				c + Vector2(TILE * 0.52, -TILE * 0.48),
				Color(0.85, 0.87, 0.90), 2.4)
			var wid := _weapon_id_of(hdata.get("weapon", null))
			draw_string(ui_font, c + Vector2(TILE * 0.34, -TILE * 0.52),
				tr_key("ui.s0336"), HORIZONTAL_ALIGNMENT_LEFT, -1,
				clampi(content_font_size - 2, 10, 22), Color.WHITE)
			if wid != "" and cam.zoom.x >= 0.85:
				draw_string(ui_font, c + Vector2(TILE * 0.42, TILE * 0.42),
					I18n.weapon_name(wid), HORIZONTAL_ALIGNMENT_LEFT, -1,
					clampi(content_font_size - 4, 9, 20), COL_PAPER_TEXT)
		else:
			draw_string(ui_font, c + Vector2(-6, 5), "✕",
				HORIZONTAL_ALIGNMENT_LEFT, -1, 16, Color(0.25, 0.22, 0.20))
	# Name + HP bar above head (bar hidden when core sends no HP).
	var nm := _hostile_name_text(hdata)
	var hcover := _cover_pct(hdata.get("cover", null))
	if hcover >= 0:
		nm += tr_key("ui.s0337") % hcover
	var fs := clampi(content_font_size - 2, 10, 22)
	var nm_w := ui_font.get_string_size(nm,
		HORIZONTAL_ALIGNMENT_LEFT, -1, fs).x
	var nm_pos := Vector2(c.x - nm_w * 0.5, c.y - TILE * 1.04)
	draw_string_outline(ui_font, nm_pos, nm,
		HORIZONTAL_ALIGNMENT_LEFT, -1, fs, 4,
		Color(0.16, 0.10, 0.08, 0.9))
	draw_string(ui_font, nm_pos, nm, HORIZONTAL_ALIGNMENT_LEFT, -1,
		fs, Color(1.0, 0.82, 0.74) if alive else COL_PAPER_TEXT)
	var frac := _hostile_hp_frac(hdata)
	if alive and frac >= 0.0:
		var bw := TILE * 0.92
		var bx := c.x - bw * 0.5
		var by := c.y - TILE * 0.72
		draw_rect(Rect2(bx - 1, by - 1, bw + 2, 6),
			Color(0.14, 0.10, 0.09, 0.85))
		var hcol := COL_VERMILION if frac < 0.35 else \
			(Color(0.88, 0.55, 0.22) if frac < 0.7
			else Color(0.78, 0.30, 0.24))
		draw_rect(Rect2(bx, by, bw * frac, 4), hcol)
		var hp = hdata.get("hp", null)
		var max_hp = hdata.get("max_hp", null)
		if hp != null and max_hp != null and cam.zoom.x >= 0.85:
			var hp_txt := "%s/%s" % [_fmt_num(hp), _fmt_num(max_hp)]
			var hp_w := ui_font.get_string_size(hp_txt,
				HORIZONTAL_ALIGNMENT_LEFT, -1, 10).x
			draw_string(ui_font,
				Vector2(c.x - hp_w * 0.5, by - 3), hp_txt,
				HORIZONTAL_ALIGNMENT_LEFT, -1, 10, COL_PAPER_TEXT)

func _warehouse_rows() -> Array:
	# [{cat, key, label, value}] — dirty_water row merges raw+dirty;
	# unknown stock keys land in the processed bucket, never dropped.
	var stock: Dictionary = snap.get("stock", {}) \
		if snap.get("stock") is Dictionary else {}
	var rows: Array = []
	var known: Dictionary = {}
	for cat_def in WAREHOUSE_CATS:
		for k in cat_def[1]:
			known[k] = true
	for ci in range(WAREHOUSE_CATS.size()):
		var cat_def = WAREHOUSE_CATS[ci]
		for k in cat_def[1]:
			var val := _stock_val(stock, "raw_water") \
				+ _stock_val(stock, "dirty_water") if k == "dirty_water" \
				else _stock_val(stock, k)
			rows.append({"cat": I18n.warehouse_cat_name(str(cat_def[0])), "key": k,
				"label": I18n.item_name(k), "value": val})
		if ci == 1:
			var extra: Array = []
			for k in stock.keys():
				var ks := str(k)
				if not known.has(ks) and ks != "raw_water":
					extra.append(ks)
			extra.sort()
			for ks in extra:
				rows.append({"cat": I18n.warehouse_cat_name(str(cat_def[0])), "key": ks,
					"label": I18n.item_name(ks),
					"value": _stock_val(stock, ks)})
	return rows

func _rebuild_warehouse_window() -> void:
	if not warehouse_box:
		return
	var rows := _warehouse_rows()
	var sig := ""
	for r in rows:
		sig += "%s=%d:%d;" % [r["key"], int(r["value"]),
			_trend_delta(str(r["key"]), int(r["value"]))]
	if sig == warehouse_sig and warehouse_box.get_child_count() > 0:
		return
	warehouse_sig = sig
	for ch in warehouse_box.get_children():
		ch.queue_free()
	var max_val := 1
	for r in rows:
		max_val = maxi(max_val, int(r["value"]))
	var cat_order: Array[String] = []
	var grouped: Dictionary = {}
	for r in rows:
		var cname := str(r["cat"])
		if not grouped.has(cname):
			grouped[cname] = []
			cat_order.append(cname)
		(grouped[cname] as Array).append(r)
	for cname in cat_order:
		var citems: Array = grouped[cname]
		var tbl := _make_table_panel()
		var cvbox: VBoxContainer = tbl[1]
		var hdr_panel := PanelContainer.new()
		var hsb := StyleBoxFlat.new()
		hsb.bg_color = Color(0.86, 0.81, 0.72, 0.96)
		hsb.border_color = Color(0.55, 0.48, 0.39, 0.95)
		hsb.border_width_bottom = 2
		hsb.content_margin_left = 10
		hsb.content_margin_right = 10
		hsb.content_margin_top = 5
		hsb.content_margin_bottom = 5
		hdr_panel.add_theme_stylebox_override("panel", hsb)
		var hh := HBoxContainer.new()
		hdr_panel.add_child(hh)
		var cat_lbl := Label.new()
		cat_lbl.text = cname
		cat_lbl.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		cat_lbl.add_theme_color_override("font_color", Color(0.32, 0.24, 0.18))
		hh.add_child(cat_lbl)
		var cnt_lbl := Label.new()
		cnt_lbl.text = tr_key("ui.s0338") % citems.size()
		cnt_lbl.add_theme_font_size_override("font_size", maxi(13, ui_font_size - 2))
		cnt_lbl.add_theme_color_override("font_color", COL_MUTED)
		hh.add_child(cnt_lbl)
		cvbox.add_child(hdr_panel)
		for ri in range(citems.size()):
			var r: Dictionary = citems[ri]
			var k := str(r["key"])
			var val := int(r["value"])
			var d := _trend_delta(k, val)
			var rpanel := PanelContainer.new()
			var rsb := StyleBoxFlat.new()
			rsb.bg_color = Color(0.953, 0.925, 0.882, 0.96) if ri % 2 == 0 else Color(0.937, 0.902, 0.847, 0.96)
			rsb.border_color = Color(0.835, 0.784, 0.710, 0.90)
			rsb.border_width_bottom = 1
			rsb.content_margin_left = 10
			rsb.content_margin_right = 10
			rsb.content_margin_top = 5
			rsb.content_margin_bottom = 5
			rpanel.add_theme_stylebox_override("panel", rsb)
			var row := HBoxContainer.new()
			row.add_theme_constant_override("separation", 8)
			rpanel.add_child(row)
			var itex: Texture2D = item_textures.get(k, item_textures.get("raw_water", null) if k == "dirty_water" else null)
			var itr := TextureRect.new()
			itr.custom_minimum_size = Vector2(20, 20)
			itr.expand_mode = TextureRect.EXPAND_IGNORE_SIZE
			itr.stretch_mode = TextureRect.STRETCH_KEEP_ASPECT_CENTERED
			itr.texture = itex
			if val == 0:
				itr.modulate.a = 0.45
			row.add_child(itr)
			var name_lbl := Label.new()
			name_lbl.text = str(r["label"])
			name_lbl.custom_minimum_size = Vector2(92, 0)
			if val == 0:
				name_lbl.add_theme_color_override("font_color", COL_MUTED)
			row.add_child(name_lbl)
			var bar := _make_bar(COL_MOSS if d == 999999 or d >= 0 else COL_VERMILION)
			bar.max_value = float(max_val)
			bar.value = float(val)
			bar.size_flags_horizontal = Control.SIZE_EXPAND_FILL
			bar.custom_minimum_size = Vector2(100, 10)
			var bbg := StyleBoxFlat.new()
			bbg.bg_color = Color(0.84, 0.80, 0.74)
			bbg.set_corner_radius_all(4)
			bar.add_theme_stylebox_override("background", bbg)
			row.add_child(bar)
			var val_lbl := Label.new()
			val_lbl.text = str(val)
			val_lbl.custom_minimum_size = Vector2(46, 0)
			val_lbl.horizontal_alignment = HORIZONTAL_ALIGNMENT_RIGHT
			row.add_child(val_lbl)
			var trend_wrap := HBoxContainer.new()
			trend_wrap.custom_minimum_size = Vector2(94, 0)
			trend_wrap.alignment = BoxContainer.ALIGNMENT_END
			if d == 999999:
				var tl := Label.new()
				tl.text = tr_key("ui.s0339")
				tl.add_theme_font_size_override("font_size", maxi(13, ui_font_size - 2))
				tl.add_theme_color_override("font_color", COL_MUTED)
				trend_wrap.add_child(tl)
			elif d > 0:
				trend_wrap.add_child(_make_badge(tr_key("ui.s0340") % d, Color(0.86, 0.92, 0.84), Color(0.24, 0.44, 0.24), COL_MOSS))
			elif d < 0:
				trend_wrap.add_child(_make_badge(tr_key("ui.s0341") % d, Color(0.96, 0.87, 0.84), COL_VERMILION, COL_VERMILION))
			else:
				var tl2 := Label.new()
				tl2.text = tr_key("ui.s0342")
				tl2.add_theme_font_size_override("font_size", maxi(13, ui_font_size - 2))
				tl2.add_theme_color_override("font_color", COL_MUTED)
				trend_wrap.add_child(tl2)
			row.add_child(trend_wrap)
			cvbox.add_child(rpanel)
		warehouse_box.add_child(tbl[0])

func _setup_architect_window(root: Control) -> void:
	arch_win = _make_modal("arch", 460.0)
	root.add_child(arch_win)
	var v: VBoxContainer = arch_win.setup_chrome(
		tr_key("ui.arch.title"), true, 12, func() -> void: _hide_modal(arch_win))
	v.add_theme_constant_override("separation", 6)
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
	bc.pressed.connect(func() -> void: _hide_modal(arch_win))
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
		_hide_modal(arch_win)
	)
	tool_row.add_child(b_erase)
	var b_fw := Button.new()
	b_fw.text = "" + tr_key("ui.arch.fetch_water")
	b_fw.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	b_fw.focus_mode = Control.FOCUS_NONE
	b_fw.pressed.connect(func() -> void:
		_enter_tool_mode("designate", "", "", "fetch_water")
		_hide_modal(arch_win)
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
		var card := _make_insp_card(Color(0.937, 0.902, 0.847), Color(0.835, 0.784, 0.710), 8, 6)
		var cv := VBoxContainer.new()
		cv.add_theme_constant_override("separation", 5)
		card.add_child(cv)
		var chdr := Label.new()
		chdr.text = I18n.category_name(str(cat))
		chdr.add_theme_color_override("font_color", Color(0.30, 0.42, 0.28))
		cv.add_child(chdr)
		var g := GridContainer.new()
		g.columns = 2
		g.add_theme_constant_override("h_separation", 6)
		g.add_theme_constant_override("v_separation", 4)
		cv.add_child(g)
		for d in by_cat[cat]:
			var st := str(d.get("structure", ""))
			var locked := not bool(d.get("unlocked", true))
			if locked:
				continue  # locked/unimplemented: hidden, not greyed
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
			if locked:
				btn.icon = _get_lock_icon()
				btn.modulate.a = 0.55
			var st_cap := st
			btn.pressed.connect(func() -> void:
				_enter_tool_mode("blueprint", st_cap, "", "")
				_hide_modal(arch_win)
			)
			g.add_child(btn)
		arch_content.add_child(card)

# ---- Prefab Modal ----
func _setup_prefab_window(root: Control) -> void:
	prefab_win = _make_modal("prefab", 420.0)
	root.add_child(prefab_win)
	var v: VBoxContainer = prefab_win.setup_chrome(
		tr_key("ui.prefab.title"), true, 12, func() -> void: _hide_modal(prefab_win))
	v.add_theme_constant_override("separation", 6)
	prefab_content = VBoxContainer.new()
	prefab_content.add_theme_constant_override("separation", 6)
	v.add_child(prefab_content)
	var foot := HBoxContainer.new()
	foot.alignment = BoxContainer.ALIGNMENT_END
	v.add_child(foot)
	var bc := Button.new()
	bc.text = tr_key("ui.prefab.close")
	bc.focus_mode = Control.FOCUS_NONE
	bc.pressed.connect(func() -> void: _hide_modal(prefab_win))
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
		var pcard := _make_insp_card(Color(0.937, 0.902, 0.847), Color(0.835, 0.784, 0.710), 10, 7)
		var row := HBoxContainer.new()
		row.add_theme_constant_override("separation", 8)
		pcard.add_child(row)
		var info_v := VBoxContainer.new()
		info_v.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		info_v.add_theme_constant_override("separation", 4)
		row.add_child(info_v)
		var top_r := HBoxContainer.new()
		top_r.add_theme_constant_override("separation", 6)
		info_v.add_child(top_r)
		var nm_l := Label.new()
		nm_l.text = I18n.structure_name(pid)
		top_r.add_child(nm_l)
		top_r.add_child(_make_badge("%d×%d" % [w, h], Color(0.88, 0.83, 0.75), COL_WOOD, Color(0.76, 0.70, 0.60)))
		var mats_flow := HFlowContainer.new()
		mats_flow.add_theme_constant_override("h_separation", 8)
		mats_flow.add_theme_constant_override("v_separation", 2)
		var tn = pf.get("total_needs", {})
		if tn is Dictionary:
			var tks: Array = (tn as Dictionary).keys()
			tks.sort()
			for k in tks:
				var kid := str(k)
				var mh := HBoxContainer.new()
				mh.add_theme_constant_override("separation", 3)
				if item_textures.has(kid):
					var mit := TextureRect.new()
					mit.texture = item_textures[kid]
					mit.custom_minimum_size = Vector2(18, 18)
					mit.expand_mode = TextureRect.EXPAND_IGNORE_SIZE
					mit.stretch_mode = TextureRect.STRETCH_KEEP_ASPECT_CENTERED
					mh.add_child(mit)
				var ml := Label.new()
				ml.text = "%s×%d" % [I18n.item_name(kid), int(tn[k])]
				ml.add_theme_font_size_override("font_size", maxi(13, ui_font_size - 2))
				ml.add_theme_color_override("font_color", COL_MUTED)
				mh.add_child(ml)
				mats_flow.add_child(mh)
		info_v.add_child(mats_flow)
		var b := Button.new()
		b.text = tr_key("ui.prefab.place")
		b.focus_mode = Control.FOCUS_NONE
		b.size_flags_vertical = Control.SIZE_SHRINK_CENTER
		var pid_cap := pid
		b.pressed.connect(func() -> void:
			tool_prefab_rot = 0
			_enter_tool_mode("prefab", "", pid_cap, "")
			_hide_modal(prefab_win)
		)
		row.add_child(b)
		prefab_content.add_child(pcard)

# ---- Work Priority & 24h Schedule Modal ----
const SCHED_COLORS := {
	"work": Color(0.353, 0.290, 0.227),
	"sleep": Color(0.306, 0.337, 0.471),
	"recreation": Color(0.831, 0.545, 0.247),
	"anything": Color(0.420, 0.557, 0.388),
}

func _style_sched_btn(b: Button, kind: String) -> void:
	var col: Color = SCHED_COLORS.get(kind, SCHED_COLORS["anything"])
	b.text = I18n.schedule_icon(kind)
	b.tooltip_text = I18n.schedule_name(kind)
	var sb := StyleBoxFlat.new()
	sb.bg_color = col
	sb.set_corner_radius_all(3)
	sb.content_margin_left = 1
	sb.content_margin_right = 1
	sb.content_margin_top = 2
	sb.content_margin_bottom = 2
	b.add_theme_stylebox_override("normal", sb)
	var sbh := sb.duplicate() as StyleBoxFlat
	sbh.bg_color = col.lightened(0.12)
	b.add_theme_stylebox_override("hover", sbh)
	b.add_theme_stylebox_override("pressed", sbh)
	b.add_theme_color_override("font_color", COL_PAPER_TEXT)
	b.add_theme_color_override("font_hover_color", COL_PAPER_TEXT)
	b.add_theme_font_size_override("font_size", maxi(11, ui_font_size - 4))

func _style_work_prio_btn(b: Button, cur: int, check_mode: bool) -> void:
	var sb := StyleBoxFlat.new()
	sb.set_corner_radius_all(4)
	sb.content_margin_left = 4
	sb.content_margin_right = 4
	sb.content_margin_top = 3
	sb.content_margin_bottom = 3
	if check_mode:
		if cur > 0:
			b.text = "☑"
			sb.bg_color = COL_MOSS
			sb.border_color = Color(0.30, 0.44, 0.28)
			sb.set_border_width_all(1)
			b.add_theme_color_override("font_color", COL_PAPER_TEXT)
			b.add_theme_color_override("font_hover_color", COL_PAPER_TEXT)
		else:
			b.text = "☐"
			sb.bg_color = Color(0.95, 0.92, 0.87, 0.55)
			sb.border_color = Color(0.76, 0.70, 0.60, 0.55)
			sb.set_border_width_all(1)
			b.add_theme_color_override("font_color", Color(0.55, 0.50, 0.45, 0.55))
	else:
		match cur:
			1:
				b.text = "1"
				sb.bg_color = COL_MOSS
				sb.border_color = Color(0.28, 0.42, 0.26)
				sb.set_border_width_all(1)
				b.add_theme_color_override("font_color", COL_PAPER_TEXT)
				b.add_theme_color_override("font_hover_color", COL_PAPER_TEXT)
			2:
				b.text = "2"
				sb.bg_color = Color(0.937, 0.902, 0.847)
				sb.border_color = COL_WOOD
				sb.set_border_width_all(1)
				b.add_theme_color_override("font_color", COL_INK)
			3:
				b.text = "3"
				sb.bg_color = Color(0.965, 0.945, 0.905)
				sb.border_color = Color(0.784, 0.737, 0.667)
				sb.set_border_width_all(1)
				b.add_theme_color_override("font_color", COL_MUTED)
			4:
				b.text = "4"
				sb.bg_color = Color(0.965, 0.945, 0.905, 0.75)
				sb.border_color = Color(0.82, 0.78, 0.72, 0.55)
				sb.set_border_width_all(1)
				b.add_theme_color_override("font_color", Color(0.55, 0.50, 0.45, 0.65))
			_:
				b.text = "✕"
				sb.bg_color = Color(0.95, 0.92, 0.87, 0.35)
				sb.border_color = Color(0.80, 0.75, 0.68, 0.35)
				sb.set_border_width_all(1)
				b.add_theme_color_override("font_color", Color(0.55, 0.50, 0.45, 0.45))
	b.add_theme_stylebox_override("normal", sb)
	var sbh := sb.duplicate() as StyleBoxFlat
	sbh.border_color = COL_VERMILION
	sbh.set_border_width_all(1)
	b.add_theme_stylebox_override("hover", sbh)

func _setup_work_window(root: Control) -> void:
	work_win = _make_modal("work", 720.0)
	root.add_child(work_win)
	var v: VBoxContainer = work_win.setup_chrome(
		tr_key("ui.work.title"), true, 12, func() -> void: _hide_modal(work_win))
	v.add_theme_constant_override("separation", 6)

	var top_bar := HBoxContainer.new()
	top_bar.add_theme_constant_override("separation", 6)
	v.add_child(top_bar)
	work_tab_btns.clear()
	for td in [["priorities", tr_key("ui.s0343")], ["schedule", tr_key("ui.s0344")]]:
		var tid: String = td[0]
		var tb := Button.new()
		tb.text = td[1]
		tb.focus_mode = Control.FOCUS_NONE
		tb.pressed.connect(func() -> void:
			work_mode_tab = tid
			_rebuild_work_window())
		top_bar.add_child(tb)
		work_tab_btns[tid] = tb
	var spc := Control.new()
	spc.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	top_bar.add_child(spc)
	work_mode_btn = Button.new()
	work_mode_btn.text = tr_key("ui.s0345")
	work_mode_btn.focus_mode = Control.FOCUS_NONE
	work_mode_btn.pressed.connect(func() -> void:
		work_check_mode = not work_check_mode
		_rebuild_work_window())
	top_bar.add_child(work_mode_btn)

	sched_toolbar = HBoxContainer.new()
	sched_toolbar.add_theme_constant_override("separation", 6)
	sched_toolbar.visible = false
	v.add_child(sched_toolbar)
	var blbl := Label.new()
	blbl.text = tr_key("ui.s0346")
	blbl.add_theme_font_size_override("font_size", maxi(13, ui_font_size - 1))
	sched_toolbar.add_child(blbl)
	sched_brush_btns.clear()
	for sk in ["work", "sleep", "recreation", "anything"]:
		var bb := Button.new()
		bb.text = "%s %s" % [I18n.schedule_icon(sk), I18n.schedule_name(sk)]
		bb.focus_mode = Control.FOCUS_NONE
		var sk_cap: String = sk
		bb.pressed.connect(func() -> void:
			sched_brush = sk_cap
			_rebuild_work_window())
		sched_toolbar.add_child(bb)
		sched_brush_btns[sk] = bb
	var bhint := Label.new()
	bhint.text = tr_key("ui.s0347")
	bhint.add_theme_font_size_override("font_size", maxi(12, ui_font_size - 2))
	bhint.add_theme_color_override("font_color", COL_MUTED)
	sched_toolbar.add_child(bhint)

	var sc := ScrollContainer.new()
	sc.size_flags_vertical = Control.SIZE_EXPAND_FILL
	sc.custom_minimum_size = Vector2(0, 300)
	sc.horizontal_scroll_mode = ScrollContainer.SCROLL_MODE_DISABLED
	v.add_child(sc)
	work_table_box = VBoxContainer.new()
	work_table_box.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	work_table_box.add_theme_constant_override("separation", 0)
	sc.add_child(work_table_box)
	var hint := Label.new()
	hint.text = tr_key("ui.work.hint")
	hint.add_theme_font_size_override("font_size", maxi(12, ui_font_size - 2))
	hint.add_theme_color_override("font_color", COL_MUTED)
	v.add_child(hint)
	var foot := HBoxContainer.new()
	foot.alignment = BoxContainer.ALIGNMENT_END
	v.add_child(foot)
	var bc := Button.new()
	bc.text = tr_key("ui.work.close")
	bc.focus_mode = Control.FOCUS_NONE
	bc.pressed.connect(func() -> void: _hide_modal(work_win))
	foot.add_child(bc)

func _rebuild_work_window() -> void:
	if not work_table_box:
		return
	for tk in work_tab_btns.keys():
		_style_filter_btn(work_tab_btns[tk], str(tk) == work_mode_tab)
	if work_mode_btn:
		work_mode_btn.visible = (work_mode_tab == "priorities")
		work_mode_btn.text = tr_key("ui.s0348") if work_check_mode else tr_key("ui.s0345")
	if sched_toolbar:
		sched_toolbar.visible = (work_mode_tab == "schedule")
	for sk in sched_brush_btns.keys():
		var sb_b: Button = sched_brush_btns[sk]
		var bcol: Color = SCHED_COLORS.get(str(sk), SCHED_COLORS["anything"])
		var bsb := StyleBoxFlat.new()
		bsb.bg_color = bcol
		bsb.border_color = COL_VERMILION if str(sk) == sched_brush else Color(0.24, 0.20, 0.16)
		bsb.set_border_width_all(2 if str(sk) == sched_brush else 1)
		bsb.set_corner_radius_all(4)
		bsb.content_margin_left = 8; bsb.content_margin_right = 8
		bsb.content_margin_top = 3; bsb.content_margin_bottom = 3
		sb_b.add_theme_stylebox_override("normal", bsb)
		sb_b.add_theme_stylebox_override("hover", bsb)
		sb_b.add_theme_color_override("font_color", COL_PAPER_TEXT)

	var groups_v = snap.get("work_groups", ["construction", "hauling", "gathering", "production", "research", "social"])
	var groups: Array = groups_v if groups_v is Array else []
	var all_pawns: Array = snap.get("pawns", []) if snap.get("pawns") is Array else []
	var pawns: Array = []
	var wsig_build := work_mode_tab + "|"
	for wp_p in all_pawns:
		if wp_p is Dictionary and bool(wp_p.get("alive", true)):
			pawns.append(wp_p)
			wsig_build += str(wp_p.get("id", "")) + ","
	work_built_sig = wsig_build
	for ch in work_table_box.get_children():
		ch.queue_free()

	var tbl := _make_table_panel()
	var tvbox: VBoxContainer = tbl[1]
	var make_row_panel := func(is_hdr: bool, ridx: int) -> HBoxContainer:
		var rp := PanelContainer.new()
		var rsb := StyleBoxFlat.new()
		if is_hdr:
			rsb.bg_color = Color(0.86, 0.81, 0.72, 0.96)
			rsb.border_color = Color(0.55, 0.48, 0.39, 0.95)
			rsb.border_width_bottom = 2
		else:
			rsb.bg_color = Color(0.953, 0.925, 0.882, 0.96) if ridx % 2 == 0 else Color(0.937, 0.902, 0.847, 0.96)
			rsb.border_color = Color(0.835, 0.784, 0.710, 0.90)
			rsb.border_width_bottom = 1
		rsb.content_margin_left = 8; rsb.content_margin_right = 8
		rsb.content_margin_top = 5 if is_hdr else 4
		rsb.content_margin_bottom = 5 if is_hdr else 4
		rp.add_theme_stylebox_override("panel", rsb)
		var rh := HBoxContainer.new()
		rh.add_theme_constant_override("separation", 4 if work_mode_tab == "priorities" else 2)
		rp.add_child(rh)
		tvbox.add_child(rp)
		return rh
	var add_pawn_cell := func(rh: HBoxContainer, p: Dictionary, cell_w: float) -> void:
		var pc := HBoxContainer.new()
		pc.custom_minimum_size = Vector2(cell_w, 0)
		pc.add_theme_constant_override("separation", 5)
		pc.size_flags_vertical = Control.SIZE_SHRINK_CENTER
		var pid_c := int(p.get("id", 0))
		var sp_pid := _pawn_sprite_id(pid_c, str(p.get("species", "")), int(p.get("char_index", -1)) if p.get("char_index", null) != null else -1)
		var pframes: Dictionary = pawn_frames.get(sp_pid, {})
		var ptex: Texture2D = pframes.get("idle", pawn_textures.get(sp_pid, null))
		var pic := TextureRect.new()
		pic.custom_minimum_size = Vector2(20, 20)
		pic.expand_mode = TextureRect.EXPAND_IGNORE_SIZE
		pic.stretch_mode = TextureRect.STRETCH_KEEP_ASPECT_CENTERED
		pic.texture = ptex
		pc.add_child(pic)
		var mood := float(p.get("mood", 50.0))
		var dot := PanelContainer.new()
		var dsb := StyleBoxFlat.new()
		dsb.bg_color = COL_MOSS if mood >= 55.0 else (Color(0.831, 0.604, 0.227) if mood >= 30.0 else COL_VERMILION)
		dsb.set_corner_radius_all(4)
		dot.add_theme_stylebox_override("panel", dsb)
		dot.custom_minimum_size = Vector2(8, 8)
		dot.size_flags_vertical = Control.SIZE_SHRINK_CENTER
		pc.add_child(dot)
		var pl := Label.new()
		pl.text = str(p.get("name", "?"))
		pl.clip_text = true
		pl.text_overrun_behavior = TextServer.OVERRUN_TRIM_ELLIPSIS
		pl.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		pl.add_theme_font_size_override("font_size", maxi(13, ui_font_size - 1))
		pc.add_child(pl)
		rh.add_child(pc)

	if work_mode_tab == "priorities":
		var hdr: HBoxContainer = make_row_panel.call(true, 0)
		var ch_nm := Label.new()
		ch_nm.text = tr_key("ui.s0349")
		ch_nm.custom_minimum_size = Vector2(150, 0)
		ch_nm.add_theme_color_override("font_color", Color(0.28, 0.22, 0.16))
		hdr.add_child(ch_nm)
		for g in groups:
			var gh := Label.new()
			gh.text = I18n.work_group_name(str(g))
			gh.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
			gh.size_flags_horizontal = Control.SIZE_EXPAND_FILL
			gh.add_theme_color_override("font_color", Color(0.28, 0.22, 0.16))
			hdr.add_child(gh)
		for ri in range(pawns.size()):
			var p: Dictionary = pawns[ri]
			var pid := int(p.get("id", 0))
			var rh: HBoxContainer = make_row_panel.call(false, ri)
			add_pawn_cell.call(rh, p, 150.0)
			var wp: Dictionary = p.get("work_priorities", {}) if p.get("work_priorities") is Dictionary else {}
			for g in groups:
				var gstr := str(g)
				var cur := int(wp.get(gstr, 3))
				var b := Button.new()
				b.size_flags_horizontal = Control.SIZE_EXPAND_FILL
				b.custom_minimum_size = Vector2(36, 26)
				b.focus_mode = Control.FOCUS_NONE
				_style_work_prio_btn(b, cur, work_check_mode)
				var next_val := (0 if cur > 0 else 2) if work_check_mode else ((cur + 1) if cur < 4 else 0)
				var cap_pid := pid
				var cap_g := gstr
				var cap_next := next_val
				b.pressed.connect(func() -> void:
					_send_json_line({"type": "work", "pawn_id": cap_pid, "group": cap_g, "priority": cap_next})
					if p.has("work_priorities") and p["work_priorities"] is Dictionary:
						p["work_priorities"][cap_g] = cap_next
					_rebuild_work_window())
				rh.add_child(b)
	else:
		var shdr: HBoxContainer = make_row_panel.call(true, 0)
		var sch_nm := Label.new()
		sch_nm.text = tr_key("ui.s0349")
		sch_nm.custom_minimum_size = Vector2(126, 0)
		sch_nm.add_theme_font_size_override("font_size", maxi(12, ui_font_size - 2))
		sch_nm.add_theme_color_override("font_color", Color(0.28, 0.22, 0.16))
		shdr.add_child(sch_nm)
		for hr in range(24):
			var hl := Label.new()
			hl.text = "%02d" % hr
			hl.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
			hl.size_flags_horizontal = Control.SIZE_EXPAND_FILL
			hl.add_theme_font_size_override("font_size", 9)
			hl.add_theme_color_override("font_color", Color(0.32, 0.26, 0.20))
			shdr.add_child(hl)
		var pr_h := Label.new()
		pr_h.text = tr_key("ui.s0350")
		pr_h.custom_minimum_size = Vector2(72, 0)
		pr_h.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
		pr_h.add_theme_font_size_override("font_size", maxi(12, ui_font_size - 2))
		shdr.add_child(pr_h)
		for ri in range(pawns.size()):
			var p: Dictionary = pawns[ri]
			var pid := int(p.get("id", 0))
			var rh: HBoxContainer = make_row_panel.call(false, ri)
			add_pawn_cell.call(rh, p, 126.0)
			var sched_v = p.get("schedule", [])
			var sched: Array = sched_v if (sched_v is Array and (sched_v as Array).size() == 24) else []
			for hr in range(24):
				var cur_k := str(sched[hr]) if hr < sched.size() else "anything"
				var sb := Button.new()
				sb.custom_minimum_size = Vector2(18, 24)
				sb.size_flags_horizontal = Control.SIZE_EXPAND_FILL
				sb.focus_mode = Control.FOCUS_NONE
				_style_sched_btn(sb, cur_k)
				var cap_pid := pid
				var cap_hr := hr
				var cap_p := p
				var paint_fn := func() -> void:
					_send_json_line({"type": "schedule", "pawn_id": cap_pid, "hour": cap_hr, "kind": sched_brush})
					if not (cap_p.get("schedule") is Array) or (cap_p["schedule"] as Array).size() != 24:
						var def_s: Array = []
						for _i in range(24): def_s.append("anything")
						cap_p["schedule"] = def_s
					cap_p["schedule"][cap_hr] = sched_brush
					_style_sched_btn(sb, sched_brush)
				sb.gui_input.connect(func(ev: InputEvent) -> void:
					if ev is InputEventMouseButton and ev.button_index == MOUSE_BUTTON_LEFT:
						if ev.pressed:
							sched_painting = true
							paint_fn.call()
						else:
							sched_painting = false)
				sb.mouse_entered.connect(func() -> void:
					if sched_painting:
						if Input.is_mouse_button_pressed(MOUSE_BUTTON_LEFT):
							paint_fn.call()
						else:
							sched_painting = false)
				rh.add_child(sb)
			var pre_box := HBoxContainer.new()
			pre_box.custom_minimum_size = Vector2(72, 0)
			pre_box.alignment = BoxContainer.ALIGNMENT_CENTER
			pre_box.add_theme_constant_override("separation", 3)
			for pdef in [[tr_key("ui.s0351"), "default"], [tr_key("ui.s0352"), "night_owl"]]:
				var pb := Button.new()
				pb.text = pdef[0]
				pb.tooltip_text = tr_key("ui.s0353") + (tr_key("ui.s0354") if pdef[1] == "default" else tr_key("ui.s0355"))
				pb.focus_mode = Control.FOCUS_NONE
				pb.add_theme_font_size_override("font_size", maxi(11, ui_font_size - 3))
				var cap_pid2 := pid
				var cap_pre: String = pdef[1]
				pb.pressed.connect(func() -> void:
					_send_json_line({"type": "schedule", "pawn_id": cap_pid2, "preset": cap_pre})
					hud_dirty = true)
				pre_box.add_child(pb)
			rh.add_child(pre_box)
	work_table_box.add_child(tbl[0])

# ---- Research Modal ----
func _setup_research_window(root: Control) -> void:
	research_win = _make_modal("research", 780.0)
	root.add_child(research_win)
	var v: VBoxContainer = research_win.setup_chrome(
		tr_key("ui.research.title"), true, 12, func() -> void: _hide_modal(research_win))
	v.add_theme_constant_override("separation", 8)
	var top_info := HBoxContainer.new()
	top_info.add_theme_constant_override("separation", 16)
	v.add_child(top_info)
	lbl_res_points = Label.new()
	lbl_res_points.add_theme_color_override("font_color", Color(0.55, 0.36, 0.12))
	top_info.add_child(lbl_res_points)
	lbl_res_current = Label.new()
	lbl_res_current.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	lbl_res_current.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
	top_info.add_child(lbl_res_current)
	res_scroll = ScrollContainer.new()
	res_scroll.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	res_scroll.size_flags_vertical = Control.SIZE_EXPAND_FILL
	res_scroll.horizontal_scroll_mode = ScrollContainer.SCROLL_MODE_AUTO
	res_scroll.vertical_scroll_mode = ScrollContainer.SCROLL_MODE_AUTO
	v.add_child(res_scroll)
	tech_tree_ctrl = TechTreeScript.new()
	tech_tree_ctrl.name_fn = func(tid: String) -> String:
		return I18n.tech_name(tid)
	tech_tree_ctrl.unlock_name_fn = func(u: String) -> String:
		var n := I18n.structure_name(u)
		return n if n != u else I18n.item_name(u)
	tech_tree_ctrl.tech_chosen.connect(func(tid: String) -> void:
		_send_json_line({"type": "tech", "id": tid})
		hud_dirty = true
		_show_toast(tr_key("ui.s0356") % I18n.tech_name(tid)))
	if tech_tree_ctrl.has_method("set_font_size"):
		tech_tree_ctrl.set_font_size(ui_font_size)
	res_scroll.add_child(tech_tree_ctrl)
	_sync_research_scroll_size()

func _sync_research_scroll_size() -> void:
	if not res_scroll or not tech_tree_ctrl:
		return
	var vp := get_viewport_rect().size
	if vp.x <= 0.0 or vp.y <= 0.0:
		vp = Vector2(1280.0, 720.0)
	var sc := clampf(float(ui_font_size) / 15.0, 0.85, 1.65)
	var tree_sz := tech_tree_ctrl.custom_minimum_size
	var target_w := clampf(tree_sz.x + 28.0, roundf(680.0 * sc), vp.x * 0.84)
	var target_h := clampf(tree_sz.y + 16.0, roundf(420.0 * sc), vp.y * 0.64)
	res_scroll.custom_minimum_size = Vector2(target_w, target_h)
	if research_win and not _win_has_custom(research_win):
		research_win.custom_minimum_size = Vector2(target_w + 32.0, 0.0)

func _rebuild_research_window() -> void:
	if not tech_tree_ctrl:
		return
	var r_v = snap.get("research", {})
	var pts := 0.0
	var cur := ""
	var defs: Array = []
	if r_v is Dictionary:
		pts = float(r_v.get("points", 0.0))
		var cv = r_v.get("current", null)
		cur = "" if (cv == null or str(cv) == "") else str(cv)
		if r_v.get("defs") is Array:
			defs = r_v["defs"]
	if defs.is_empty():
		# Offline fallback snapshot: synthesize from the static table.
		for td in I18n.TECHS:
			defs.append({"id": td["id"], "tier": 1, "cost": td["cost"],
				"prereqs": [], "unlocks": [td["unlocks"]],
				"state": "available", "progress": 0.0})
	lbl_res_points.text = tr_key("ui.research.points").format({"points": "%.1f" % pts})
	lbl_res_current.text = tr_key("ui.research.current").format({
		"tech": tr_key("ui.research.none") if cur == "" else I18n.tech_name(cur)
	}) + tr_key("ui.s0357")
	tech_tree_ctrl.set_data(defs, pts)
	_sync_research_scroll_size()

# ---- Debug Console Modal ----
func _setup_debug_window(root: Control) -> void:
	debug_win = _make_modal("debug", 660.0)
	_restore_anchors(debug_win, 0.0, 1.0, 0.0, 1.0, Control.GROW_DIRECTION_END, Control.GROW_DIRECTION_BEGIN)
	root.add_child(debug_win)
	var v: VBoxContainer = debug_win.setup_chrome(
		tr_key("ui.debug.title"), true, 12, func() -> void: _hide_modal(debug_win))
	v.add_theme_constant_override("separation", 6)
	var hdr := HBoxContainer.new()
	hdr.add_theme_constant_override("separation", 6)
	v.add_child(hdr)
	opt_dbg_pawn = OptionButton.new()
	opt_dbg_pawn.focus_mode = Control.FOCUS_NONE
	opt_dbg_pawn.add_item(tr_key("ui.debug.all_pawns"), 0)
	opt_dbg_pawn.item_selected.connect(func(_i: int) -> void: _refresh_debug_log())
	hdr.add_child(opt_dbg_pawn)
	opt_dbg_src = OptionButton.new()
	opt_dbg_src.focus_mode = Control.FOCUS_NONE
	opt_dbg_src.add_item(tr_key("ui.debug.all_sources"), 0)
	opt_dbg_src.add_item(tr_key("ui.debug.src_l2"), 1)
	opt_dbg_src.add_item(tr_key("ui.debug.src_l3"), 2)
	opt_dbg_src.add_item(tr_key("ui.debug.src_player"), 3)
	opt_dbg_src.item_selected.connect(func(_i: int) -> void: _refresh_debug_log())
	hdr.add_child(opt_dbg_src)
	var spacer := Control.new()
	spacer.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	hdr.add_child(spacer)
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
				var rat := I18n.ai_rationale_text(str(a.get("rationale", "")))
				var err := str(a.get("error", ""))
				var line := tr_key("ui.s0358") % [tk, pname, st, rs, goal]
				if rat != "": line += tr_key("ui.s0359") + rat
				if err != "": line += tr_key("ui.s0360") + err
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
func _build_ai_section(parent: VBoxContainer) -> void:
	# AI settings live in the settings Gameplay tab (spec 7.3 merge);
	# the section keeps its own immediate save/test actions.
	var v := VBoxContainer.new()
	v.add_theme_constant_override("separation", 8)
	parent.add_child(v)

	lbl_ai_title = Label.new()
	lbl_ai_title.text = tr_key("ui.ai.title")
	lbl_ai_title.add_theme_color_override("font_color", Color(0.62, 0.28, 0.20))
	v.add_child(lbl_ai_title)

	chk_ai_enabled = CheckBox.new()
	chk_ai_enabled.text = tr_key("ui.ai.enable")
	chk_ai_enabled.toggled.connect(func(_on: bool) -> void:
		if not _filling_settings: _recompute_settings_dirty())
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
	edt_ai_endpoint.text_changed.connect(func(_t: String) -> void:
		if not _filling_settings: _recompute_settings_dirty())
	grid.add_child(edt_ai_endpoint)

	var l_mod := Label.new(); l_mod.text = tr_key("ui.ai.model"); grid.add_child(l_mod)
	edt_ai_model = LineEdit.new()
	edt_ai_model.placeholder_text = tr_key("ui.ai.model_ph")
	edt_ai_model.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	edt_ai_model.text_changed.connect(func(_t: String) -> void:
		if not _filling_settings: _recompute_settings_dirty())
	grid.add_child(edt_ai_model)

	var l_key := Label.new(); l_key.text = tr_key("ui.ai.api_key"); grid.add_child(l_key)
	edt_ai_key = LineEdit.new()
	edt_ai_key.secret = true
	edt_ai_key.placeholder_text = tr_key("ui.ai.api_key_ph")
	edt_ai_key.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	edt_ai_key.text_changed.connect(func(_t: String) -> void:
		if not _filling_settings: _recompute_settings_dirty())
	grid.add_child(edt_ai_key)

	var l_to := Label.new(); l_to.text = tr_key("ui.ai.timeout"); grid.add_child(l_to)
	spin_ai_timeout = SpinBox.new()
	spin_ai_timeout.min_value = 1000
	spin_ai_timeout.max_value = 120000
	spin_ai_timeout.step = 1000
	spin_ai_timeout.value = 30000
	spin_ai_timeout.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	spin_ai_timeout.value_changed.connect(func(_v: float) -> void:
		if not _filling_settings: _recompute_settings_dirty())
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
	lbl_ai_status.add_theme_color_override("font_color", Color(0.30, 0.42, 0.28))
	v.add_child(lbl_ai_status)

	lbl_ai_info = Label.new()
	lbl_ai_info.text = tr_key("ui.ai.pending_info").format({"pending": 0, "last": tr_key("ui.ai.none")})
	lbl_ai_info.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
	lbl_ai_info.add_theme_color_override("font_color", COL_MUTED)
	v.add_child(lbl_ai_info)

	lbl_ai_hint = Label.new()
	lbl_ai_hint.text = tr_key("ui.ai.hint")
	lbl_ai_hint.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
	lbl_ai_hint.add_theme_color_override("font_color", COL_MUTED)
	v.add_child(lbl_ai_hint)

	_fill_ai_form()

# ---- Settings: four tabs (Godot_spec.md 7.3) ----
# Video / Audio / Controls / Gameplay. Edits stage into pending_settings;
# Apply commits + persists to user://settings.json, Reset stages the
# defaults, Close with unapplied changes asks for confirmation.
# Font sizes keep persisting via ui_settings.json (existing behaviour);
# the AI section (Gameplay tab) keeps its own save/test actions and is
# also saved on Apply when its form changed.
func _settings_defaults() -> Dictionary:
	return {
		"resolution": "1920x1080", "window_mode": "windowed", "vsync": true,
		"render_mode": "2.5d", "camera_pitch": 60, "render_scale": 1.0,
		"terrain_mode": "dual", # T-WEB-113 dual|edge
		"particle_density": 1.0, "paper_alpha": 0.08,
		"master_volume": 0.8, "ambient_volume": 0.7,
		"bgm_volume": 0.6, "ui_volume": 0.8,
		"autosave": "daily", "pan_speed": 1.0, "edge_scroll": false, "edge_scroll_speed": 1.0,
		"speech_show_speaker": false,
		"language": "system",
	}

func _is_25d() -> bool:
	if world_25d == null:
		return false
	var mode := render_mode_override if render_mode_override != "" else str(settings.get("render_mode", "2.5d"))
	return mode == "2.5d"

func _screen_to_world_2d(screen_pos: Vector2) -> Vector2:
	if _is_25d():
		return world_25d.screen_to_tile_pos(screen_pos) * TILE
	return get_viewport().get_canvas_transform().affine_inverse() * screen_pos

func _world_2d_to_screen(wpos: Vector2, height_tiles: float = 0.0) -> Vector2:
	if _is_25d():
		return world_25d.tile_to_screen_pos(wpos.x / TILE, height_tiles, wpos.y / TILE)
	return get_viewport().get_canvas_transform() * wpos

func _apply_render_mode() -> void:
	if not world_25d:
		return
	var on_25d := _is_25d()
	var pitch := pitch_override if pitch_override > 0.0 else float(settings.get("camera_pitch", 60))
	world_25d.set_pitch_deg(pitch)
	get_viewport().scaling_3d_scale = clampf(float(settings.get("render_scale", 1.0)), 0.5, 1.5)
	world_25d.set_active(on_25d)
	if lights_root: lights_root.visible = not on_25d
	if smoke_root: smoke_root.visible = not on_25d
	for ch in terrain_chunks:
		if is_instance_valid(ch): (ch as CanvasItem).visible = not on_25d
	for ch in object_chunks:
		if is_instance_valid(ch): (ch as CanvasItem).visible = not on_25d
	if on_25d:
		world_25d.sync_camera(cam.position, cam.zoom.x, get_viewport_rect().size)
		if not snap.is_empty():
			world_25d.sync_from_snapshot(snap, true)
	else:
		if not snap.is_empty():
			terrain_dirty_flag = true
			obj_chunks_dirty_all = true
			_sync_terrain_chunks()
			_sync_object_chunks()
	queue_redraw()
	if speech_overlay:
		speech_overlay.queue_redraw()

func _load_settings() -> void:
	settings = _settings_defaults()
	if FileAccess.file_exists(SETTINGS_PATH):
		var f := FileAccess.open(SETTINGS_PATH, FileAccess.READ)
		if f:
			var parsed = JSON.parse_string(f.get_as_text())
			if parsed is Dictionary:
				for k in settings.keys():
					if parsed.has(k):
						settings[k] = parsed[k]
				if parsed.has("fullscreen") and not parsed.has("window_mode"):
					settings["window_mode"] = "fullscreen" if bool(parsed["fullscreen"]) else "windowed"
	if str(settings.get("window_mode", "windowed")) not in ["windowed", "borderless", "fullscreen"]:
		settings["window_mode"] = "windowed"
	if str(settings.get("autosave", "")) == "half":
		settings["autosave"] = "half_daily"
	pending_settings = settings.duplicate()

func _save_settings_disk() -> void:
	var f := FileAccess.open(SETTINGS_PATH, FileAccess.WRITE)
	if f:
		f.store_string(JSON.stringify(settings, "  "))

func _ensure_audio_buses() -> void:
	for bus_name in ["Ambient", "BGM", "UI"]:
		if AudioServer.get_bus_index(bus_name) < 0:
			AudioServer.add_bus()
			AudioServer.set_bus_name(AudioServer.bus_count - 1, bus_name)

func _set_bus_volume(bus_name: String, v: float) -> void:
	var idx := AudioServer.get_bus_index(bus_name)
	if idx < 0:
		return
	AudioServer.set_bus_mute(idx, v <= 0.01)
	AudioServer.set_bus_volume_db(idx, linear_to_db(maxf(v, 0.0001)))

func _apply_settings(persist: bool) -> void:
	_ensure_audio_buses()
	_set_bus_volume("Master", float(settings.get("master_volume", 0.8)))
	_set_bus_volume("Ambient", float(settings.get("ambient_volume", 0.7)))
	_set_bus_volume("BGM", float(settings.get("bgm_volume", 0.6)))
	_set_bus_volume("UI", float(settings.get("ui_volume", 0.8)))
	if paper_mat:
		paper_mat.set_shader_parameter("noise_alpha",
			clampf(float(settings.get("paper_alpha", 0.08)), 0.0, 0.2))
	_apply_render_mode()
	# T-WEB-113 terrain render mode: instant switch, no reload
	if world_25d:
		world_25d.set_terrain_mode(_terrain_mode())
	if _terrain_mode() != terrain_cache_mode:
		terrain_cache = []
		_sync_terrain_chunks()
	var auto_val := str(settings.get("autosave", "daily"))
	if auto_val == "half":
		auto_val = "half_daily"
		settings["autosave"] = auto_val
	save_settings["autosave"] = auto_val
	if persist:
		_send_json_line({"type": "save", "op": "settings",
			"mode": str(save_settings.get("mode", "free")),
			"autosave": auto_val})
	if DisplayServer.get_name() != "headless" and not screenshot_requested:
		var wmode := str(settings.get("window_mode", "windowed"))
		if wmode == "fullscreen":
			DisplayServer.window_set_flag(DisplayServer.WINDOW_FLAG_BORDERLESS, false)
			DisplayServer.window_set_mode(DisplayServer.WINDOW_MODE_FULLSCREEN)
		elif wmode == "borderless":
			if persist:
				win_maximized = false
				_save_ui_settings_disk()
			DisplayServer.window_set_mode(DisplayServer.WINDOW_MODE_WINDOWED)
			DisplayServer.window_set_flag(DisplayServer.WINDOW_FLAG_BORDERLESS, true)
			var scr := DisplayServer.window_get_current_screen()
			var spos := DisplayServer.screen_get_position(scr)
			var ssz := DisplayServer.screen_get_size(scr)
			if ssz.x >= 640 and ssz.y >= 400:
				DisplayServer.window_set_position(spos)
				DisplayServer.window_set_size(ssz)
		else:
			DisplayServer.window_set_flag(DisplayServer.WINDOW_FLAG_BORDERLESS, false)
			if not persist and win_maximized:
				DisplayServer.window_set_mode(DisplayServer.WINDOW_MODE_MAXIMIZED)
			else:
				if persist:
					win_maximized = false
					_save_ui_settings_disk()
				DisplayServer.window_set_mode(DisplayServer.WINDOW_MODE_WINDOWED)
				var res := str(settings.get("resolution", "1920x1080")).split("x")
				if res.size() == 2:
					var target_sz := Vector2i(
						clampi(int(res[0]), 640, 7680),
						clampi(int(res[1]), 400, 4320))
					var usable := DisplayServer.screen_get_usable_rect()
					if usable.size.x >= 640 and usable.size.y >= 400:
						target_sz.x = mini(target_sz.x, usable.size.x)
						target_sz.y = mini(target_sz.y, usable.size.y)
						DisplayServer.window_set_size(target_sz)
						DisplayServer.window_set_position(
							usable.position + (usable.size - target_sz) / 2)
					else:
						DisplayServer.window_set_size(target_sz)
		DisplayServer.window_set_vsync_mode(
			DisplayServer.VSYNC_ENABLED if bool(settings.get("vsync", true))
			else DisplayServer.VSYNC_DISABLED)
		call_deferred("_apply_saved_window_rects")
	if persist:
		_save_settings_disk()

func _open_settings(tab: String) -> void:
	_show_modal(menu_win)
	if settings_tabs:
		var canon: String = str({"video": "display", "gameplay": "game"}.get(tab, tab))
		var idx := ["game", "display", "controls", "ai", "save", "seed", "tutorial", "debug"].find(canon)
		if idx >= 0:
			settings_tabs.current_tab = idx

func _applied_settings_snapshot() -> Dictionary:
	var snap_d := settings.duplicate()
	snap_d["font_size"] = ui_font_size
	snap_d["content_font_size"] = content_font_size
	return snap_d

func _recompute_settings_dirty() -> void:
	settings_dirty = (pending_settings != _applied_settings_snapshot()) or _ai_form_dirty()
	if btn_settings_apply:
		btn_settings_apply.disabled = not settings_dirty

func _stage_setting(key: String, value: Variant) -> void:
	if _filling_settings:
		return
	pending_settings[key] = value
	_recompute_settings_dirty()

func _fill_settings_form() -> void:
	pending_settings = _applied_settings_snapshot()
	_filling_settings = true
	for key in set_controls.keys():
		var ctrl: Control = set_controls[key]
		var val = pending_settings.get(key, null)
		if ctrl is HSlider:
			(ctrl as HSlider).value = float(val)
		elif ctrl is CheckBox:
			(ctrl as CheckBox).button_pressed = bool(val)
		elif ctrl is OptionButton:
			var values: Array = ctrl.get_meta("values")
			var idx := values.find(val)
			if key == "resolution" and idx < 0:
				idx = values.find("1920x1080")
			(ctrl as OptionButton).select(maxi(0, idx))
	_filling_settings = false
	_fill_ai_form()
	_recompute_settings_dirty()

func _on_settings_apply() -> void:
	var prev_language := str(settings.get("language", "system"))
	for k in _settings_defaults().keys():
		if pending_settings.has(k):
			settings[k] = pending_settings[k]
	_filling_settings = true
	_set_font_size(int(pending_settings.get("font_size", ui_font_size)), false)
	_set_content_font_size(
		int(pending_settings.get("content_font_size", content_font_size)), true)
	_filling_settings = false
	_apply_settings(true)
	# AI form rides along on Apply when it differs from saved config.
	if chk_ai_enabled:
		var form := _read_ai_form()
		_save_ai_settings_disk()
		ai_settings_loaded = true
		ai_conn_ok = null
		ai_conn_err = ""
		ai_ping_timer = 0.0
		_send_json_line({"type": "ai_config", "config": form})
		if bool(form.get("enabled", false)):
			_ping_ai_health(true)
	pending_settings = _applied_settings_snapshot()
	_recompute_settings_dirty()
	if str(settings.get("language", "system")) != prev_language:
		_load_locale()
		_send_json_line({"type": "set_locale", "lang": I18n.current_lang()})
		hud_dirty = true
		build_built_sig = ""
		_rebuild_build_bar()
		for mid_k in menu_buttons.keys():
			(menu_buttons[mid_k] as Button).text = I18n.menu_label(str(mid_k))
		if research_win and research_win.visible:
			_rebuild_research_window()
		_show_toast(tr_key("ui.s0361"))
	else:
		_show_toast(tr_key("ui.s0362"))

func _on_settings_reset() -> void:
	pending_settings = _settings_defaults()
	pending_settings["font_size"] = DEFAULT_FONT_SIZE
	pending_settings["content_font_size"] = DEFAULT_CONTENT_FONT_SIZE
	_filling_settings = true
	for key in set_controls.keys():
		var ctrl: Control = set_controls[key]
		var val = pending_settings.get(key, null)
		if ctrl is HSlider:
			(ctrl as HSlider).value = float(val)
		elif ctrl is CheckBox:
			(ctrl as CheckBox).button_pressed = bool(val)
		elif ctrl is OptionButton:
			var values: Array = ctrl.get_meta("values")
			(ctrl as OptionButton).select(maxi(0, values.find(val)))
	_filling_settings = false
	_recompute_settings_dirty()
	_show_toast(tr_key("ui.s0363"))

func _set_row(parent: VBoxContainer, label_text: String) -> HBoxContainer:
	var row := HBoxContainer.new()
	row.add_theme_constant_override("separation", 10)
	var lbl := Label.new()
	lbl.text = label_text
	lbl.custom_minimum_size = Vector2(170, 0)
	row.add_child(lbl)
	parent.add_child(row)
	return row

func _add_set_slider(parent: VBoxContainer, key: String, label_text: String,
		min_v: float, max_v: float, step: float, fmt: String,
		scale: float = 1.0) -> HSlider:
	var row := _set_row(parent, label_text)
	var slider := HSlider.new()
	slider.min_value = min_v
	slider.max_value = max_v
	slider.step = step
	slider.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	slider.focus_mode = Control.FOCUS_NONE
	row.add_child(slider)
	var val_lbl := Label.new()
	val_lbl.custom_minimum_size = Vector2(64, 0)
	row.add_child(val_lbl)
	slider.value_changed.connect(func(v: float) -> void:
		val_lbl.text = fmt % (v * scale)
		_stage_setting(key, v))
	val_lbl.text = fmt % (slider.value * scale)
	set_controls[key] = slider
	return slider

func _add_set_check(parent: VBoxContainer, key: String,
		label_text: String) -> CheckBox:
	var row := _set_row(parent, label_text)
	var chk := CheckBox.new()
	chk.focus_mode = Control.FOCUS_NONE
	chk.toggled.connect(func(on: bool) -> void: _stage_setting(key, on))
	row.add_child(chk)
	set_controls[key] = chk
	return chk

func _add_set_option(parent: VBoxContainer, key: String, label_text: String,
		items: Array, values: Array) -> OptionButton:
	var row := _set_row(parent, label_text)
	var opt := OptionButton.new()
	for it in items:
		opt.add_item(str(it))
	opt.focus_mode = Control.FOCUS_NONE
	opt.set_meta("values", values)
	opt.item_selected.connect(func(idx: int) -> void:
		_stage_setting(key, values[clampi(idx, 0, values.size() - 1)]))
	row.add_child(opt)
	set_controls[key] = opt
	return opt

func _settings_tab_page(tab_name: String) -> VBoxContainer:
	var scroll := ScrollContainer.new()
	scroll.name = tab_name
	scroll.horizontal_scroll_mode = ScrollContainer.SCROLL_MODE_DISABLED
	settings_tabs.add_child(scroll)
	var v := VBoxContainer.new()
	v.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	v.add_theme_constant_override("separation", 8)
	scroll.add_child(v)
	return v

func _setup_menu_window(root: Control) -> void:
	menu_win = _make_modal("menu", 640.0)
	menu_win.custom_minimum_size = Vector2(640, 540)
	root.add_child(menu_win)
	var v: VBoxContainer = menu_win.setup_chrome(
		tr_key("ui.s0364"), true, 12, func() -> void: _hide_modal(menu_win))
	v.add_theme_constant_override("separation", 8)
	lbl_menu_title = menu_win.title_label

	settings_tabs = TabContainer.new()
	settings_tabs.add_theme_stylebox_override("panel",
		_make_panel_style(Color(0.965, 0.937, 0.886, 0.98), COL_WOOD, 5))
	settings_tabs.add_theme_stylebox_override("tab_selected",
		_make_panel_style(Color(COL_WASHI, 0.98), COL_VERMILION, 3))
	settings_tabs.add_theme_stylebox_override("tab_unselected",
		_make_panel_style(Color(0.88, 0.83, 0.74, 0.95), COL_WOOD, 3))
	settings_tabs.add_theme_stylebox_override("tab_hovered",
		_make_panel_style(Color(0.98, 0.92, 0.84, 0.98), COL_VERMILION, 3))
	settings_tabs.add_theme_color_override("font_selected_color", COL_INK)
	settings_tabs.add_theme_color_override("font_unselected_color", COL_MUTED)
	settings_tabs.add_theme_color_override("font_hovered_color", COL_INK)
	settings_tabs.size_flags_vertical = Control.SIZE_EXPAND_FILL
	settings_tabs.custom_minimum_size = Vector2(0, 400)
	v.add_child(settings_tabs)

	# --- Video ---
	var video := _settings_tab_page(tr_key("ui.s0365"))
	_add_set_option(video, "resolution", tr_key("ui.s0366"),
		["1280 × 720 (HD)", "1600 × 900", "1920 × 1080 (FHD)", "2560 × 1440 (2K)", "3840 × 2160 (4K)"],
		["1280x720", "1600x900", "1920x1080", "2560x1440", "3840x2160"])
	_add_set_option(video, "window_mode", tr_key("ui.s0367"),
		[tr_key("ui.s0368"), tr_key("ui.s0369"), tr_key("ui.s0370")],
		["windowed", "borderless", "fullscreen"])
	_add_set_option(video, "render_mode", tr_key("ui.s0371"),
		[tr_key("ui.s0372"), tr_key("ui.s0373")],
		["2.5d", "2d"])
	_add_set_option(video, "terrain_mode", tr_key("ui.terrain_mode"),
		[tr_key("ui.terrain_mode.dual"), tr_key("ui.terrain_mode.edge")],
		["dual", "edge"]) # T-WEB-113
	_add_set_option(video, "camera_pitch", tr_key("ui.s0374"),
		[tr_key("ui.s0375"), tr_key("ui.s0376"), tr_key("ui.s0377")],
		[55, 60, 65])
	_add_set_option(video, "render_scale", tr_key("ui.s0378"),
		[tr_key("ui.s0379"), tr_key("ui.s0380"), tr_key("ui.s0381")],
		[0.75, 1.0, 1.25])
	_add_set_check(video, "vsync", tr_key("ui.s0382"))
	_add_set_slider(video, "particle_density", tr_key("ui.s0383"),
		0.0, 1.0, 0.05, "%.0f%%", 100.0)
	_add_set_slider(video, "paper_alpha", tr_key("ui.s0384"), 0.0, 0.16, 0.01, "%.2f")
	video.add_child(HSeparator.new())
	slider_font_size = _add_set_slider(video, "font_size",
		tr_key("ui.menu.font_size"), MIN_FONT_SIZE, MAX_FONT_SIZE, 1, "%.0f")
	slider_content_font_size = _add_set_slider(video, "content_font_size",
		tr_key("ui.menu.content_font_size"),
		MIN_CONTENT_FONT_SIZE, MAX_CONTENT_FONT_SIZE, 1, "%.0f")
	var preset_row := HBoxContainer.new()
	preset_row.add_theme_constant_override("separation", 6)
	video.add_child(preset_row)
	for pr in [["ui.menu.preset_sm", 14], ["ui.menu.preset_md", 16],
			["ui.menu.preset_lg", 20], ["ui.menu.preset_xl", 24]]:
		var pb := Button.new()
		pb.text = tr_key(pr[0])
		pb.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		pb.focus_mode = Control.FOCUS_NONE
		var psz: int = pr[1]
		pb.pressed.connect(func() -> void:
			slider_font_size.value = psz
			slider_content_font_size.value = psz)
		preset_row.add_child(pb)
	lbl_menu_hint = Label.new()
	lbl_menu_hint.text = tr_key("ui.s0385")
	lbl_menu_hint.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
	lbl_menu_hint.add_theme_color_override("font_color", COL_MUTED)
	video.add_child(lbl_menu_hint)


	# --- Controls ---
	var controls := _settings_tab_page(tr_key("ui.s0022"))
	var bind_grid := GridContainer.new()
	bind_grid.columns = 2
	bind_grid.add_theme_constant_override("h_separation", 24)
	bind_grid.add_theme_constant_override("v_separation", 6)
	controls.add_child(bind_grid)
	for bind_def in [
			[tr_key("ui.s0390"), tr_key("ui.s0391")], [tr_key("ui.s0392"), tr_key("ui.s0393")],
			[tr_key("ui.s0394"), "Space"], [tr_key("ui.s0395"), "1 / 2 / 3"],
			[tr_key("ui.s0396"), "R"], [tr_key("ui.s0397"), "R"],
			[tr_key("ui.s0398"), "Tab"], [tr_key("ui.s0399"), "F"],
			[tr_key("ui.s0400"), "C / Home"], [tr_key("ui.s0401"), "ESC"]]:
		var a := Label.new(); a.text = bind_def[0]; bind_grid.add_child(a)
		var b := Label.new(); b.text = bind_def[1]
		b.add_theme_color_override("font_color", COL_MUTED)
		bind_grid.add_child(b)
	var bind_note := Label.new()
	bind_note.text = tr_key("ui.s0402")
	bind_note.add_theme_color_override("font_color", COL_MUTED)
	controls.add_child(bind_note)
	controls.add_child(HSeparator.new())
	_add_set_slider(controls, "pan_speed", tr_key("ui.s0403"), 0.3, 3.0, 0.1, "%.1fx")
	_add_set_check(controls, "edge_scroll", tr_key("ui.s0404"))
	_add_set_slider(controls, "edge_scroll_speed", tr_key("ui.s0405"), 0.3, 3.0, 0.1, "%.1fx")

	# --- Gameplay (+ AI merged in) ---
	var gameplay := _settings_tab_page(tr_key("ui.settings.tab.game"))
	var game_note := Label.new()
	game_note.text = tr_key("ui.settings.game.note")
	game_note.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
	game_note.add_theme_color_override("font_color", COL_MUTED)
	gameplay.add_child(game_note)
	_add_set_option(gameplay, "autosave", tr_key("ui.s0407"),
		[tr_key("ui.s0408"), tr_key("ui.s0409"), tr_key("ui.s0410"), tr_key("ui.s0036")], ["daily", "half_daily", "event", "off"])
	_add_set_option(gameplay, "language", tr_key("ui.s0411"),
		[tr_key("ui.s0412"), tr_key("ui.s0413"), "English"], ["system", "zh-Hant", "en"])
	_add_set_check(gameplay, "speech_show_speaker", tr_key("ui.s0414"))
	# World seed share/import (canonical seed tab)
	var seed_tab := _settings_tab_page(tr_key("ui.settings.tab.seed"))
	var seed_hdr := Label.new()
	seed_hdr.text = tr_key("ui.s0415")
	seed_hdr.add_theme_color_override("font_color",
		Color(0.62, 0.28, 0.20))
	seed_tab.add_child(seed_hdr)
	lbl_seed_code = Label.new()
	lbl_seed_code.text = tr_key("ui.s0416")
	lbl_seed_code.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
	seed_tab.add_child(lbl_seed_code)
	var seed_copy_row := HBoxContainer.new()
	seed_copy_row.add_theme_constant_override("separation", 6)
	seed_tab.add_child(seed_copy_row)
	btn_seed_copy = Button.new()
	btn_seed_copy.text = tr_key("ui.s0417")
	btn_seed_copy.focus_mode = Control.FOCUS_NONE
	btn_seed_copy.pressed.connect(func() -> void:
		var vals := _seed_values()
		var code := str(vals[0]) if str(vals[0]) != "" else str(vals[1])
		if code == "":
			_show_toast(tr_key("ui.s0418"), true)
		else:
			DisplayServer.clipboard_set(code)
			_show_toast(tr_key("ui.s0419") % code))
	seed_copy_row.add_child(btn_seed_copy)
	var seed_hint := Label.new()
	seed_hint.text = tr_key("ui.s0420")
	seed_hint.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
	seed_hint.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	seed_hint.add_theme_color_override("font_color", COL_MUTED)
	seed_copy_row.add_child(seed_hint)
	var seed_import_row := HBoxContainer.new()
	seed_import_row.add_theme_constant_override("separation", 6)
	seed_tab.add_child(seed_import_row)
	edt_seed_import = LineEdit.new()
	edt_seed_import.placeholder_text = tr_key("ui.s0421")
	edt_seed_import.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	seed_import_row.add_child(edt_seed_import)
	btn_seed_import = Button.new()
	btn_seed_import.text = tr_key("ui.s0422")
	btn_seed_import.focus_mode = Control.FOCUS_NONE
	var do_seed_import := func() -> void:
		var code := edt_seed_import.text.strip_edges()
		if code == "":
			_show_toast(tr_key("ui.s0423"), true)
			return
		if not _send_json_line({"type": "seed", "op": "import",
				"code": code}):
			_show_toast(tr_key("ui.s0424"), true)
		else:
			_show_toast(tr_key("ui.s0425"))
		hud_dirty = true
	btn_seed_import.pressed.connect(do_seed_import)
	edt_seed_import.text_submitted.connect(
		func(_t: String) -> void: do_seed_import.call())
	seed_import_row.add_child(btn_seed_import)

	# --- Dedicated AI Model Tab ---
	var ai_tab := _settings_tab_page(tr_key("ui.s0426"))
	_build_ai_section(ai_tab)

	# Canonical tabs shared with web (docs/ui-spec.md):
	# game/display/audio/controls/ai/save/seed/tutorial/menu/debug
	var save_tab := _settings_tab_page(tr_key("ui.settings.tab.save"))
	var b_save := Button.new()
	b_save.text = tr_key("ui.settings.save.open")
	b_save.focus_mode = Control.FOCUS_NONE
	b_save.pressed.connect(func() -> void:
		_hide_modal(menu_win)
		_open_save_window())
	save_tab.add_child(b_save)
	var tutorial_tab := _settings_tab_page(tr_key("ui.settings.tab.tutorial"))
	var b_tut := Button.new()
	b_tut.text = tr_key("ui.settings.tutorial.open")
	b_tut.focus_mode = Control.FOCUS_NONE
	b_tut.pressed.connect(func() -> void:
		tutorial_dismissed = false
		if tutorial_panel:
			tutorial_panel.visible = true)
	tutorial_tab.add_child(b_tut)
	var debug_tab := _settings_tab_page(tr_key("ui.settings.tab.debug"))
	var b_dbg := Button.new()
	b_dbg.text = tr_key("ui.settings.debug.open")
	b_dbg.focus_mode = Control.FOCUS_NONE
	b_dbg.pressed.connect(func() -> void:
		_hide_modal(menu_win)
		_toggle_modal(debug_win))
	debug_tab.add_child(b_dbg)
	# Reorder to canonical tab order (creation order differs).
	var _tab_order: Array = [gameplay, video, controls, ai_tab,
		save_tab, seed_tab, tutorial_tab, debug_tab]
	for i in _tab_order.size():
		settings_tabs.move_child(_tab_order[i].get_parent(), i)

	# --- Footer: Version + Apply / Reset / Close (spec 7.3) ---
	var foot := HBoxContainer.new()
	foot.add_theme_constant_override("separation", 8)
	foot.alignment = BoxContainer.ALIGNMENT_END
	v.add_child(foot)
	var lbl_ver := Label.new()
	lbl_ver.text = tr_key("ui.s0427") + str(snap.get("version", "dev"))
	lbl_ver.add_theme_font_size_override("font_size", maxi(11, ui_font_size - 3))
	lbl_ver.add_theme_color_override("font_color", COL_MUTED)
	lbl_ver.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	foot.add_child(lbl_ver)
	var b_reset_layout := Button.new()
	b_reset_layout.text = tr_key("ui.s0428")
	b_reset_layout.focus_mode = Control.FOCUS_NONE
	b_reset_layout.pressed.connect(func() -> void:
		saved_win_rects.clear()
		for w in all_windows:
			w.clear_custom_rect()
		_apply_font_size(ui_font_size)
		_save_ui_settings_disk()
		_show_toast(tr_key("ui.s0429")))
	foot.add_child(b_reset_layout)
	var b_reset := Button.new()
	b_reset.text = tr_key("ui.s0430")
	b_reset.focus_mode = Control.FOCUS_NONE
	b_reset.pressed.connect(_on_settings_reset)
	foot.add_child(b_reset)
	btn_settings_apply = Button.new()
	btn_settings_apply.text = tr_key("ui.s0431")
	btn_settings_apply.focus_mode = Control.FOCUS_NONE
	btn_settings_apply.pressed.connect(_on_settings_apply)
	foot.add_child(btn_settings_apply)
	var b_close := Button.new()
	b_close.text = tr_key("ui.s0432")
	b_close.focus_mode = Control.FOCUS_NONE
	b_close.pressed.connect(func() -> void: _hide_modal(menu_win))
	foot.add_child(b_close)

	settings_confirm = ConfirmationDialog.new()
	settings_confirm.theme = ui_theme
	settings_confirm.title = tr_key("ui.s0433")
	settings_confirm.dialog_text = tr_key("ui.s0434")
	settings_confirm.ok_button_text = tr_key("ui.s0435")
	settings_confirm.cancel_button_text = tr_key("ui.s0436")
	settings_confirm.confirmed.connect(func() -> void:
		settings_dirty = false
		_force_close_settings = true
		_hide_modal(menu_win)
		_force_close_settings = false)
	root.add_child(settings_confirm)
	_fill_settings_form()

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
	var prev_filling := _filling_settings
	_filling_settings = true
	chk_ai_enabled.button_pressed = bool(ai_settings.get("enabled", false))
	edt_ai_endpoint.text = str(ai_settings.get("endpoint", "http://localhost:11434/v1"))
	edt_ai_model.text = str(ai_settings.get("model", ""))
	edt_ai_key.text = str(ai_settings.get("api_key", ""))
	spin_ai_timeout.value = clampf(float(ai_settings.get("timeout_ms", 30000)), 1000.0, 120000.0)
	_filling_settings = prev_filling

func _current_ai_form_dict() -> Dictionary:
	if not chk_ai_enabled:
		return ai_settings.duplicate()
	return {
		"enabled": chk_ai_enabled.button_pressed,
		"endpoint": edt_ai_endpoint.text.strip_edges(),
		"model": edt_ai_model.text.strip_edges(),
		"api_key": edt_ai_key.text,
		"timeout_ms": clampi(int(round(spin_ai_timeout.value)), 1000, 120000),
		"temperature": float(ai_settings.get("temperature", 0.7)),
	}

func _ai_form_dirty() -> bool:
	if not chk_ai_enabled:
		return false
	var cur := _current_ai_form_dict()
	return bool(cur["enabled"]) != bool(ai_settings.get("enabled", false)) \
		or str(cur["endpoint"]) != str(ai_settings.get("endpoint", "")).strip_edges() \
		or str(cur["model"]) != str(ai_settings.get("model", "")).strip_edges() \
		or str(cur["api_key"]) != str(ai_settings.get("api_key", "")) \
		or int(cur["timeout_ms"]) != clampi(int(round(float(ai_settings.get("timeout_ms", 30000)))), 1000, 120000)

func _ping_ai_health(silent: bool = true) -> void:
	if not live_connected:
		return
	var cfg := ai_settings.duplicate()
	if not bool(cfg.get("enabled", false)):
		ai_conn_ok = null
		ai_conn_err = ""
		return
	ai_ping_silent = silent
	cfg["timeout_ms"] = clampi(int(round(float(cfg.get("timeout_ms", 30000)))), 1000, 120000)
	_send_json_line({"type": "ai_test", "config": cfg})

func _sync_ai_config_to_server() -> bool:
	var sync_cfg := ai_settings.duplicate()
	sync_cfg["timeout_ms"] = clampi(int(round(float(sync_cfg.get("timeout_ms", 30000)))), 1000, 120000)
	ai_conn_ok = null
	ai_conn_err = ""
	ai_ping_timer = 0.0
	var sent := _send_json_line({"type": "ai_config", "config": sync_cfg})
	if sent and bool(sync_cfg.get("enabled", false)):
		_ping_ai_health(true)
	return sent

func _read_ai_form() -> Dictionary:
	ai_settings = _current_ai_form_dict()
	return ai_settings

func _on_ai_save() -> void:
	var cfg := _read_ai_form()
	_save_ai_settings_disk()
	ai_settings_loaded = true
	ai_conn_ok = null
	ai_conn_err = ""
	ai_ping_timer = 0.0
	_recompute_settings_dirty()
	if not _send_json_line({"type": "ai_config", "config": cfg}):
		lbl_ai_status.text = tr_key("ui.ai.offline")
		lbl_ai_status.add_theme_color_override("font_color", Color(0.72, 0.28, 0.22))
		return
	if bool(cfg.get("enabled", false)):
		_ping_ai_health(true)
	lbl_ai_status.text = tr_key("ui.ai.saving")
	lbl_ai_status.add_theme_color_override("font_color", Color(0.62, 0.28, 0.20))

func _on_ai_test() -> void:
	var cfg := _read_ai_form()
	ai_ping_silent = false
	if not _send_json_line({"type": "ai_test", "config": cfg}):
		lbl_ai_status.text = tr_key("ui.ai.offline")
		lbl_ai_status.add_theme_color_override("font_color", Color(0.72, 0.28, 0.22))
		return
	lbl_ai_status.text = tr_key("ui.ai.testing")
	lbl_ai_status.add_theme_color_override("font_color", Color(0.62, 0.28, 0.20))

func _on_ai_manual(update_all: bool) -> void:
	if not update_all and _find_pawn(selected).is_empty():
		lbl_ai_status.text = tr_key("ui.ai.select_first")
		return
	var cfg := _read_ai_form()
	_save_ai_settings_disk()
	ai_settings_loaded = true
	_recompute_settings_dirty()
	if not _send_json_line({"type": "ai_config", "config": cfg}):
		lbl_ai_status.text = tr_key("ui.ai.offline")
		lbl_ai_status.add_theme_color_override("font_color", Color(0.72, 0.28, 0.22))
		return
	if not bool(cfg.get("enabled", false)):
		lbl_ai_status.text = tr_key("ui.s0437")
		lbl_ai_status.add_theme_color_override("font_color", Color(0.72, 0.28, 0.22))
		_show_toast(tr_key("ui.s0438"), true)
		return
	if str(cfg.get("model", "")).strip_edges() == "":
		lbl_ai_status.text = tr_key("ui.s0439")
		lbl_ai_status.add_theme_color_override("font_color", Color(0.72, 0.28, 0.22))
		_show_toast(tr_key("ui.s0439"), true)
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
				if res is Dictionary:
					ai_settings["enabled"] = en
					ai_settings["endpoint"] = ep
					ai_settings["model"] = md
					_recompute_settings_dirty()
				if not en:
					ai_conn_ok = null
					ai_conn_err = ""
				elif ai_conn_ok == null:
					_ping_ai_health(true)
				if md == "": md = tr_key("ui.ai.no_model")
				lbl_ai_status.text = tr_key("ui.ai.saved").format({"state": tr_key("ui.ai.state_on" if en else "ui.ai.state_off"), "endpoint": ep, "model": md})
				lbl_ai_status.add_theme_color_override("font_color", Color(0.25, 0.50, 0.28))
			else:
				lbl_ai_status.text = tr_key("ui.ai.save_fail").format({"error": err})
				lbl_ai_status.add_theme_color_override("font_color", Color(0.72, 0.28, 0.22))
		"test":
			if ok:
				ai_conn_ok = true
				ai_conn_err = ""
				if not ai_ping_silent or (menu_win and menu_win.visible):
					var models_v = v.get("models", [])
					var names: Array[String] = []
					if models_v is Array:
						for m in models_v: names.append(str(m))
					lbl_ai_status.text = tr_key("ui.ai.test_ok").format({"models": ", ".join(names) if not names.is_empty() else tr_key("ui.ai.test_empty")})
					lbl_ai_status.add_theme_color_override("font_color", Color(0.25, 0.50, 0.28))
			else:
				ai_conn_ok = false
				ai_conn_err = err
				if not ai_ping_silent or (menu_win and menu_win.visible):
					lbl_ai_status.text = tr_key("ui.ai.test_fail").format({"error": err})
					lbl_ai_status.add_theme_color_override("font_color", Color(0.72, 0.28, 0.22))
			ai_ping_silent = false
		"manual":
			if ok:
				var res = v.get("result", {})
				var cnt := int(res.get("queued", 1)) if res is Dictionary else 1
				lbl_ai_status.text = tr_key("ui.ai.queued").format({"count": cnt})
				lbl_ai_status.add_theme_color_override("font_color", Color(0.25, 0.50, 0.28))
			else:
				lbl_ai_status.text = tr_key("ui.ai.queue_fail").format({"error": err})
				lbl_ai_status.add_theme_color_override("font_color", Color(0.72, 0.28, 0.22))
	hud_dirty = true

# ---- Main menu / pause / save-load (spec 7) ----
func _menu_button(label: String, on_press: Callable) -> Button:
	var b := Button.new()
	b.text = label
	b.alignment = HORIZONTAL_ALIGNMENT_LEFT
	b.custom_minimum_size = Vector2(260, 44)
	b.focus_mode = Control.FOCUS_NONE
	b.add_theme_stylebox_override("normal",
		_make_panel_style(Color(COL_WASHI, 0.92), COL_WOOD, 5))
	b.add_theme_stylebox_override("hover",
		_make_panel_style(Color(0.98, 0.92, 0.84, 0.97), COL_VERMILION, 5))
	b.pressed.connect(on_press)
	return b

func _setup_main_menu_overlay(root: Control) -> void:
	# Dynamic background = the live world itself (dusk tint + particles
	# + slow camera drift in _process), washi menu card on the left.
	main_menu_overlay = Control.new()
	main_menu_overlay.set_anchors_preset(Control.PRESET_FULL_RECT)
	main_menu_overlay.visible = false
	root.add_child(main_menu_overlay)
	var dim := ColorRect.new()
	dim.set_anchors_preset(Control.PRESET_FULL_RECT)
	dim.color = Color(0.91, 0.65, 0.48, 0.20)
	main_menu_overlay.add_child(dim)
	var card := PanelContainer.new()
	card.anchor_left = 0.0; card.anchor_top = 0.5; card.anchor_bottom = 0.5
	card.grow_vertical = Control.GROW_DIRECTION_BOTH
	card.offset_left = 64
	card.add_theme_stylebox_override("panel",
		_make_panel_style(Color(COL_WASHI, 0.94), COL_WOOD, 12))
	main_menu_overlay.add_child(card)
	var v := VBoxContainer.new()
	v.add_theme_constant_override("separation", 10)
	card.add_child(v)
	var title := Label.new()
	title.text = tr_key("ui.s0440")
	title.add_theme_font_size_override("font_size", 44)
	title.add_theme_color_override("font_color", COL_INK)
	v.add_child(title)
	var sub := Label.new()
	sub.text = tr_key("ui.s0441")
	sub.add_theme_color_override("font_color", COL_MUTED)
	v.add_child(sub)
	v.add_child(_menu_button(tr_key("ui.s0442"), func() -> void:
		_set_main_menu_visible(false)))
	v.add_child(_menu_button(tr_key("ui.s0443"), func() -> void:
		_open_char_select()))
	v.add_child(_menu_button(tr_key("ui.s0445"), func() -> void:
		_open_save_window()))
	v.add_child(_menu_button(tr_key("ui.s0446"), func() -> void:
		_show_modal(menu_win)))
	v.add_child(_menu_button(tr_key("ui.s0447"), func() -> void:
		_perform_quit()))


# ---- Character select (T-UI-10, Hu: opening 3, player picks) ----
# Cards come from snapshot.character_pool (8 pool characters);
# exactly 3 must be checked before confirm sends
# new_game{seed, characters:[id...]} in pool order.
func _char_pool() -> Array:
	var pool = snap.get("character_pool", [])
	return pool if pool is Array else []

func _char_pool_sig() -> String:
	var parts: Array[String] = []
	for c in _char_pool():
		if c is Dictionary:
			parts.append(str(c.get("id", "")))
	return ",".join(parts)

func _setup_char_select_overlay(root: Control) -> void:
	char_select_overlay = Control.new()
	char_select_overlay.set_anchors_preset(Control.PRESET_FULL_RECT)
	char_select_overlay.visible = false
	char_select_overlay.mouse_filter = Control.MOUSE_FILTER_STOP
	root.add_child(char_select_overlay)
	var dim := ColorRect.new()
	dim.set_anchors_preset(Control.PRESET_FULL_RECT)
	dim.color = Color(0.14, 0.12, 0.10, 0.62)
	char_select_overlay.add_child(dim)
	var card := PanelContainer.new()
	card.anchor_left = 0.5; card.anchor_right = 0.5
	card.anchor_top = 0.5; card.anchor_bottom = 0.5
	card.grow_horizontal = Control.GROW_DIRECTION_BOTH
	card.grow_vertical = Control.GROW_DIRECTION_BOTH
	card.add_theme_stylebox_override("panel",
		_make_panel_style(Color(COL_WASHI, 0.97), COL_WOOD, 12))
	char_select_overlay.add_child(card)
	var v := VBoxContainer.new()
	v.add_theme_constant_override("separation", 8)
	card.add_child(v)
	var title := Label.new()
	title.text = tr_key("ui.char_select.title")
	title.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
	title.add_theme_font_size_override("font_size", 30)
	title.add_theme_color_override("font_color", COL_INK)
	v.add_child(title)
	char_select_hint = Label.new()
	char_select_hint.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
	char_select_hint.add_theme_color_override("font_color", COL_MUTED)
	v.add_child(char_select_hint)
	# Map size/type opening choices (Hu): 200-400, default 250;
	# plains/forest/mountain/desert/snow/river/coast.
	var map_row := HBoxContainer.new()
	map_row.alignment = BoxContainer.ALIGNMENT_CENTER
	map_row.add_theme_constant_override("separation", 6)
	v.add_child(map_row)
	var size_lbl := Label.new()
	size_lbl.text = tr_key("map.size")
	size_lbl.add_theme_color_override("font_color", COL_MUTED)
	map_row.add_child(size_lbl)
	for n in [200, 250, 300, 350, 400]:
		var sb := Button.new()
		sb.text = str(n)
		sb.toggle_mode = true
		sb.focus_mode = Control.FOCUS_NONE
		sb.custom_minimum_size = Vector2(64, 36)
		var size_val: int = n
		sb.pressed.connect(func() -> void:
			map_size_selected = size_val
			_refresh_map_select_state())
		map_size_btns[n] = sb
		map_row.add_child(sb)
	var type_lbl := Label.new()
	type_lbl.text = tr_key("map.type")
	type_lbl.add_theme_color_override("font_color", COL_MUTED)
	map_row.add_child(type_lbl)
	for t in ["plains", "forest", "mountain", "desert", "snow",
			"river", "coast"]:
		var tb := Button.new()
		tb.text = tr_key("map." + t)
		tb.toggle_mode = true
		tb.focus_mode = Control.FOCUS_NONE
		tb.custom_minimum_size = Vector2(72, 36)
		var type_val: String = t
		tb.pressed.connect(func() -> void:
			map_type_selected = type_val
			_refresh_map_select_state())
		map_type_btns[t] = tb
		map_row.add_child(tb)
	_refresh_map_select_state()
	char_select_grid = GridContainer.new()
	char_select_grid.columns = 4
	char_select_grid.add_theme_constant_override("h_separation", 10)
	char_select_grid.add_theme_constant_override("v_separation", 10)
	v.add_child(char_select_grid)
	var btn_row := HBoxContainer.new()
	btn_row.alignment = BoxContainer.ALIGNMENT_CENTER
	btn_row.add_theme_constant_override("separation", 12)
	v.add_child(btn_row)
	var btn_random := _menu_button(tr_key("ui.char_select.random"),
		func() -> void: _char_select_random())
	btn_random.alignment = HORIZONTAL_ALIGNMENT_CENTER
	btn_row.add_child(btn_random)
	char_select_confirm_btn = _menu_button(
		tr_key("ui.char_select.confirm"),
		func() -> void: _char_select_confirm())
	char_select_confirm_btn.alignment = HORIZONTAL_ALIGNMENT_CENTER
	btn_row.add_child(char_select_confirm_btn)
	var btn_back := _menu_button(tr_key("ui.char_select.back"),
		func() -> void: _close_char_select())
	btn_back.alignment = HORIZONTAL_ALIGNMENT_CENTER
	btn_row.add_child(btn_back)

func _refresh_map_select_state() -> void:
	for n in map_size_btns:
		(map_size_btns[n] as Button).button_pressed = \
			int(n) == map_size_selected
	for t in map_type_btns:
		(map_type_btns[t] as Button).button_pressed = \
			str(t) == map_type_selected

func _open_char_select() -> void:
	# Preselect the default opening 3; player adjusts from there.
	char_select_selected.clear()
	var pool := _char_pool()
	for i in range(mini(3, pool.size())):
		if pool[i] is Dictionary:
			char_select_selected[str(pool[i].get("id", ""))] = true
	_rebuild_char_select_cards()
	char_select_overlay.visible = true
	char_select_overlay.move_to_front()

func _close_char_select() -> void:
	if char_select_overlay:
		char_select_overlay.visible = false

func _rebuild_char_select_cards() -> void:
	if not char_select_grid:
		return
	char_select_pool_sig = _char_pool_sig()
	for ch in char_select_grid.get_children():
		ch.queue_free()
	char_select_card_btns.clear()
	char_select_card_checks.clear()
	var pool := _char_pool()
	# Drop selections that are no longer in the pool.
	var valid: Dictionary = {}
	for c in pool:
		if c is Dictionary:
			valid[str(c.get("id", ""))] = true
	for id in char_select_selected.keys():
		if not valid.has(id):
			char_select_selected.erase(id)
	if char_select_selected.is_empty() and not pool.is_empty():
		for i in range(mini(3, pool.size())):
			if pool[i] is Dictionary:
				char_select_selected[str(pool[i].get("id", ""))] = true
	if pool.is_empty():
		var wait_lbl := Label.new()
		wait_lbl.text = tr_key("ui.char_select.waiting")
		wait_lbl.add_theme_color_override("font_color", COL_MUTED)
		char_select_grid.add_child(wait_lbl)
	for c in pool:
		if c is Dictionary:
			char_select_grid.add_child(_make_char_card(c))
	_refresh_char_select_state()

func _make_char_card(c: Dictionary) -> Button:
	var cid := str(c.get("id", ""))
	var b := Button.new()
	b.toggle_mode = true
	b.focus_mode = Control.FOCUS_NONE
	b.custom_minimum_size = Vector2(330, 340)
	b.clip_contents = true
	b.pressed.connect(func() -> void: _toggle_char_card(cid))
	char_select_card_btns[cid] = b
	var margin := MarginContainer.new()
	margin.set_anchors_preset(Control.PRESET_FULL_RECT)
	margin.mouse_filter = Control.MOUSE_FILTER_IGNORE
	margin.add_theme_constant_override("margin_left", 12)
	margin.add_theme_constant_override("margin_right", 12)
	margin.add_theme_constant_override("margin_top", 10)
	margin.add_theme_constant_override("margin_bottom", 10)
	b.add_child(margin)
	var v := VBoxContainer.new()
	v.mouse_filter = Control.MOUSE_FILTER_IGNORE
	v.add_theme_constant_override("separation", 3)
	margin.add_child(v)
	var check := Label.new()
	check.horizontal_alignment = HORIZONTAL_ALIGNMENT_RIGHT
	check.mouse_filter = Control.MOUSE_FILTER_IGNORE
	v.add_child(check)
	char_select_card_checks[cid] = check
	var pic := TextureRect.new()
	pic.custom_minimum_size = Vector2(0, 92)
	pic.expand_mode = TextureRect.EXPAND_IGNORE_SIZE
	pic.stretch_mode = TextureRect.STRETCH_KEEP_ASPECT_CENTERED
	pic.mouse_filter = Control.MOUSE_FILTER_IGNORE
	var ci := int(c.get("char_index", -1))
	var frames: Dictionary = pawn_frames.get(ci, {})
	pic.texture = frames.get("idle", pawn_textures.get(ci, null))
	v.add_child(pic)
	var name_lbl := Label.new()
	name_lbl.text = str(c.get("name", cid))
	name_lbl.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
	name_lbl.add_theme_font_size_override("font_size", 20)
	name_lbl.add_theme_color_override("font_color", COL_INK)
	name_lbl.mouse_filter = Control.MOUSE_FILTER_IGNORE
	v.add_child(name_lbl)
	var sub := Label.new()
	var species := I18n.species_name(str(c.get("species", "")))
	sub.text = "%s · %s · %s" % [str(c.get("background", "")), species,
		tr_key("ui.char_select.age", {"age": int(c.get("age", 0))})]
	sub.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
	sub.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
	sub.add_theme_color_override("font_color", COL_MUTED)
	sub.mouse_filter = Control.MOUSE_FILTER_IGNORE
	v.add_child(sub)
	var skills: Array[String] = []
	var top = c.get("top_skills", [])
	if top is Array:
		for sk in top.slice(0, 3):
			if sk is Dictionary:
				var stars := ""
				for _i in range(int(sk.get("passion", 0))):
					stars += "★"
				skills.append("%s %d%s" % [
					I18n.skill_name(str(sk.get("id", ""))),
					int(sk.get("level", 0)), stars])
	var skill_lbl := Label.new()
	skill_lbl.text = "　".join(skills)
	skill_lbl.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
	skill_lbl.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
	skill_lbl.add_theme_color_override("font_color", COL_INK)
	skill_lbl.mouse_filter = Control.MOUSE_FILTER_IGNORE
	v.add_child(skill_lbl)
	var pers = c.get("personality", {})
	var summary := str(pers.get("summary", "")) if pers is Dictionary else ""
	var trait_names: Array[String] = []
	var traits = c.get("traits", [])
	if traits is Array:
		for t in traits:
			trait_names.append(I18n.trait_name(str(t)))
	var pers_lbl := Label.new()
	var pers_parts: Array[String] = []
	if summary != "":
		pers_parts.append(I18n.personality_text(summary))
	if not trait_names.is_empty():
		pers_parts.append(tr_key("ui.research.list_sep").join(trait_names))
	pers_lbl.text = " · ".join(pers_parts)
	pers_lbl.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
	pers_lbl.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
	pers_lbl.add_theme_font_size_override("font_size", 13)
	pers_lbl.add_theme_color_override("font_color", COL_MUTED)
	pers_lbl.mouse_filter = Control.MOUSE_FILTER_IGNORE
	v.add_child(pers_lbl)
	var card_lbl := Label.new()
	var card_text := str(c.get("card", ""))
	# Background summary: first sentence of the character card.
	var cut := card_text.find("。")
	if cut >= 0:
		card_text = card_text.substr(0, cut + 1)
	card_lbl.text = card_text
	card_lbl.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
	card_lbl.max_lines_visible = 3
	card_lbl.custom_minimum_size = Vector2(0, 52)
	card_lbl.text_overrun_behavior = TextServer.OVERRUN_TRIM_ELLIPSIS
	card_lbl.add_theme_font_size_override("font_size", 12)
	card_lbl.add_theme_color_override("font_color", COL_MUTED)
	card_lbl.mouse_filter = Control.MOUSE_FILTER_IGNORE
	v.add_child(card_lbl)
	return b

func _toggle_char_card(cid: String) -> void:
	if char_select_selected.has(cid):
		char_select_selected.erase(cid)
	else:
		char_select_selected[cid] = true
	_refresh_char_select_state()

func _char_select_random() -> void:
	var ids: Array[String] = []
	for c in _char_pool():
		if c is Dictionary:
			ids.append(str(c.get("id", "")))
	ids.shuffle()
	char_select_selected.clear()
	for i in range(mini(3, ids.size())):
		char_select_selected[ids[i]] = true
	_refresh_char_select_state()

func _refresh_char_select_state() -> void:
	var n := char_select_selected.size()
	if char_select_hint:
		char_select_hint.text = tr_key("ui.char_select.hint", {"n": n}) \
			if not _char_pool().is_empty() \
			else tr_key("ui.char_select.waiting")
	if char_select_confirm_btn:
		char_select_confirm_btn.disabled = n != 3
	for cid in char_select_card_btns.keys():
		var b: Button = char_select_card_btns[cid]
		var on: bool = char_select_selected.has(cid)
		b.button_pressed = on
		var border := COL_VERMILION if on else COL_WOOD
		var bg := Color(0.98, 0.90, 0.82, 0.98) if on \
			else Color(COL_WASHI, 0.92)
		b.add_theme_stylebox_override("normal",
			_make_panel_style(bg, border, 5))
		b.add_theme_stylebox_override("hover",
			_make_panel_style(Color(0.98, 0.92, 0.84, 0.97),
				COL_VERMILION, 5))
		b.add_theme_stylebox_override("pressed",
			_make_panel_style(bg, border, 5))
		var check: Label = char_select_card_checks.get(cid, null)
		if check:
			check.text = tr_key("ui.char_select.selected") if on \
				else tr_key("ui.char_select.unselected")
			check.add_theme_color_override("font_color",
				COL_VERMILION if on else COL_MUTED)

func _char_select_confirm() -> void:
	if char_select_selected.size() != 3:
		return
	var characters: Array[String] = []
	for c in _char_pool():
		if c is Dictionary and char_select_selected.has(str(c.get("id", ""))):
			characters.append(str(c.get("id", "")))
	if characters.size() != 3:
		return
	if not _send_json_line({"type": "new_game",
			"seed": int(Time.get_unix_time_from_system()) % 100000,
			"characters": characters,
			"map_size": map_size_selected,
			"map_type": map_type_selected}):
		_show_toast(tr_key("ui.char_select.offline"), true)
		return
	_close_char_select()
	_set_main_menu_visible(false)
	_show_toast(tr_key("ui.s0444"))

func _set_main_menu_visible(show: bool) -> void:
	if main_menu_overlay:
		main_menu_overlay.visible = show
		if show:
			main_menu_overlay.move_to_front()
	# Main menu is a clean dynamic-background scene: hide gameplay HUD.
	for panel in [top_panel, other_stock_panel, pawn_bar_scroll,
			alerts_panel, minimap_panel, tile_info_panel, inspector_panel, cell_inspector_panel,
			clock_panel, bottom_bar_panel, build_bar_panel, tool_banner,
			toast_panel, tutorial_panel]:
		if panel:
			if panel == cell_inspector_panel:
				panel.visible = (not show) and ((selected_animal_id >= 0 and not _find_animal(selected_animal_id).is_empty()) or (inspect_cell.x >= 0 and inspect_cell.y >= 0))
			elif panel == inspector_panel:
				panel.visible = (not show) and selected >= 0 and not _find_pawn(selected).is_empty()
			else:
				panel.visible = not show and panel != build_bar_panel \
					and panel != tool_banner and panel != toast_panel
	if show:
		_hide_ctx_menu()
	if speech_overlay:
		speech_overlay.visible = not show
	if not show:
		hud_dirty = true  # tutorial panel visibility re-derived in refresh

func _setup_pause_overlay(root: Control) -> void:
	pause_overlay = Control.new()
	pause_overlay.set_anchors_preset(Control.PRESET_FULL_RECT)
	pause_overlay.visible = false
	root.add_child(pause_overlay)
	var dim := ColorRect.new()
	dim.set_anchors_preset(Control.PRESET_FULL_RECT)
	dim.color = Color(0.18, 0.16, 0.14, 0.45)
	pause_overlay.add_child(dim)
	var card := PanelContainer.new()
	card.anchor_left = 0.5; card.anchor_right = 0.5
	card.anchor_top = 0.5; card.anchor_bottom = 0.5
	card.grow_horizontal = Control.GROW_DIRECTION_BOTH
	card.grow_vertical = Control.GROW_DIRECTION_BOTH
	card.add_theme_stylebox_override("panel",
		_make_panel_style(Color(COL_WASHI, 0.97), COL_WOOD, 12))
	pause_overlay.add_child(card)
	var v := VBoxContainer.new()
	v.add_theme_constant_override("separation", 8)
	card.add_child(v)
	var title := Label.new()
	title.text = tr_key("ui.s0200")
	title.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
	title.add_theme_font_size_override("font_size", 26)
	v.add_child(title)
	v.add_child(_menu_button(tr_key("ui.s0448"), func() -> void:
		_set_pause_visible(false)))
	v.add_child(_menu_button(tr_key("ui.s0449"), func() -> void:
		_open_save_window()))
	v.add_child(_menu_button(tr_key("ui.s0450"), func() -> void:
		_open_save_window()))
	v.add_child(_menu_button(tr_key("ui.s0364"), func() -> void:
		_show_modal(menu_win)))
	v.add_child(_menu_button(tr_key("ui.s0451"), func() -> void:
		pause_overlay.visible = false
		_set_main_menu_visible(true)))
	v.add_child(_menu_button(tr_key("ui.s0452"), func() -> void:
		_request_quit_with_save_prompt()))

func _set_pause_visible(show: bool) -> void:
	if not pause_overlay:
		return
	pause_overlay.visible = show
	if show:
		pause_overlay.move_to_front()
		send_speed(0)
	else:
		send_speed(last_nonzero_speed)

func _setup_quit_confirm_overlay(root: Control) -> void:
	quit_confirm_overlay = Control.new()
	quit_confirm_overlay.set_anchors_preset(Control.PRESET_FULL_RECT)
	quit_confirm_overlay.visible = false
	quit_confirm_overlay.mouse_filter = Control.MOUSE_FILTER_STOP
	root.add_child(quit_confirm_overlay)
	var dim := ColorRect.new()
	dim.set_anchors_preset(Control.PRESET_FULL_RECT)
	dim.color = Color(0.18, 0.16, 0.14, 0.55)
	dim.mouse_filter = Control.MOUSE_FILTER_STOP
	quit_confirm_overlay.add_child(dim)
	var card := PanelContainer.new()
	card.anchor_left = 0.5; card.anchor_right = 0.5
	card.anchor_top = 0.5; card.anchor_bottom = 0.5
	card.grow_horizontal = Control.GROW_DIRECTION_BOTH
	card.grow_vertical = Control.GROW_DIRECTION_BOTH
	card.custom_minimum_size = Vector2(460, 0)
	card.add_theme_stylebox_override("panel",
		_make_panel_style(Color(COL_WASHI, 0.98), COL_WOOD, 14))
	quit_confirm_overlay.add_child(card)
	var v := VBoxContainer.new()
	v.add_theme_constant_override("separation", 10)
	card.add_child(v)
	var title := Label.new()
	title.text = tr_key("ui.s0453")
	title.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
	title.add_theme_font_size_override("font_size", 22)
	title.add_theme_color_override("font_color", COL_VERMILION)
	v.add_child(title)
	var sub := Label.new()
	sub.text = tr_key("ui.s0454")
	sub.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
	sub.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
	sub.add_theme_color_override("font_color", COL_INK)
	v.add_child(sub)
	var slot_row := HBoxContainer.new()
	slot_row.add_theme_constant_override("separation", 8)
	v.add_child(slot_row)
	var slot_lbl := Label.new()
	slot_lbl.text = tr_key("ui.s0455")
	slot_row.add_child(slot_lbl)
	quit_slot_edit = LineEdit.new()
	quit_slot_edit.placeholder_text = tr_key("ui.s0456")
	quit_slot_edit.text = "slot1"
	quit_slot_edit.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	slot_row.add_child(quit_slot_edit)
	lbl_quit_status = Label.new()
	lbl_quit_status.text = ""
	lbl_quit_status.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
	lbl_quit_status.add_theme_color_override("font_color", COL_MUTED)
	v.add_child(lbl_quit_status)
	var btn_row := HBoxContainer.new()
	btn_row.alignment = BoxContainer.ALIGNMENT_CENTER
	btn_row.add_theme_constant_override("separation", 8)
	v.add_child(btn_row)
	btn_quit_save = Button.new()
	btn_quit_save.text = tr_key("ui.s0457")
	btn_quit_save.focus_mode = Control.FOCUS_NONE
	btn_quit_save.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	btn_quit_save.pressed.connect(_on_quit_save_pressed)
	btn_row.add_child(btn_quit_save)
	btn_quit_nosave = Button.new()
	btn_quit_nosave.text = tr_key("ui.s0458")
	btn_quit_nosave.focus_mode = Control.FOCUS_NONE
	btn_quit_nosave.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	btn_quit_nosave.pressed.connect(_perform_quit)
	btn_row.add_child(btn_quit_nosave)
	btn_quit_cancel = Button.new()
	btn_quit_cancel.text = tr_key("ui.s0232")
	btn_quit_cancel.focus_mode = Control.FOCUS_NONE
	btn_quit_cancel.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	btn_quit_cancel.pressed.connect(_cancel_quit_prompt)
	btn_row.add_child(btn_quit_cancel)

func _request_quit_with_save_prompt() -> void:
	if not quit_confirm_overlay:
		_perform_quit()
		return
	if quit_confirm_overlay.visible:
		quit_confirm_overlay.move_to_front()
		return
	quit_prev_speed = current_speed
	if current_speed > 0:
		send_speed(0)
	var is_ironman := str(save_settings.get("mode", "free")) == "ironman"
	var default_slot := "ironman" if is_ironman else (
		save_slot_edit.text.strip_edges()
		if (save_slot_edit and save_slot_edit.text.strip_edges() != "")
		else "slot1")
	quit_slot_edit.text = default_slot
	quit_slot_edit.editable = not is_ironman
	quit_after_save = false
	quit_save_timer = 0.0
	lbl_quit_status.text = ""
	lbl_quit_status.add_theme_color_override("font_color", COL_MUTED)
	btn_quit_save.disabled = false
	btn_quit_nosave.disabled = false
	btn_quit_cancel.disabled = false
	quit_confirm_overlay.visible = true
	quit_confirm_overlay.move_to_front()

func _on_quit_save_pressed() -> void:
	var slot := quit_slot_edit.text.strip_edges()
	if slot == "":
		lbl_quit_status.text = tr_key("ui.s0459")
		lbl_quit_status.add_theme_color_override("font_color", COL_VERMILION)
		return
	quit_after_save = true
	quit_save_timer = 0.0
	btn_quit_save.disabled = true
	btn_quit_nosave.disabled = true
	lbl_quit_status.text = tr_key("ui.s0460") % slot
	lbl_quit_status.add_theme_color_override("font_color", COL_MUTED)
	if save_slot_edit:
		save_slot_edit.text = slot
	if not _save_to_slot(slot):
		quit_after_save = false
		btn_quit_save.disabled = false
		btn_quit_nosave.disabled = false
		lbl_quit_status.text = tr_key("ui.s0461")
		lbl_quit_status.add_theme_color_override("font_color", COL_VERMILION)

func _cancel_quit_prompt() -> void:
	if quit_confirm_overlay:
		quit_confirm_overlay.visible = false
	quit_after_save = false
	quit_save_timer = 0.0
	if btn_quit_save: btn_quit_save.disabled = false
	if btn_quit_nosave: btn_quit_nosave.disabled = false
	if btn_quit_cancel: btn_quit_cancel.disabled = false
	if not (pause_overlay and pause_overlay.visible) and quit_prev_speed > 0:
		send_speed(quit_prev_speed)

func _perform_quit() -> void:
	if DisplayServer.get_name() != "headless" and not screenshot_requested and str(settings.get("window_mode", "windowed")) == "windowed":
		win_maximized = (DisplayServer.window_get_mode() == DisplayServer.WINDOW_MODE_MAXIMIZED)
	_save_ui_settings_disk()
	_cleanup_core()
	get_tree().quit()

func _setup_save_window(root: Control) -> void:
	save_win = _make_modal("save", 760.0)
	root.add_child(save_win)
	var v: VBoxContainer = save_win.setup_chrome(
		tr_key("ui.s0462"), true, 12, func() -> void: _hide_modal(save_win))
	v.add_theme_constant_override("separation", 8)
	var cols := HBoxContainer.new()
	cols.add_theme_constant_override("separation", 12)
	v.add_child(cols)
	var left_scroll := ScrollContainer.new()
	left_scroll.custom_minimum_size = Vector2(330, 300)
	left_scroll.horizontal_scroll_mode = ScrollContainer.SCROLL_MODE_DISABLED
	cols.add_child(left_scroll)
	save_list_box = VBoxContainer.new()
	save_list_box.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	save_list_box.add_theme_constant_override("separation", 4)
	left_scroll.add_child(save_list_box)
	var right := VBoxContainer.new()
	right.custom_minimum_size = Vector2(360, 0)
	right.add_theme_constant_override("separation", 6)
	cols.add_child(right)
	save_preview_rect = TextureRect.new()
	save_preview_rect.custom_minimum_size = Vector2(360, 190)
	save_preview_rect.expand_mode = TextureRect.EXPAND_IGNORE_SIZE
	save_preview_rect.stretch_mode = TextureRect.STRETCH_KEEP_ASPECT_COVERED
	right.add_child(save_preview_rect)
	save_preview_label = Label.new()
	save_preview_label.text = tr_key("ui.s0463")
	save_preview_label.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
	right.add_child(save_preview_label)
	save_slot_edit = LineEdit.new()
	save_slot_edit.placeholder_text = tr_key("ui.s0456")
	save_slot_edit.text = "slot1"
	right.add_child(save_slot_edit)
	var btn_row := HBoxContainer.new()
	btn_row.add_theme_constant_override("separation", 6)
	right.add_child(btn_row)
	var b_save := Button.new()
	b_save.text = tr_key("ui.s0464")
	b_save.focus_mode = Control.FOCUS_NONE
	b_save.pressed.connect(func() -> void: _save_to_slot())
	btn_row.add_child(b_save)
	var b_load := Button.new()
	b_load.text = tr_key("ui.s0465")
	b_load.focus_mode = Control.FOCUS_NONE
	b_load.pressed.connect(func() -> void:
		var slot := save_slot_edit.text.strip_edges()
		if slot != "":
			_send_json_line({"type": "save", "op": "load", "slot": slot}))
	btn_row.add_child(b_load)
	var b_del := Button.new()
	b_del.text = tr_key("ui.s0202")
	b_del.focus_mode = Control.FOCUS_NONE
	b_del.pressed.connect(func() -> void:
		var slot := save_slot_edit.text.strip_edges()
		if slot != "":
			_send_json_line({"type": "save", "op": "delete", "slot": slot}))
	btn_row.add_child(b_del)
	var set_row := HBoxContainer.new()
	set_row.add_theme_constant_override("separation", 6)
	v.add_child(set_row)
	var set_lbl := Label.new()
	set_lbl.text = tr_key("ui.s0466")
	set_row.add_child(set_lbl)
	opt_save_mode = OptionButton.new()
	opt_save_mode.add_item(tr_key("ui.s0467"), 0)
	opt_save_mode.add_item(tr_key("ui.s0468"), 1)
	set_row.add_child(opt_save_mode)
	opt_save_autosave = OptionButton.new()
	for i in range(4):
		opt_save_autosave.add_item([tr_key("ui.s0408"), tr_key("ui.s0409"), tr_key("ui.s0410"), tr_key("ui.s0036")][i], i)
	set_row.add_child(opt_save_autosave)
	var b_apply := Button.new()
	b_apply.text = tr_key("ui.s0469")
	b_apply.focus_mode = Control.FOCUS_NONE
	b_apply.pressed.connect(func() -> void:
		var mode := "ironman" if opt_save_mode.selected == 1 else "free"
		var auto: String = ["daily", "half_daily", "event", "off"][opt_save_autosave.selected]
		_send_json_line({"type": "save", "op": "settings",
			"mode": mode, "autosave": auto}))
	set_row.add_child(b_apply)
	save_status_label = Label.new()
	save_status_label.text = ""
	save_status_label.add_theme_color_override("font_color", COL_MUTED)
	v.add_child(save_status_label)
	var foot := HBoxContainer.new()
	foot.alignment = BoxContainer.ALIGNMENT_END
	v.add_child(foot)
	var bc := Button.new()
	bc.text = tr_key("ui.s0036")
	bc.focus_mode = Control.FOCUS_NONE
	bc.pressed.connect(func() -> void: _hide_modal(save_win))
	foot.add_child(bc)

func _open_save_window() -> void:
	_show_modal(save_win)

func _request_save_list() -> void:
	if not _send_json_line({"type": "save", "op": "list"}):
		if save_status_label:
			save_status_label.text = tr_key("ui.s0470")

func _save_to_slot(override_slot: String = "") -> bool:
	var slot := override_slot.strip_edges() if override_slot.strip_edges() != "" else (
		save_slot_edit.text.strip_edges() if save_slot_edit else "")
	if slot == "":
		return false
	# Local preview thumbnail (spec 7.4 right preview); the save itself
	# is written by core host into core/saves, shared with web.
	DirAccess.make_dir_recursive_absolute(
		ProjectSettings.globalize_path("user://save_previews"))
	var img := get_viewport().get_texture().get_image()
	if img:
		img.save_png(ProjectSettings.globalize_path(
			"user://save_previews/%s.png" % slot))
	return _send_json_line({"type": "save", "op": "save", "slot": slot})

func _refresh_save_list() -> void:
	if not save_list_box:
		return
	for ch in save_list_box.get_children():
		ch.queue_free()
	if save_slots.is_empty():
		var empty := Label.new()
		empty.text = tr_key("ui.s0471")
		empty.add_theme_color_override("font_color", COL_MUTED)
		save_list_box.add_child(empty)
	for meta in save_slots:
		if not (meta is Dictionary):
			continue
		var slot := str(meta.get("slot", ""))
		var b := Button.new()
		b.alignment = HORIZONTAL_ALIGNMENT_LEFT
		b.focus_mode = Control.FOCUS_NONE
		b.text = tr_key("ui.s0472") % [slot,
			int(meta.get("day", 1)), int(meta.get("population", 0)),
			str(meta.get("mode", "free"))]
		if slot == selected_save_slot:
			b.add_theme_color_override("font_color", COL_VERMILION)
		var cap_meta: Dictionary = meta
		b.pressed.connect(func() -> void: _select_save_slot(cap_meta))
		save_list_box.add_child(b)
	# Settings selectors reflect core truth.
	if opt_save_mode:
		opt_save_mode.selected = 1 if str(save_settings.get("mode", "free")) == "ironman" else 0
	if opt_save_autosave:
		var autos := ["daily", "half_daily", "event", "off"]
		opt_save_autosave.selected = maxi(0,
			autos.find(str(save_settings.get("autosave", "daily"))))

func _select_save_slot(meta: Dictionary) -> void:
	selected_save_slot = str(meta.get("slot", ""))
	save_slot_edit.text = selected_save_slot
	var saved_at := int(meta.get("saved_at", 0))
	var when := ""
	if saved_at > 0:
		when = Time.get_datetime_string_from_unix_time(saved_at, true)
	save_preview_label.text = tr_key("ui.s0473") % [
		selected_save_slot, int(meta.get("day", 1)),
		int(meta.get("population", 0)), int(meta.get("tick", 0)),
		str(meta.get("mode", "free")), str(meta.get("autosave", "daily")), when]
	var preview_path := ProjectSettings.globalize_path(
		"user://save_previews/%s.png" % selected_save_slot)
	if FileAccess.file_exists(preview_path):
		var img := Image.load_from_file(preview_path)
		if img:
			save_preview_rect.texture = ImageTexture.create_from_image(img)
	else:
		save_preview_rect.texture = null
	_refresh_save_list()

func _handle_save_reply(v: Dictionary) -> void:
	var op := str(v.get("op", ""))
	var ok := bool(v.get("ok", false))
	if not ok:
		var err := str(v.get("error", "unknown"))
		if op == "save" and quit_after_save:
			quit_after_save = false
			quit_save_timer = 0.0
			if btn_quit_save: btn_quit_save.disabled = false
			if btn_quit_nosave: btn_quit_nosave.disabled = false
			if lbl_quit_status:
				lbl_quit_status.text = tr_key("ui.s0474") + err
				lbl_quit_status.add_theme_color_override("font_color", COL_VERMILION)
		if save_status_label:
			save_status_label.text = tr_key("ui.s0475") + err
		_show_toast(tr_key("ui.s0474") + err, true)
		return
	var res = v.get("result", {})
	match op:
		"list":
			if res is Dictionary:
				if res.get("slots") is Array:
					save_slots = res["slots"]
				if res.get("settings") is Dictionary:
					save_settings = res["settings"]
					settings["autosave"] = str(save_settings.get("autosave", "daily"))
			_refresh_save_list()
			if save_status_label:
				save_status_label.text = tr_key("ui.s0476") % save_slots.size()
		"save":
			if quit_after_save:
				_perform_quit()
				return
			_show_toast(tr_key("ui.s0477") + save_slot_edit.text.strip_edges())
			_request_save_list()
		"load":
			if ai_settings_loaded:
				_sync_ai_config_to_server()
			_show_toast(tr_key("ui.s0478"))
			_hide_modal(save_win)
			if pause_overlay:
				pause_overlay.visible = false
			_set_main_menu_visible(false)
			send_speed(last_nonzero_speed)
			centered_once = false
		"import":
			if ai_settings_loaded:
				_sync_ai_config_to_server()
			_show_toast(tr_key("ui.s0479"))
			centered_once = false
		"delete":
			_show_toast(tr_key("ui.s0480"))
			selected_save_slot = ""
			_request_save_list()
		"settings":
			_show_toast(tr_key("ui.s0481"))
			_request_save_list()

# ---- Tool Modes ----
func _tool_supports_drag() -> bool:
	if tool_mode in ["designate", "cancel_designation", "erase", "area", "shrink", "allowed"]:
		return true
	return tool_mode == "blueprint" and DRAG_BLUEPRINT_STRUCTURES.has(tool_structure)

func _clamp_cell(cell: Vector2i) -> Vector2i:
	var w := int(snap.get("w", 100))
	var h := int(snap.get("h", 100))
	return Vector2i(clampi(cell.x, 0, maxi(0, w - 1)), clampi(cell.y, 0, maxi(0, h - 1)))

func _tool_drag_rect() -> Rect2i:
	var x1 := mini(tool_drag_start.x, tool_drag_end.x)
	var y1 := mini(tool_drag_start.y, tool_drag_end.y)
	var x2 := maxi(tool_drag_start.x, tool_drag_end.x)
	var y2 := maxi(tool_drag_start.y, tool_drag_end.y)
	return Rect2i(x1, y1, x2 - x1 + 1, y2 - y1 + 1)

func _cell_matches_designate(kind: String, cell: Vector2i) -> bool:
	match kind:
		"chop":
			return obj_map.has(cell) and int((obj_map[cell] as Dictionary).get("kind", 0)) == 1
		"gather":
			if obj_map.has(cell):
				var go: Dictionary = obj_map[cell]
				if int(go.get("kind", 0)) == 17 and int(go.get("quantity", 0)) > 0:
					return true
			var crops_arr = snap.get("crops", [])
			if crops_arr is Array:
				for cv in crops_arr:
					if cv is Dictionary and int(cv.get("x", -999)) == cell.x \
							and int(cv.get("y", -999)) == cell.y \
							and float(cv.get("growth", 0.0)) >= 1.0:
						return true
			return false
		"mine":
			var res_arr = snap.get("resources", [])
			if res_arr is Array:
				for rv in res_arr:
					if rv is Dictionary and int(rv.get("quantity", 0)) > 0 \
							and int(floor(float(rv.get("x", -999)))) == cell.x \
							and int(floor(float(rv.get("y", -999)))) == cell.y:
						return true
			return false
		"haul":
			if zone_map.get(cell, -1) == 5:
				return false
			var items_arr = snap.get("items", [])
			if items_arr is Array:
				for itv in items_arr:
					if itv is Dictionary and int(itv.get("count", 0)) > 0 \
							and int(itv.get("x", -999)) == cell.x \
							and int(itv.get("y", -999)) == cell.y:
						return true
			return false
		"fetch_water":
			if obj_map.has(cell) and int((obj_map[cell] as Dictionary).get("kind", 0)) == 18:
				return true
			var w := int(snap.get("w", 0))
			var terrain_arr = snap.get("terrain", [])
			var idx := cell.y * w + cell.x
			if terrain_arr is Array and idx >= 0 and idx < terrain_arr.size():
				var tc := int(terrain_arr[idx])
				return tc == 5 or tc == 6
			return false
		"demolish":
			if obj_map.has(cell):
				var dk := int((obj_map[cell] as Dictionary).get("kind", 0))
				return dk != 1 and dk != 17
			var wires_arr = snap.get("wires", [])
			if wires_arr is Array:
				for wv in wires_arr:
					if wv is Dictionary and int(wv.get("x", -999)) == cell.x \
							and int(wv.get("y", -999)) == cell.y:
						return true
			return false
	return false

func _count_drag_targets(rect: Rect2i) -> int:
	var count := 0
	var seen_trees: Dictionary = {}
	for gy in range(rect.position.y, rect.position.y + rect.size.y):
		for gx in range(rect.position.x, rect.position.x + rect.size.x):
			var c := Vector2i(gx, gy)
			if not _cell_matches_designate(tool_designate_kind, c):
				continue
			if tool_designate_kind == "chop" and obj_map.has(c):
				var o: Dictionary = obj_map[c]
				var ax := int(o.get("anchor_x", gx))
				var ay := int(o.get("anchor_y", gy))
				var key := Vector2i(ax, ay)
				if seen_trees.has(key):
					continue
				seen_trees[key] = true
			count += 1
	return count

func _cell_is_regrowing_berry(cell: Vector2i) -> bool:
	if not obj_map.has(cell):
		return false
	var go: Dictionary = obj_map[cell]
	return int(go.get("kind", 0)) == 17 and int(go.get("quantity", 0)) <= 0

func _count_regrowing_berries(rect: Rect2i) -> int:
	var n := 0
	for gy in range(rect.position.y, rect.position.y + rect.size.y):
		for gx in range(rect.position.x, rect.position.x + rect.size.x):
			if _cell_is_regrowing_berry(Vector2i(gx, gy)):
				n += 1
	return n

# T-WEB-67 RW zone box preview: green deploy / red blocked-skip
func _set_crop_connected(x: int, y: int, crop: String) -> void:
	# whole connected growing zone (RW), core applies rect
	var seen := {}
	var stack := [Vector2i(x, y)]
	var x1 := x
	var x2 := x
	var y1 := y
	var y2 := y
	while not stack.is_empty():
		var c: Vector2i = stack.pop_back()
		if seen.has(c) or int(zone_map.get(c, -1)) != 7:
			continue
		seen[c] = true
		x1 = mini(x1, c.x); x2 = maxi(x2, c.x)
		y1 = mini(y1, c.y); y2 = maxi(y2, c.y)
		for d in [Vector2i(1, 0), Vector2i(-1, 0), Vector2i(0, 1), Vector2i(0, -1)]:
			stack.append(c + d)
	_send_json_line({"type": "crop", "crop": crop, "x": x1, "y": y1, "x2": x2, "y2": y2})

func _zone_cell_ok(cell: Vector2i) -> bool:
	var w := int(snap.get("w", 0))
	var terrain_arr = snap.get("terrain", [])
	var tc := 0
	if terrain_arr is Array and cell.y * w + cell.x >= 0 and cell.y * w + cell.x < terrain_arr.size():
		tc = int(terrain_arr[cell.y * w + cell.x])
	var overlays: Array = zone_overlay_map.get(cell, [])
	if tool_mode == "blueprint" and tool_structure in ["stockpile", "growing", "dumping"]:
		var want := 5 if tool_structure == "stockpile" else (7 if tool_structure == "growing" else 9)
		return not obj_map.has(cell) and tc != 5 and tc != 6 and (not zone_map.has(cell) or int(zone_map[cell]) == want)
	if tool_mode == "area":
		match tool_designate_kind:
			"home":
				return tc != 6 and not overlays.has(10)
			"build_roof":
				if tc == 6 or overlays.has(11) or overlays.has(12):
					return false
				for oc in obj_map.keys():
					var o: Dictionary = obj_map[oc]
					if absi(oc.x - cell.x) <= 6 and absi(oc.y - cell.y) <= 6 and int(o.get("kind", 0)) in [2, 8, 34, 36, 39, 40]:
						return true
				return false
			"remove_roof":
				return overlays.has(11)
			"clear_snow":
				return tc == 7 and not obj_map.has(cell) and not overlays.has(14)
	if tool_mode == "shrink":
		return zone_map.has(cell) or not overlays.is_empty()
	return true

func _finish_tool_drag() -> void:
	if not tool_drag_active:
		return
	var drect := _tool_drag_rect()
	tool_drag_active = false
	var x1 := drect.position.x
	var y1 := drect.position.y
	var x2 := drect.position.x + drect.size.x - 1
	var y2 := drect.position.y + drect.size.y - 1
	match tool_mode:
		"designate":
			var hits := _count_drag_targets(drect)
			var reg := _count_regrowing_berries(drect) if tool_designate_kind == "gather" else 0
			_send_json_line({"type": "designate", "kind": tool_designate_kind, "x": x1, "y": y1, "x2": x2, "y2": y2})
			var dname := I18n.action_name("core:" + tool_designate_kind)
			if tool_designate_kind == "gather":
				if hits > 0 and reg > 0:
					_show_toast(tr_key("ui.s0482") % [dname, hits, reg])
				elif hits > 0:
					_show_toast(tr_key("ui.s0483") % [dname, hits])
				elif reg > 0:
					_show_toast(tr_key("ui.s0484") % reg, true)
				else:
					_show_toast(tr_key("ui.s0485"), true)
			elif hits > 0:
				_show_toast(tr_key("ui.s0483") % [dname, hits])
			else:
				_show_toast(tr_key("ui.s0486") % dname, true)
		"cancel_designation":
			_send_json_line({"type": "cancel_designation", "x": x1, "y": y1, "x2": x2, "y2": y2})
			_show_toast(tr_key("ui.s0487") % [drect.size.x, drect.size.y])
		"erase":
			_send_json_line({"type": "erase", "x": x1, "y": y1, "x2": x2, "y2": y2})
			_show_toast(tr_key("ui.s0488") % [drect.size.x, drect.size.y])
		"blueprint":
			_send_json_line({"type": "blueprint", "structure": tool_structure, "x": x1, "y": y1, "x2": x2, "y2": y2})
		"area":
			_send_json_line({"type": "area", "kind": tool_designate_kind, "x": x1, "y": y1, "x2": x2, "y2": y2})
		"shrink":
			_send_json_line({"type": "shrink_area", "x": x1, "y": y1, "x2": x2, "y2": y2})
		"allowed":
			if selected >= 0:
				_send_json_line({"type": "assign", "op": "allowed", "pawn_id": selected, "x": x1, "y": y1, "x2": x2, "y2": y2})
	hud_dirty = true
	queue_redraw()

func _enter_tool_mode(mode: String, st: String, pf: String, dkind: String) -> void:
	tool_mode = mode
	tool_structure = st
	tool_prefab = pf
	tool_designate_kind = dkind
	tool_drag_active = false
	inspect_cell = Vector2i(-1, -1)
	_update_tool_banner()
	if build_bar_panel and build_bar_panel.visible:
		build_built_sig = ""
		_rebuild_build_bar()
	queue_redraw()

func _clear_tool_mode() -> void:
	tool_mode = ""
	tool_structure = ""
	tool_prefab = ""
	tool_designate_kind = ""
	tool_move_from = Vector2i(-1, -1)
	tool_move_name = ""
	tool_drag_active = false
	_update_tool_banner()
	if build_bar_panel and build_bar_panel.visible:
		build_built_sig = ""
		_rebuild_build_bar()
	queue_redraw()

func _has_pending_move_for(cell: Vector2i) -> bool:
	var bps = snap.get("blueprints", [])
	if bps is Array:
		for b in bps:
			if not (b is Dictionary) or bool(b.get("done", false)) or bool(b.get("cancelled", false)):
				continue
			var mf = b.get("move_from", null)
			if mf is Array and (mf as Array).size() >= 2:
				if int(mf[0]) == cell.x and int(mf[1]) == cell.y:
					return true
				if int(b.get("x", -999)) == cell.x and int(b.get("y", -999)) == cell.y:
					return true
	return false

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
		"cancel_designation":
			tool_banner_label.text = tr_key("ui.hud.cancel_designate_hint")
		"designate":
			tool_banner_label.text = tr_key("ui.hud.designate_hint").format({"name": I18n.action_name("core:" + tool_designate_kind)})
		"move":
			tool_banner_label.text = tr_key("ui.s0489") % tool_move_name
		"deploy_sleeping_bag":
			tool_banner_label.text = tr_key("ui.s0490")
		"area", "shrink", "allowed":
			tool_banner_label.text = tr_key("area." + tool_designate_kind) if tool_mode == "area" else (tr_key("area.shrink") if tool_mode == "shrink" else tr_key("area.allowed"))

func _is_typing_focus() -> bool:
	if _any_modal_visible():
		return true
	if (quit_confirm_overlay and quit_confirm_overlay.visible) \
			or (char_select_overlay and char_select_overlay.visible) \
			or (main_menu_overlay and main_menu_overlay.visible) \
			or (pause_overlay and pause_overlay.visible):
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
	dynamic_objs.clear()
	burning_objs.clear()
	net_objs.clear()
	zone_map.clear()
	zone_info_map.clear()
	zone_overlay_map.clear()
	bp_map.clear()
	bp_id_cell.clear()
	var objs = snap.get("objects", [])
	if objs is Array:
		for o in objs:
			if o is Dictionary:
				var cell := Vector2i(int(o.get("x", 0)), int(o.get("y", 0)))
				obj_map[cell] = o
				var okind := int(o.get("kind", 0))
				if DYNAMIC_OBJ_KINDS.has(okind):
					dynamic_objs[cell] = o
				if bool(o.get("burning", false)):
					burning_objs[cell] = o
				if POWER_OBJ_KINDS.has(okind) and o.get("network_id", null) != null:
					net_objs[cell] = o.get("network_id")
	var zones = snap.get("zones", [])
	if zones is Array:
		for z in zones:
			if z is Dictionary:
				var zcell := Vector2i(int(z.get("x", 0)), int(z.get("y", 0)))
				var zkind := int(z.get("kind", 5))
				if zkind >= 10:
					if not zone_overlay_map.has(zcell):
						zone_overlay_map[zcell] = []
					(zone_overlay_map[zcell] as Array).append(zkind)
				else:
					zone_map[zcell] = zkind
					zone_info_map[zcell] = z
	var bps = snap.get("blueprints", [])
	if bps is Array:
		for b in bps:
			if b is Dictionary and not bool(b.get("done", false)) and not bool(b.get("cancelled", false)):
				var bcell := Vector2i(int(b.get("x", 0)), int(b.get("y", 0)))
				bp_map[bcell] = b
				if b.has("id"):
					bp_id_cell[int(b["id"])] = bcell

func _rebuild_key_idx_for(field: String) -> void:
	var idx := {}
	var a = snap.get(field, [])
	if a is Array:
		for i in range(a.size()):
			if a[i] is Dictionary:
				var id := _diff_identity(field, a[i])
				if id != "":
					idx[id] = i
	snap_key_idx[field] = idx

func _rebuild_all_key_idx() -> void:
	snap_key_idx.clear()
	for field in KEYED_SYNC_FIELDS:
		_rebuild_key_idx_for(field)

func _mark_obj_chunk_dirty(x: int, y: int, with_neighbors: bool = false) -> void:
	var ci := int(floor(float(x) / float(TERRAIN_CHUNK)))
	var cj := int(floor(float(y) / float(TERRAIN_CHUNK)))
	dirty_obj_chunks[Vector2i(ci, cj)] = true
	if with_neighbors:
		for d in [Vector2i(-1, 0), Vector2i(1, 0), Vector2i(0, -1), Vector2i(0, 1)]:
			var nx: int = x + d.x
			var ny: int = y + d.y
			var nci := int(floor(float(nx) / float(TERRAIN_CHUNK)))
			var ncj := int(floor(float(ny) / float(TERRAIN_CHUNK)))
			dirty_obj_chunks[Vector2i(nci, ncj)] = true

# Field-level snapshot diff merge (core snapshot_diff_from + Option D format).
# Identity mirrors core diff_identity: cell fields key by x,y,
# entity lists key by id.
func _diff_identity(field: String, e: Dictionary) -> String:
	if field == "zones":
		return "%d,%d,%d" % [int(e.get("x", 0)), int(e.get("y", 0)), int(e.get("kind", 0))]
	if field in ["objects", "resources", "crops"]:
		return "%d,%d" % [int(e.get("x", 0)), int(e.get("y", 0))]
	if e.has("id"):
		return str(int(e["id"]))
	return ""

func _parse_cell_id(id_str: String) -> Vector2i:
	var parts := id_str.split(",")
	if parts.size() == 2:
		return Vector2i(int(parts[0]), int(parts[1]))
	return Vector2i(-1, -1)

func _merge_snapshot_diff(d: Dictionary) -> bool:
	if snap.is_empty() or int(d.get("base_tick", -1)) != int(snap.get("tick", -2)):
		return false
	var set_d: Dictionary = d.get("set", {}) if d.get("set") is Dictionary else {}
	for k in set_d:
		snap[k] = set_d[k]
		if str(k) == "terrain":
			terrain_dirty_flag = true
			if world_25d: world_25d.mark_terrain_dirty()
		elif str(k) == "zones" and world_25d:
			world_25d.mark_zones_dirty()
		elif str(k) in ["objects", "resources"] and world_25d:
			world_25d.mark_static_dirty()
		elif str(k) in ["crops", "items", "blueprints"] and world_25d:
			world_25d.mark_dynamic_dirty()
	for k in (d.get("unset", []) if d.get("unset") is Array else []):
		snap.erase(str(k))
	var arr_d: Dictionary = d.get("arr", {}) if d.get("arr") is Dictionary else {}
	for k in arr_d:
		var a = snap.get(k, [])
		if a is Array:
			for c in arr_d[k]:
				if c is Array and c.size() >= 2 and int(c[0]) < a.size():
					a[int(c[0])] = c[1]
			snap[k] = a
		if str(k) == "terrain":
			terrain_dirty_flag = true
			if world_25d: world_25d.mark_terrain_dirty()
	var keyed_d: Dictionary = d.get("keyed", {}) if d.get("keyed") is Dictionary else {}
	for k_v in keyed_d:
		var k := str(k_v)
		var a: Array = snap.get(k, []) if snap.get(k) is Array else []
		if not snap_key_idx.has(k):
			_rebuild_key_idx_for(k)
		var idx: Dictionary = snap_key_idx[k]
		var kd: Dictionary = keyed_d[k_v]
		for r in (kd.get("remove", []) if kd.get("remove") is Array else []):
			var rid := str(r)
			if not idx.has(rid):
				continue
			var r_i := int(idx[rid])
			var removed_e = a[r_i]
			# Incremental side-index cleanup
			if k == "objects" and removed_e is Dictionary:
				var cell := Vector2i(int(removed_e.get("x", 0)), int(removed_e.get("y", 0)))
				var old_k := int(removed_e.get("kind", 0))
				obj_map.erase(cell)
				dynamic_objs.erase(cell)
				burning_objs.erase(cell)
				net_objs.erase(cell)
				_mark_obj_chunk_dirty(cell.x, cell.y, old_k == 2 or old_k == 8)
			elif k == "resources" and removed_e is Dictionary:
				_mark_obj_chunk_dirty(int(removed_e.get("x", 0)), int(removed_e.get("y", 0)))
			elif k == "zones" and removed_e is Dictionary:
				var zcell := Vector2i(int(removed_e.get("x", 0)), int(removed_e.get("y", 0)))
				if int(removed_e.get("kind", 5)) >= 10:
					if zone_overlay_map.has(zcell):
						(zone_overlay_map[zcell] as Array).erase(int(removed_e.get("kind", 5)))
				else:
					zone_map.erase(zcell)
					zone_info_map.erase(zcell)
			elif k == "blueprints" and removed_e is Dictionary and removed_e.has("id"):
				var bid := int(removed_e["id"])
				if bp_id_cell.has(bid):
					var bc: Vector2i = bp_id_cell[bid]
					bp_id_cell.erase(bid)
					var cur_b = bp_map.get(bc, null)
					if cur_b is Dictionary and int(cur_b.get("id", -1)) == bid:
						bp_map.erase(bc)
			# O(1) swap-remove
			var last_i := a.size() - 1
			if r_i != last_i:
				var last_e = a[last_i]
				a[r_i] = last_e
				if last_e is Dictionary:
					var last_id := _diff_identity(k, last_e)
					if last_id != "":
						idx[last_id] = r_i
			a.pop_back()
			idx.erase(rid)
		for e in (kd.get("upsert", []) if kd.get("upsert") is Array else []):
			if not (e is Dictionary):
				continue
			var id := _diff_identity(k, e)
			var old_e: Dictionary = {}
			if idx.has(id):
				var ei := int(idx[id])
				if a[ei] is Dictionary:
					old_e = a[ei]
				a[ei] = e
			else:
				idx[id] = a.size()
				a.append(e)
			# Incremental side-index update
			if k == "objects":
				var cell := Vector2i(int(e.get("x", 0)), int(e.get("y", 0)))
				var old_k := int(old_e.get("kind", 0)) if not old_e.is_empty() else 0
				var new_k := int(e.get("kind", 0))
				obj_map[cell] = e
				if DYNAMIC_OBJ_KINDS.has(new_k):
					dynamic_objs[cell] = e
				else:
					dynamic_objs.erase(cell)
				if bool(e.get("burning", false)):
					burning_objs[cell] = e
				else:
					burning_objs.erase(cell)
				if POWER_OBJ_KINDS.has(new_k) and e.get("network_id", null) != null:
					net_objs[cell] = e.get("network_id")
				else:
					net_objs.erase(cell)
				_mark_obj_chunk_dirty(cell.x, cell.y, old_k == 2 or old_k == 8 or new_k == 2 or new_k == 8)
			elif k == "resources":
				_mark_obj_chunk_dirty(int(e.get("x", 0)), int(e.get("y", 0)))
			elif k == "zones":
				var zcell := Vector2i(int(e.get("x", 0)), int(e.get("y", 0)))
				var zkind := int(e.get("kind", 5))
				if zkind >= 10:
					if not zone_overlay_map.has(zcell):
						zone_overlay_map[zcell] = []
					if not (zone_overlay_map[zcell] as Array).has(zkind):
						(zone_overlay_map[zcell] as Array).append(zkind)
				else:
					zone_map[zcell] = zkind
					zone_info_map[zcell] = e
			elif k == "blueprints":
				var bid := int(e.get("id", -1))
				if bool(e.get("done", false)) or bool(e.get("cancelled", false)):
					if bp_id_cell.has(bid):
						var bc: Vector2i = bp_id_cell[bid]
						bp_id_cell.erase(bid)
						var cur_b = bp_map.get(bc, null)
						if cur_b is Dictionary and int(cur_b.get("id", -1)) == bid:
							bp_map.erase(bc)
				else:
					var bcell := Vector2i(int(e.get("x", 0)), int(e.get("y", 0)))
					bp_map[bcell] = e
					if bid >= 0:
						bp_id_cell[bid] = bcell
		snap[k] = a
		snap_key_idx[k] = idx
		if world_25d:
			if k == "objects" or k == "resources":
				world_25d.mark_static_dirty()
			elif k == "zones":
				world_25d.mark_zones_dirty()
			elif k == "crops" or k == "items" or k == "blueprints":
				world_25d.mark_dynamic_dirty()
	# Option D pawn hot/cold delta merge
	var p_rm = d.get("pawns_remove", [])
	var p_hot = d.get("pawns_hot", {})
	var p_cold = d.get("pawns_cold", {})
	if (p_rm is Array and not p_rm.is_empty()) \
			or (p_hot is Dictionary and not p_hot.is_empty()) \
			or (p_cold is Dictionary and not p_cold.is_empty()):
		var pawns: Array = snap.get("pawns", []) if snap.get("pawns") is Array else []
		if not snap_key_idx.has("pawns"):
			_rebuild_key_idx_for("pawns")
		var pidx: Dictionary = snap_key_idx["pawns"]
		if p_rm is Array:
			for rv in p_rm:
				var rid := str(int(rv))
				if not pidx.has(rid):
					continue
				var ri := int(pidx[rid])
				var last_i := pawns.size() - 1
				if ri != last_i:
					var last_p = pawns[last_i]
					pawns[ri] = last_p
					if last_p is Dictionary and last_p.has("id"):
						pidx[str(int(last_p["id"]))] = ri
				pawns.pop_back()
				pidx.erase(rid)
		for channel in [p_hot, p_cold]:
			if not (channel is Dictionary):
				continue
			for id_k in channel:
				var patch = channel[id_k]
				if not (patch is Dictionary):
					continue
				var id_str := str(id_k)
				if pidx.has(id_str):
					var pslot = pawns[int(pidx[id_str])]
					if pslot is Dictionary:
						for pk in patch:
							pslot[pk] = patch[pk]
				else:
					var fresh := (patch as Dictionary).duplicate()
					if not fresh.has("id"):
						fresh["id"] = int(id_str)
					pidx[id_str] = pawns.size()
					pawns.append(fresh)
		snap["pawns"] = pawns
		snap_key_idx["pawns"] = pidx
	snap["tick"] = d.get("tick", snap.get("tick", 0))
	return true

func _apply_snapshot(v: Dictionary, is_live: bool, is_diff: bool = false) -> void:
	if not is_diff:
		snap = v
		terrain_dirty_flag = true
		obj_chunks_dirty_all = true
		_rebuild_all_key_idx()
		_rebuild_lookup_maps()
		if _is_25d():
			world_25d.sync_from_snapshot(snap, true)
		else:
			_sync_terrain_chunks()
			_sync_object_chunks()
	else:
		if _is_25d():
			world_25d.sync_from_snapshot(snap, false)
		else:
			var wth := _weather()
			var snow := float(wth["precipitation"]) if str(wth["kind"]) == "snow" else 0.0
			if terrain_dirty_flag or snappedf(snow, 0.1) != terrain_cache_snow:
				_sync_terrain_chunks()
				terrain_dirty_flag = false
			_sync_object_chunks()
	# Character select opened before the roster arrived: fill cards
	# once character_pool lands (full snapshot / locale resend).
	if char_select_overlay and char_select_overlay.visible \
			and _char_pool_sig() != char_select_pool_sig:
		_rebuild_char_select_cards()
	if is_live:
		live_snapshot_received = true
		if snap.has("speed"):
			current_speed = int(snap.speed)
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
			var trail_v = p.get("trail", null)
			var last_tt := int(pawn_last_trail_tick.get(pid, -1))
			var max_tt := last_tt
			if (not pawn_vis_pos.has(pid)) or screenshot_requested or (pawn_vis_pos[pid] as Vector2).distance_to(tile_c) > TILE * 16.0:
				pawn_vis_pos[pid] = tile_c
				pawn_vis_from[pid] = tile_c
				pawn_vis_to[pid] = tile_c
				pawn_vis_path[pid] = PackedVector2Array([tile_c])
				pawn_vis_t[pid] = 1.0
				if trail_v is Array:
					for ent in trail_v:
						if ent is Array and ent.size() >= 3:
							max_tt = maxi(max_tt, int(ent[0]))
				pawn_last_trail_tick[pid] = max_tt
			elif pawn_vis_to.get(pid, tile_c) != tile_c:
				var cur_p: Vector2 = pawn_vis_pos[pid]
				var pts := PackedVector2Array([cur_p])
				if trail_v is Array:
					for ent in trail_v:
						if ent is Array and ent.size() >= 3:
							var et := int(ent[0])
							if et > last_tt:
								if et > max_tt:
									max_tt = et
								var wp := Vector2(float(ent[1]) + 0.5, float(ent[2]) + 0.5) * TILE
								if pts[pts.size() - 1].distance_squared_to(wp) > 0.25:
									pts.append(wp)
				if pts[pts.size() - 1].distance_squared_to(tile_c) > 0.25:
					pts.append(tile_c)
				pawn_last_trail_tick[pid] = max_tt
				pawn_vis_path[pid] = pts
				pawn_vis_from[pid] = cur_p
				pawn_vis_to[pid] = tile_c
				pawn_vis_t[pid] = 0.0
	for old_id in pawn_vis_pos.keys():
		if not alive_ids.has(old_id):
			pawn_vis_pos.erase(old_id)
			pawn_vis_from.erase(old_id)
			pawn_vis_to.erase(old_id)
			pawn_vis_path.erase(old_id)
			pawn_vis_t.erase(old_id)
			pawn_last_trail_tick.erase(old_id)
	if (force_drafted or insp_tab_override != "") and selected < 0 and not pawns.is_empty():
		selected = int(pawns[0].get("id", -1))
	elif selected >= 0:
		var found := false
		for p in pawns:
			if p is Dictionary and int(p.get("id", -1)) == selected:
				found = true
				break
		if not found:
			selected = -1
			follow_selected = false
	if selected_animal_id >= 0 and _find_animal(selected_animal_id).is_empty():
		selected_animal_id = -1
	_ingest_debug_records()
	if is_live:
		_record_trend_sample()
	if sync_pool_timer >= 1.0:
		sync_pool_timer = 0.0
		_sync_lights()
		_sync_smoke()
	if build_bar_panel and build_bar_panel.visible:
		_rebuild_build_bar()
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

func _clear_selection() -> void:
	selected = -1
	selected_animal_id = -1
	follow_selected = false
	targeted_hostile_id = null
	inspect_cell = Vector2i(-1, -1)
	if inspector_panel: inspector_panel.visible = false
	if cell_inspector_panel: cell_inspector_panel.visible = false
	hud_dirty = true
	queue_redraw()

func _find_animal(aid: int) -> Dictionary:
	if aid < 0:
		return {}
	for a in snap.get("animals", []):
		if a is Dictionary and int(a.get("id", -1)) == aid:
			return a
	return {}

func _hit_test_animal(wpos: Vector2) -> Dictionary:
	var best: Dictionary = {}
	var best_d := TILE * 0.95
	for a in snap.get("animals", []):
		if not (a is Dictionary):
			continue
		var asp := str(a.get("species", ""))
		var vs: Dictionary = _animal_visual_state("a" + str(a.get("id", asp)), float(a.get("x", 0)), float(a.get("y", 0)))
		var pos: Vector2 = vs["pos"]
		var ac := Vector2(pos.x + 0.5, pos.y + 0.55) * TILE
		var d := wpos.distance_to(ac)
		if d < best_d:
			best_d = d
			best = a
	return best

func _cmd_animal(aid: int, op: String, toast_msg: String, immediate_pawn_action: String = "") -> void:
	if not _send_json_line({"type": "animal", "op": op, "animal_id": int(aid)}):
		_show_toast(tr_key("ui.s0491"), true)
		return
	if immediate_pawn_action != "" and selected >= 0:
		_send_json_line({"type": "intent", "pawn_id": int(selected), "action_id": immediate_pawn_action, "params": {"animal_id": int(aid)}})
	_show_toast(toast_msg)
	hud_dirty = true
	queue_redraw()

func _resolve_obj_anchor(cell: Vector2i) -> Vector2i:
	if obj_map.has(cell):
		var o: Dictionary = obj_map[cell]
		var anc = o.get("anchor", null)
		if anc is Array and (anc as Array).size() >= 2:
			return Vector2i(int(anc[0]), int(anc[1]))
	return cell

func _projected_box_contains(screen_pos: Vector2, cx: float, cz: float, hw: float, h_top: float, z_pad: float = 0.35) -> bool:
	var p0 := _world_2d_to_screen(Vector2((cx - hw) * TILE, (cz + z_pad) * TILE), 0.0)
	var p1 := _world_2d_to_screen(Vector2((cx + hw) * TILE, (cz + z_pad) * TILE), 0.0)
	var p2 := _world_2d_to_screen(Vector2((cx - hw) * TILE, (cz - z_pad) * TILE), h_top)
	var p3 := _world_2d_to_screen(Vector2((cx + hw) * TILE, (cz - z_pad) * TILE), h_top)
	var min_x := minf(minf(p0.x, p1.x), minf(p2.x, p3.x))
	var max_x := maxf(maxf(p0.x, p1.x), maxf(p2.x, p3.x))
	var min_y := minf(minf(p0.y, p1.y), minf(p2.y, p3.y))
	var max_y := maxf(maxf(p0.y, p1.y), maxf(p2.y, p3.y))
	return screen_pos.x >= min_x and screen_pos.x <= max_x and screen_pos.y >= min_y and screen_pos.y <= max_y

func _pick_visual_cell(screen_pos: Vector2, ground_wpos: Vector2) -> Vector2i:
	var gcell := Vector2i(int(floor(ground_wpos.x / TILE)), int(floor(ground_wpos.y / TILE)))
	if not _is_25d():
		return _resolve_obj_anchor(gcell)
	var inv_cp := clampf(world_25d.inv_cos_pitch if world_25d else 2.0, 1.0, 2.5)
	var res_local: Dictionary = {}
	var res_arr = snap.get("resources", [])
	if res_arr is Array:
		for rv in res_arr:
			if rv is Dictionary:
				var rx := int(floor(float(rv.get("x", -999))))
				var ry := int(floor(float(rv.get("y", -999))))
				if rx >= gcell.x - 2 and rx <= gcell.x + 2 and ry >= gcell.y and ry <= gcell.y + 4:
					res_local[Vector2i(rx, ry)] = rv
	var items_local: Dictionary = {}
	var items_arr = snap.get("items", [])
	if items_arr is Array:
		for itv in items_arr:
			if itv is Dictionary:
				var ix := int(floor(float(itv.get("x", -999))))
				var iy := int(floor(float(itv.get("y", -999))))
				if ix >= gcell.x - 2 and ix <= gcell.x + 2 and iy >= gcell.y and iy <= gcell.y + 4:
					items_local[Vector2i(ix, iy)] = true
	# Front-to-back scan so foreground tall sprites win over objects behind them
	for dy in [4, 3, 2, 1, 0]:
		var oy: int = gcell.y + int(dy)
		for dx in [-2, -1, 0, 1, 2]:
			var ox: int = gcell.x + int(dx)
			var c := Vector2i(ox, oy)
			if obj_map.has(c):
				var o: Dictionary = obj_map[c]
				if o.get("anchor", null) is Array:
					continue
				var kind := int(o.get("kind", 0))
				if kind == 1:
					var big := int(o.get("footprint", 1)) >= 2
					var bx := float(ox + 1) if big else float(ox) + 0.5
					var bz := (float(oy + 1) if big else float(oy)) + 0.80
					var dw := 2.35 * (1.85 if big else 1.0)
					var dh := dw * 1.05
					if _projected_box_contains(screen_pos, bx, bz, dw * 0.36, dh * 0.88, 0.08):
						return c
				elif kind >= 2:
					var oh := 0.75
					var z_off := 0.0
					if kind == 21: oh = 2.3
					elif kind == 17: oh = 1.05
					elif kind in [2, 6, 8, 11, 14, 15, 16, 18, 20, 22, 23, 24]: oh = 0.95
					elif kind == 3:
						oh = 0.55
						z_off = -0.25
					if _projected_box_contains(screen_pos, float(ox) + 0.5, float(oy) + 0.5 + z_off, 0.48, oh, 0.35):
						return c
			if res_local.has(c):
				if _projected_box_contains(screen_pos, float(ox) + 0.5, float(oy) + 0.68, 0.56, 0.92 * inv_cp, 0.30):
					return c
			if items_local.has(c):
				if _projected_box_contains(screen_pos, float(ox) + 0.5, float(oy) + 0.72, 0.48, 0.68 * inv_cp, 0.25):
					return c
			if bp_map.has(c):
				if _projected_box_contains(screen_pos, float(ox) + 0.5, float(oy) + 0.5, 0.48, 0.55, 0.35):
					return c
	return _resolve_obj_anchor(gcell)

func _cell_has_inspectable(cell: Vector2i) -> bool:
	if obj_map.has(cell) or bp_map.has(cell) or zone_map.has(cell):
		return true
	for key in ["resources", "items", "crops"]:
		var arr = snap.get(key, [])
		if arr is Array:
			for e in arr:
				if e is Dictionary and int(floor(float(e.get("x", -999)))) == cell.x and int(floor(float(e.get("y", -999)))) == cell.y:
					return true
	return false

func toggle_follow() -> void:
	if selected < 0:
		follow_selected = false
		hud_dirty = true
		return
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
		if screenshot_requested \
				or (main_menu_overlay and main_menu_overlay.visible) \
				or not live_snapshot_received:
			_perform_quit()
		else:
			_request_quit_with_save_prompt()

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

func _any_speech_active() -> bool:
	for p in snap.get("pawns", []):
		if p is Dictionary and p.get("speech", null) is Dictionary:
			return true
	return false

# ---- Main Loop ----
func _process(delta: float) -> void:
	elapsed_total += delta
	minimap_rebuild_timer += delta
	hud_heavy_timer += delta
	sync_pool_timer += delta
	particle_timer += delta
	_update_chunk_visibility()
	if perf_enabled:
		perf_frame_ms = lerpf(perf_frame_ms, delta * 1000.0, 0.05)
		perf_print_timer += delta
		if perf_print_timer >= 5.0:
			perf_print_timer = 0.0
			var extra_3d := ""
			if _is_25d():
				var st3: Dictionary = world_25d.get_perf_stats()
				extra_3d = " | 2.5D ch=%d ws=%d w=%d p=%d sh=%d li=%d ds=%d lod=%s" % [
					int(st3["chunks"]), int(st3["world_sprites"]), int(st3["walls"]),
					int(st3["props"]), int(st3["shadows"]), int(st3["lights"]),
					int(st3["dyn_sprites"]), "macro" if bool(st3["macro_lod"]) else "micro"]
			print("[perf] frame %.1fms (%.0f fps) draw ema %.1fms max %.1fms hud %.1fms draws %d tick %d%s" % [
				perf_frame_ms, 1000.0 / maxf(perf_frame_ms, 0.01),
				perf_draw_ms, perf_draw_max, perf_hud_ms, perf_draws,
				int(snap.get("tick", 0)), extra_3d])
			perf_draw_max = 0.0
	if live_connected:
		var ai_p = snap.get("ai", null)
		if ai_p is Dictionary and ai_p.get("config") is Dictionary and bool(ai_p["config"].get("enabled", false)):
			ai_ping_timer += delta
			if ai_ping_timer >= 15.0:
				ai_ping_timer = 0.0
				_ping_ai_health(true)
			perf_draws = 0

	if toast_timer > 0.0:
		toast_timer -= delta
		if toast_timer <= 0.0 and toast_panel:
			toast_panel.visible = false

	if quit_after_save:
		quit_save_timer += delta
		if quit_save_timer >= 5.0:
			quit_after_save = false
			quit_save_timer = 0.0
			if btn_quit_save: btn_quit_save.disabled = false
			if btn_quit_nosave: btn_quit_nosave.disabled = false
			if lbl_quit_status:
				lbl_quit_status.text = tr_key("ui.s0492")
				lbl_quit_status.add_theme_color_override("font_color", COL_VERMILION)

	# Poll TCP stream
	peer.poll()
	var st := peer.get_status()
	if st == StreamPeerTCP.STATUS_CONNECTED:
		if not live_connected:
			live_connected = true
			hud_dirty = true
			_send_json_line({"type": "set_locale", "lang": I18n.current_lang()})
			if ai_settings_loaded and not ai_config_synced:
				ai_config_synced = true
				_sync_ai_config_to_server()
			if save_win and save_win.visible:
				_request_save_list()
		var n := peer.get_available_bytes()
		if n > 0:
			buf += peer.get_utf8_string(n)
			var lines := buf.split("\n")
			buf = lines[lines.size() - 1]
			var latest: Dictionary = {}
			var got_full := false
			var diff_desync := false
			for i in range(lines.size() - 1):
				var line := lines[i].strip_edges()
				if line != "":
					var v = JSON.parse_string(line)
					if v is Dictionary:
						var msg_t := str(v.get("type", ""))
						if msg_t == "snapshot":
							latest = v
							snap = v
							got_full = true
							_rebuild_all_key_idx()
							_rebuild_lookup_maps()
						elif msg_t == "snapshot_diff":
							# diffs chain on the retained snapshot;
							# apply in order, render once at the end
							if _merge_snapshot_diff(v):
								latest = snap
							else:
								diff_desync = true
						elif msg_t == "ai_reply":
							_handle_ai_reply(v)
						elif msg_t == "save_reply":
							_handle_save_reply(v)
						elif msg_t == "cmd_reply" and bool(v.get("ok", false)) \
								and str(v.get("cmd", "")) == "new_game":
							centered_once = false
							_show_toast(tr_key("ui.s0493"))
						elif msg_t == "cmd_reply" and not bool(v.get("ok", true)):
							_show_toast("%s：%s" % [str(v.get("cmd", "")), I18n.translate_core_error(str(v.get("error", "error")))], true)
			if diff_desync:
				# lost the diff chain: reconnect, server resends full
				peer.disconnect_from_host()
				live_connected = false
				reconnect_timer = 0.0
			elif not latest.is_empty():
				_apply_snapshot(latest, true, not got_full)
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

	# Linear interpolation across the full snapshot interval
	# (200ms): exponential lerp converged in ~80ms then froze
	# until the next snapshot = move-stop-move stutter.
	var any_pawn_moved := false
	for pid_v in pawn_vis_to.keys():
		var pid := int(pid_v)
		var t := float(pawn_vis_t.get(pid, 1.0))
		if t >= 1.0:
			continue
		t = minf(1.0, t + delta / 0.2)
		pawn_vis_t[pid] = t
		var prev_pos: Vector2 = pawn_vis_pos.get(pid, pawn_vis_to[pid])
		var next_pos: Vector2 = pawn_vis_to[pid]
		var pts: PackedVector2Array = pawn_vis_path.get(pid, PackedVector2Array())
		if pts.size() >= 2:
			var total_len := 0.0
			for si in range(pts.size() - 1):
				total_len += pts[si].distance_to(pts[si + 1])
			if total_len > 0.001:
				var target_d := total_len * t
				var acc := 0.0
				for si in range(pts.size() - 1):
					var seg_l := pts[si].distance_to(pts[si + 1])
					if acc + seg_l >= target_d or si == pts.size() - 2:
						var frac := clampf((target_d - acc) / maxf(seg_l, 0.001), 0.0, 1.0)
						next_pos = pts[si].lerp(pts[si + 1], frac)
						break
					acc += seg_l
			else:
				next_pos = pts[pts.size() - 1]
		else:
			var from_p: Vector2 = pawn_vis_from.get(pid, pawn_vis_to[pid])
			var to_p: Vector2 = pawn_vis_to[pid]
			next_pos = from_p.lerp(to_p, t)
		pawn_vis_pos[pid] = next_pos
		if absf(next_pos.x - prev_pos.x) > 0.4:
			pawn_facing[pid] = 1.0 if next_pos.x > prev_pos.x else -1.0
		if next_pos.distance_to(prev_pos) > 0.4:
			pawn_dir[pid] = next_pos - prev_pos
		any_pawn_moved = true
	if any_pawn_moved:
		queue_redraw()

	# Keyboard camera pan vs mouse edge scroll (separate speeds)
	var key_move := Vector2.ZERO
	if not _is_typing_focus():
		if Input.is_key_pressed(KEY_W) or Input.is_key_pressed(KEY_UP): key_move.y -= 1.0
		if Input.is_key_pressed(KEY_S) or Input.is_key_pressed(KEY_DOWN): key_move.y += 1.0
		if Input.is_key_pressed(KEY_A) or Input.is_key_pressed(KEY_LEFT): key_move.x -= 1.0
		if Input.is_key_pressed(KEY_D) or Input.is_key_pressed(KEY_RIGHT): key_move.x += 1.0
	var edge_move := Vector2.ZERO
	if key_move == Vector2.ZERO and bool(settings.get("edge_scroll", false)) \
			and get_window().has_focus() \
			and not _any_modal_visible() \
			and not (quit_confirm_overlay and quit_confirm_overlay.visible) \
			and not (main_menu_overlay and main_menu_overlay.visible) \
			and not (pause_overlay and pause_overlay.visible):
		var mp := get_viewport().get_mouse_position()
		var vs := get_viewport_rect().size
		if mp.x >= 0.0 and mp.y >= 0.0 and mp.x <= vs.x and mp.y <= vs.y:
			if mp.x < 16.0: edge_move.x -= 1.0
			elif mp.x > vs.x - 16.0: edge_move.x += 1.0
			if mp.y < 16.0: edge_move.y -= 1.0
			elif mp.y > vs.y - 16.0: edge_move.y += 1.0
	if key_move != Vector2.ZERO:
		follow_selected = false
		var boost := 1.8 if Input.is_key_pressed(KEY_SHIFT) else 1.0
		var pan_mul := clampf(float(settings.get("pan_speed", 1.0)), 0.3, 3.0)
		cam.position += key_move.normalized() * PAN_SPEED * pan_mul * boost * delta / cam.zoom.x
		queue_redraw()
		hud_dirty = true
	elif edge_move != Vector2.ZERO:
		follow_selected = false
		var edge_mul := clampf(float(settings.get("edge_scroll_speed", 1.0)), 0.3, 3.0)
		cam.position += edge_move.normalized() * PAN_SPEED * edge_mul * delta / cam.zoom.x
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
	# T-WEB-97/99 (Hu: 邊界不能卷過去＋留一段捲軸背景):
	# viewport-aware clamp allowing MAP_MARGIN tiles of scroll
	# background past the edge, never further; centre if smaller.
	var half_vp := get_viewport_rect().size * 0.5 / maxf(cam.zoom.x, 0.01)
	var margin := 4.0 * TILE
	cam.position.x = mw * 0.5 if mw + margin * 2.0 <= half_vp.x * 2.0 else clampf(cam.position.x, half_vp.x - margin, mw - half_vp.x + margin)
	cam.position.y = mh * 0.5 if mh + margin * 2.0 <= half_vp.y * 2.0 else clampf(cam.position.y, half_vp.y - margin, mh - half_vp.y + margin)

	# CanvasModulate day/night + warm PointLights + particles
	_update_daynight_and_lights()
	if _is_25d():
		var tint_25 := _sample_daynight_tint(_visual_hour())
		var lum_25 := 0.2126 * tint_25.r + 0.7152 * tint_25.g + 0.0722 * tint_25.b
		var dark_25 := clampf(1.0 - lum_25, 0.0, 1.0)
		world_25d.sync_camera(cam.position, cam.zoom.x, get_viewport_rect().size)
		world_25d.update_frame(delta, elapsed_total, tint_25, dark_25, _wind_amt(), cam.zoom.x)
	if particle_timer >= 0.25:
		particle_timer = 0.0
		_update_particles()
	if cell_inspector_panel and cell_inspector_panel.visible:
		_position_cell_popover()
	# Breathing / wind / firefly-adjacent redraw at ~15fps (no deformation).
	redraw_timer += delta
	if redraw_timer >= 0.1:
		redraw_timer = 0.0
		queue_redraw()
	# Main-menu dynamic background: extremely slow drift around camp.
	if main_menu_overlay and main_menu_overlay.visible:
		var pawns_mm: Array = snap.get("pawns", []) if snap.get("pawns") is Array else []
		if not pawns_mm.is_empty():
			var sum := Vector2.ZERO
			var cnt := 0
			for p in pawns_mm:
				if p is Dictionary:
					sum += Vector2(float(p.get("x", 0)) + 0.5,
						float(p.get("y", 0)) + 0.5) * TILE
					cnt += 1
			if cnt > 0:
				cam.position = sum / float(cnt) + Vector2(
					sin(elapsed_total * 0.07) * 90.0,
					cos(elapsed_total * 0.05) * 55.0)
				queue_redraw()

	# Update hovered tile coordinate (use visual 2.5D sprite picking when not placing blueprints)
	var mpos := get_viewport().get_mouse_position()
	var wp := _screen_to_world_2d(mpos)
	var nh := _pick_visual_cell(mpos, wp) if tool_mode == "" else Vector2i(int(floor(wp.x / TILE)), int(floor(wp.y / TILE)))
	if nh != hover_cell:
		hover_cell = nh
		hud_dirty = true
		if tool_mode != "":
			queue_redraw()

	if hud_dirty or int(snap.get("tick", -1)) != last_hud_tick:
		var _ht0 := Time.get_ticks_usec() if perf_enabled else 0
		_refresh_hud(hud_dirty)
		if perf_enabled:
			perf_hud_ms = lerpf(perf_hud_ms,
				float(Time.get_ticks_usec() - _ht0) / 1000.0, 0.2)
		hud_dirty = false
		last_hud_tick = int(snap.get("tick", -1))

	if speech_overlay and (_is_25d() or any_pawn_moved or _any_speech_active()):
		speech_overlay.queue_redraw()

	if screenshot_requested:
		if screenshot_countdown < 0 and ((live_snapshot_received and elapsed_total >= screenshot_delay_sec) or elapsed_total >= maxf(4.5, screenshot_delay_sec + 4.5)):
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

# ---- Resource trend (Anno-style, Godot_spec.md 3.2 / 5.2) ----
# Client-only history: sample stock every >=30 ticks, compare against the
# sample closest to one game hour ago (150 ticks at 3600 ticks/day).
func _record_trend_sample() -> void:
	var tick := int(snap.get("tick", 0))
	if not trend_samples.is_empty():
		var gap := tick - int(trend_samples[-1]["tick"])
		if gap < 0 or gap > 900:
			trend_samples.clear()  # new game / reconnect: history is meaningless
		elif gap < 30:
			return
	var stock: Dictionary = snap.get("stock", {}) if snap.get("stock") is Dictionary else {}
	var vals: Dictionary = {}
	for k in stock.keys():
		vals[str(k)] = int(stock[k])
	for k in SURVIVAL_KEYS:
		vals[k] = _stock_val(stock, "raw_water") + _stock_val(stock, "dirty_water") if k == "dirty_water" else _stock_val(stock, k)
	var pw = snap.get("power", null)
	vals["power"] = int(pw.get("stored", 0)) if pw is Dictionary else 0
	trend_samples.append({"tick": tick, "values": vals})
	while trend_samples.size() > 2 and tick - int(trend_samples[0]["tick"]) > 900:
		trend_samples.pop_front()

func _trend_delta(key: String, now_val: int) -> int:
	# Returns delta vs ~1 game hour ago, or a sentinel when no history yet.
	var tick := int(snap.get("tick", 0))
	var best: Dictionary = {}
	for smp in trend_samples:
		if int(smp["tick"]) <= tick - 120:
			best = smp
		else:
			break
	if best.is_empty():
		return 999999
	return now_val - int((best["values"] as Dictionary).get(key, now_val))

func _trend_suffix(key: String, now_val: int) -> String:
	var d := _trend_delta(key, now_val)
	if d == 999999:
		return " ·"
	if d > 0:
		return " ▲%d" % d
	if d < 0:
		return " ▼%d" % -d
	return " ─"

# ---- HUD Refresh ----
func _refresh_hud(force_heavy: bool = false) -> void:
	# Connection status
	if live_connected:
		lbl_status.text = tr_key("ui.status.connected")
		lbl_status.add_theme_color_override("font_color", Color(0.30, 0.48, 0.28))
	elif not core_spawned or peer.get_status() == StreamPeerTCP.STATUS_CONNECTING:
		lbl_status.text = tr_key("ui.status.connecting")
		lbl_status.add_theme_color_override("font_color", Color(0.66, 0.46, 0.12))
	else:
		lbl_status.text = tr_key("ui.status.offline")
		lbl_status.add_theme_color_override("font_color", Color(0.72, 0.30, 0.22))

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
		lbl.text = "%s %d%s" % [I18n.item_name(k), val, _trend_suffix(k, val)]
		var td := _trend_delta(k, val)
		lbl.tooltip_text = (tr_key("ui.s0494") % (tr_key("ui.s0495") if td == 999999 else ("%+d" % td))) + "\n" + tr_key("ui.s0006")
		var col := COL_INK
		match k:
			"clean_water":
				if val == 0: col = Color(0.72, 0.26, 0.20)
				elif val < pop: col = Color(0.66, 0.46, 0.12)
			"dirty_water":
				if cw < pop and val < 2: col = Color(0.66, 0.46, 0.12)
			"food", "preserved_food":
				if food_total < pop: col = Color(0.72, 0.26, 0.20)
				elif food_total < pop * 2: col = Color(0.66, 0.46, 0.12)
			"wood":
				if val == 0: col = Color(0.72, 0.26, 0.20)
				elif val < 12: col = Color(0.66, 0.46, 0.12)
			"plank":
				if val == 0: col = Color(0.66, 0.46, 0.12)
		if col == COL_INK:
			var td2 := _trend_delta(k, val)
			if td2 != 999999 and td2 > 0: col = Color(0.30, 0.42, 0.28)
			elif td2 != 999999 and td2 < 0: col = Color(0.70, 0.30, 0.20)
		lbl.add_theme_color_override("font_color", col)

	var pw = snap.get("power", null)
	if pw is Dictionary:
		var pst := int(pw.get("stored", 0))
		var pcap := int(pw.get("cap", 200))
		var pnet := int(pw.get("gen", 0)) - int(pw.get("use", 0))
		var nets := _power_networks()
		var out_count := 0
		var unwired_count := 0
		var net_tips: Array[String] = []
		for n in nets:
			if n is Dictionary:
				var is_unwired_solo := int(n.get("wire_cells", 0)) == 0 \
					and int(n.get("devices", 0)) <= 1 \
					and int(n.get("cap", 0)) == 0 \
					and int(n.get("gen", 0)) == 0
				var net_state := ""
				if bool(n.get("outage", false)):
					if is_unwired_solo:
						unwired_count += 1
						net_state = tr_key("ui.s0496")
					else:
						out_count += 1
						net_state = tr_key("ui.s0497")
				var nid_disp := int(n.get("id", 0)) + 1
				net_tips.append(tr_key("ui.s0498") % [
					nid_disp, int(n.get("gen", 0)),
					int(n.get("use", 0)), int(n.get("stored", 0)),
					int(n.get("cap", 0)), _fmt_num(n.get("wire_cells", null)),
					_fmt_num(n.get("devices", null)),
					_fmt_num(n.get("consumers", null)),
					net_state])
		lbl_surv_power.text = tr_key("ui.s0499") % [pst, pcap,
			_trend_suffix("power", pst),
			(tr_key("ui.s0500") % out_count) if out_count > 0 else ""]
		lbl_surv_power.tooltip_text = tr_key("ui.s0501") % [
			int(pw.get("gen", 0)), int(pw.get("use", 0)),
			(tr_key("ui.s0502") % _fmt_num(pw.get("wire_count", null)))
				if pw.get("wire_count", null) != null else "",
			("；" + "；".join(net_tips)) if not net_tips.is_empty() else "",
			(tr_key("ui.s0503") % unwired_count) if unwired_count > 0 else ""]
		lbl_surv_power.add_theme_color_override("font_color",
			Color(0.72, 0.26, 0.20) if pst <= 5 or out_count > 0 else (Color(0.66, 0.46, 0.12) if pnet < 0 else Color(0.55, 0.44, 0.16)))

	var mood_sum := 0.0
	for p in pawns:
		if p is Dictionary and bool(p.get("alive", true)):
			mood_sum += float(p.get("mood", 50.0))
	var avg_mood := int(round(mood_sum / float(maxi(pop, 1)))) if pop > 0 else 0
	lbl_surv_pop.text = tr_key("ui.s0504") % [pop, avg_mood]
	lbl_surv_pop.add_theme_color_override("font_color",
		Color(0.30, 0.42, 0.28) if avg_mood >= 55 else (Color(0.66, 0.46, 0.12) if avg_mood >= 30 else Color(0.72, 0.26, 0.20)))
	var seas_v = snap.get("season", null)
	var seas_str := tr_key("ui.s0004")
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

	# Alerts & events: graded clickable cards (spec 5.3). Vermilion =
	# critical, warm yellow = warning, moss = daily. Click lerps camera.
	var cards: Array = []
	var incidents = snap.get("incidents", [])
	if incidents is Array:
		for inc in incidents:
			if not (inc is Dictionary): continue
			var ik := str(inc.get("kind", ""))
			var istatus := str(inc.get("status", "active"))
			if istatus in ["resolved", "expired", "refused", "accepted"]:
				continue
			var iid := int(inc.get("id", -1))
			var iname := str(inc.get("name", ""))
			var idetail := str(inc.get("detail", ""))
			var suffix := ""
			if iname not in ["", "<null>"]:
				suffix += "「%s」" % iname
			if idetail not in ["", "<null>"]:
				suffix += " " + idetail
			# Graded: fire / caravan ambush = critical (vermilion),
			# tank leak / equipment failure / pending refugee = warning.
			var ilevel := "warning"
			var itext := ""
			var iactions: Array = []
			match ik:
				"fire":
					ilevel = "critical"
					itext = tr_key("ui.s0505")
				"tank_leak":
					itext = tr_key("ui.s0506")
				"refugee":
					itext = tr_key("ui.s0507") + suffix
					if inc.get("expires_tick", null) != null:
						itext += tr_key("ui.s0508") % int(inc.get("expires_tick", 0))
					if istatus == "pending":
						iactions = [
							[tr_key("ui.s0326"), {"type": "incident", "op": "accept",
								"incident_id": iid, "id": iid}],
							[tr_key("ui.s0327"), {"type": "incident", "op": "refuse",
								"incident_id": iid, "id": iid}]]
				"caravan_ambush":
					ilevel = "critical"
					itext = tr_key("ui.s0509") + suffix + tr_key("ui.s0510")
				"raid", "hostile_raid", "hostiles":
					ilevel = "critical"
					itext = tr_key("ui.s0511") + suffix + tr_key("ui.s0512")
				"equipment_failure":
					itext = tr_key("ui.s0513") + suffix + tr_key("ui.s0514")
				_:
					itext = tr_key("ui.s0515") + I18n.incident_name(ik) + suffix
			cards.append({"level": ilevel, "text": itext,
				"detail": _incident_preview_text(inc.get("preview", null)),
				"actions": iactions,
				"x": float(inc.get("x", -1)) if inc.get("x") != null else -1.0,
				"y": float(inc.get("y", -1)) if inc.get("y") != null else -1.0})
	var hostiles_v = snap.get("hostiles", [])
	if hostiles_v is Array and not (hostiles_v as Array).is_empty():
		var alive_hostiles := 0
		var first_hx := -1.0
		var first_hy := -1.0
		for hv in hostiles_v:
			if hv is Dictionary and bool(hv.get("alive", true)):
				alive_hostiles += 1
				if first_hx < 0.0:
					first_hx = float(hv.get("x", -1))
					first_hy = float(hv.get("y", -1))
		if alive_hostiles > 0:
			cards.append({"level": "critical",
				"text": tr_key("ui.s0516") % alive_hostiles,
				"x": first_hx, "y": first_hy})
	var ma = snap.get("material_alerts", [])
	if ma is Array:
		for a in ma:
			if not (a is Dictionary): continue
			var it := I18n.item_name(str(a.get("item", "")))
			var miss := int(a.get("missing", 0))
			var lbl_txt := str(a.get("label", ""))
			var txt := tr_key("ui.s0517") % [it, miss]
			if lbl_txt != "":
				var lbl_zh := I18n.recipe_name(lbl_txt)
				if lbl_zh == lbl_txt:
					lbl_zh = I18n.structure_name(lbl_txt)
				txt += "（%s）" % lbl_zh
			var ax := -1.0
			var ay := -1.0
			for bp in snap.get("blueprints", []):
				if bp is Dictionary and not bool(bp.get("done", false)) \
						and (bp.get("needs", {}) as Dictionary).has(str(a.get("item", ""))):
					ax = float(bp.get("x", -1)); ay = float(bp.get("y", -1))
					break
			cards.append({"level": "warning", "text": txt, "x": ax, "y": ay})
	var za = snap.get("zone_alerts", [])
	if za is Array:
		for z in za:
			if z is Dictionary and str(z.get("kind", "")) == "no_stockpile":
				cards.append({"level": "warning",
					"text": tr_key("ui.s0518"), "x": -1.0, "y": -1.0})
	var ev_details = snap.get("event_details", [])
	if ev_details is Array and not ev_details.is_empty():
		var shown := 0
		for ev in ev_details:
			if shown >= 8:
				break
			if not (ev is Dictionary): continue
			var ek := str(ev.get("kind", ""))
			var etxt := str(ev.get("text", ""))
			if ek in ALERT_IGNORED_KINDS or etxt.contains(tr_key("ui.s0519")) or etxt.contains(tr_key("ui.s0520")) or etxt.contains("order_cancelled"):
				continue
			var level := "info"
			if ek.contains("fire") or ek.contains("breach") or ek.contains("mood") \
					or ek.contains("starv") or ek.contains("death") or ek.contains("leak"):
				level = "critical"
			elif ek.contains("shortage") or ek.contains("blocked") or ek.contains("hungry"):
				level = "warning"
			cards.append({"level": level,
				"text": "• " + etxt,
				"x": float(ev.get("x", -1)) if ev.get("x") != null else -1.0,
				"y": float(ev.get("y", -1)) if ev.get("y") != null else -1.0})
			shown += 1
	else:
		var evs: Array = snap.get("events", []) if snap.get("events") is Array else []
		var shown := 0
		for ev_s in evs:
			if shown >= 8:
				break
			var s := str(ev_s)
			if s.contains(tr_key("ui.s0519")) or s.contains(tr_key("ui.s0520")) or s.contains("order_cancelled") or s.contains("blueprint_cancelled"):
				continue
			cards.append({"level": "info", "text": "• " + s,
				"x": -1.0, "y": -1.0})
			shown += 1
	# T-UI-12: no resident empty alerts panel; show only with cards.
	if alerts_panel:
		alerts_panel.visible = cards.any(func(c: Dictionary) -> bool: return str(c.get("level", "info")) != "info")
	var cards_sig := ""
	for card in cards:
		cards_sig += str(card["level"]) + ":" + str(card["text"]) + ":" \
			+ str(card.get("detail", "")) + ":" \
			+ str((card.get("actions", []) as Array).size()) + "\n"
	if cards_sig != alerts_sig and alerts_box:
		alerts_sig = cards_sig
		for ch in alerts_box.get_children():
			ch.queue_free()
		for card in cards:
			var level := str(card["level"])
			var accent := COL_MOSS
			var bg := Color(0.90, 0.94, 0.86, 0.92)
			if level == "critical":
				accent = COL_VERMILION
				bg = Color(0.98, 0.88, 0.84, 0.96)
			elif level == "warning":
				accent = Color(0.85, 0.62, 0.20)
				bg = Color(0.98, 0.93, 0.80, 0.94)
			var btn := Button.new()
			btn.text = str(card["text"])
			btn.alignment = HORIZONTAL_ALIGNMENT_LEFT
			btn.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
			btn.focus_mode = Control.FOCUS_NONE
			btn.size_flags_horizontal = Control.SIZE_EXPAND_FILL
			btn.size_flags_vertical = Control.SIZE_SHRINK_BEGIN
			btn.custom_minimum_size = Vector2(0, 36)
			btn.add_theme_stylebox_override("disabled",
				_make_panel_style(bg, accent, 3))
			btn.add_theme_stylebox_override("normal",
				_make_panel_style(bg, accent, 3))
			btn.add_theme_stylebox_override("hover",
				_make_panel_style(bg.lightened(0.05), accent, 3))
			btn.add_theme_color_override("font_color", COL_INK)
			var cx := float(card["x"])
			var cy := float(card["y"])
			btn.tooltip_text = str(card["text"]) + (("\n" + str(card.get("detail", ""))) if str(card.get("detail", "")) != "" else "")
			if cx >= 0.0 and cy >= 0.0:
				btn.tooltip_text += tr_key("ui.s0521") % [int(cx), int(cy)]
				btn.pressed.connect(func() -> void:
					_jump_camera_to(cx, cy))
			else:
				btn.disabled = true
				btn.add_theme_color_override("font_disabled_color", COL_INK)
			var cactions: Array = card.get("actions", []) \
				if card.get("actions") is Array else []
			var cdetail := str(card.get("detail", ""))
			if cactions.is_empty() and cdetail == "":
				alerts_box.add_child(btn)
			elif cactions.is_empty():
				var cwrap := VBoxContainer.new()
				cwrap.add_theme_constant_override("separation", 2)
				cwrap.add_child(btn)
				var dlbl := Label.new()
				dlbl.text = cdetail
				dlbl.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
				dlbl.add_theme_stylebox_override("normal",
					_make_panel_style(bg, accent, 5))
				dlbl.add_theme_font_size_override("font_size",
					maxi(11, content_font_size - 3))
				dlbl.add_theme_color_override("font_color", COL_INK)
				cwrap.add_child(dlbl)
				alerts_box.add_child(cwrap)
			else:
				var crow := HBoxContainer.new()
				crow.add_theme_constant_override("separation", 4)
				crow.add_child(btn)
				for adef in cactions:
					var ab := Button.new()
					ab.text = str(adef[0])
					ab.focus_mode = Control.FOCUS_NONE
					ab.custom_minimum_size = Vector2(52, 36)
					ab.add_theme_stylebox_override("normal",
						_make_panel_style(Color(0.98, 0.93, 0.80, 0.96),
							Color(0.85, 0.62, 0.20), 3))
					ab.add_theme_color_override("font_color", COL_INK)
					var acmd: Dictionary = adef[1]
					ab.pressed.connect(func() -> void:
						if not _send_json_line(acmd):
							_show_toast(tr_key("ui.s0063"), true)
						alerts_sig = ""
						hud_dirty = true)
					crow.add_child(ab)
				if cdetail == "":
					alerts_box.add_child(crow)
				else:
					var cwrap2 := VBoxContainer.new()
					cwrap2.add_theme_constant_override("separation", 2)
					cwrap2.add_child(crow)
					var dlbl2 := Label.new()
					dlbl2.text = cdetail
					dlbl2.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
					dlbl2.add_theme_stylebox_override("normal",
						_make_panel_style(bg, accent, 5))
					dlbl2.add_theme_font_size_override("font_size",
						maxi(11, content_font_size - 3))
					dlbl2.add_theme_color_override("font_color", COL_INK)
					cwrap2.add_child(dlbl2)
					alerts_box.add_child(cwrap2)
	lbl_alerts.visible = false
	lbl_events.visible = false

	# Minimap: texture rebuild throttled (10k set_pixel + upload
	# was a large slice of HUD time); dots/viewport every refresh.
	if minimap_ctrl:
		var vp_size := get_viewport_rect().size
		var half_t := (vp_size * 0.5 / cam.zoom.x) / TILE
		if _is_25d():
			half_t.y /= maxf(0.25, sin(deg_to_rad(world_25d.pitch_deg)))
		var c_t := cam.position / TILE
		var vr := Rect2(c_t - half_t, half_t * 2.0)
		var counts := "%d/%d/%d" % [
			(snap.get("objects", []) as Array).size() if snap.get("objects") is Array else 0,
			(snap.get("zones", []) as Array).size() if snap.get("zones") is Array else 0,
			(snap.get("resources", []) as Array).size() if snap.get("resources") is Array else 0]
		if minimap_rebuild_timer >= 2.0 or counts != minimap_last_counts:
			minimap_rebuild_timer = 0.0
			minimap_last_counts = counts
			minimap_ctrl.update_from_snapshot(snap, vr)
		else:
			minimap_ctrl.update_dynamic(snap, vr)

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
	var p_icon := tr_key("ui.s0352")
	if phase == "dawn": p_icon = tr_key("ui.s0522")
	elif phase == "day": p_icon = tr_key("ui.s0523")
	elif phase == "dusk": p_icon = tr_key("ui.s0524")
	lbl_clock_time.text = "%s %02d:%02d  %s" % [p_icon, hh, mm, I18n.phase_name(phase)]
	lbl_clock_sub.text = tr_key("ui.s0525") % [day_n, seas_str, _weather_label()]

	btn_follow.text = tr_key("ui.hud.btn_following" if follow_selected else "ui.hud.btn_follow")
	for sp_val in speed_buttons.keys():
		var b: Button = speed_buttons[sp_val]
		if sp_val == current_speed:
			b.add_theme_color_override("font_color", COL_VERMILION)
		else:
			b.remove_theme_color_override("font_color")

	# Bottom AI button indicator (honest connectivity + audit state)
	var ai_obj = snap.get("ai", null)
	var ai_on := false
	var ai_pending := 0
	var ai_av: Array = []
	if ai_obj is Dictionary:
		ai_pending = int(ai_obj.get("pending", 0))
		if ai_obj.get("config") is Dictionary:
			ai_on = bool(ai_obj["config"].get("enabled", false))
		if ai_obj.get("audit") is Array:
			ai_av = ai_obj["audit"]
	if ai_on and not ai_av.is_empty() and ai_av[0] is Dictionary:
		var a0: Dictionary = ai_av[0]
		var sig := "%s:%s:%s:%s" % [a0.get("tick", 0), a0.get("pawn_id", 0), a0.get("status", ""), a0.get("error", "")]
		if sig != ai_last_audit_sig:
			ai_last_audit_sig = sig
			var ast := str(a0.get("status", ""))
			if ast == "fallback":
				ai_conn_ok = false
				ai_conn_err = I18n.ai_rationale_text(str(a0.get("error", "fallback")))
			elif ast == "ok":
				ai_conn_ok = true
				ai_conn_err = ""
	if menu_buttons.has("ai"):
		var ab: Button = menu_buttons["ai"]
		if not ai_on:
			ab.text = "AI"
			ab.remove_theme_color_override("font_color")
			ab.tooltip_text = tr_key("ui.s0526")
		elif ai_pending > 0:
			ab.text = "AI …"
			ab.add_theme_color_override("font_color", Color(0.75, 0.48, 0.14))
			ab.tooltip_text = tr_key("ui.s0527") % ai_pending
		elif ai_conn_ok == false:
			ab.text = "AI !"
			ab.add_theme_color_override("font_color", COL_VERMILION)
			ab.tooltip_text = tr_key("ui.s0528") % (ai_conn_err if ai_conn_err != "" else tr_key("ui.s0529"))
		elif ai_conn_ok == true:
			ab.text = "AI ●"
			ab.add_theme_color_override("font_color", Color(0.25, 0.50, 0.28))
			ab.tooltip_text = tr_key("ui.s0530") % str(ai_obj["config"].get("model", ""))
		else:
			ab.text = "AI ○"
			ab.add_theme_color_override("font_color", Color(0.62, 0.42, 0.18))
			ab.tooltip_text = tr_key("ui.s0531")
	if lbl_ai_info and ai_obj is Dictionary:
		var last_txt := tr_key("ui.ai.none")
		if not ai_av.is_empty() and ai_av[0] is Dictionary:
			var a0: Dictionary = ai_av[0]
			last_txt = "%s %s %s" % [
				I18n.ai_rationale_text(str(a0.get("status", ""))),
				I18n.reason_name(str(a0.get("reason", ""))),
				tr_key(str(a0.get("goal", ""))) if str(a0.get("goal", "")).begins_with("direction.") else str(a0.get("goal", ""))]
		lbl_ai_info.text = tr_key("ui.ai.pending_info").format({"pending": ai_pending, "last": last_txt})

	_refresh_tutorial()
	_refresh_seed_section()

	# Independent Pawn Inspector + Cell/Object/Item Inspector
	var heavy := force_heavy or hud_heavy_timer >= 0.34
	if heavy:
		hud_heavy_timer = 0.0
	var show_pawn := selected >= 0 and not _find_pawn(selected).is_empty()
	if inspector_panel and not (main_menu_overlay and main_menu_overlay.visible):
		inspector_panel.visible = show_pawn
	if insp_pawn_box:
		insp_pawn_box.visible = show_pawn
	if heavy and show_pawn:
		_refresh_pawn_inspector()
	var show_animal := selected_animal_id >= 0 and not _find_animal(selected_animal_id).is_empty()
	var show_cell := show_animal or (inspect_cell.x >= 0 and inspect_cell.y >= 0)
	if cell_inspector_panel and not (main_menu_overlay and main_menu_overlay.visible):
		cell_inspector_panel.visible = show_cell
	_layout_bottom_inspectors()
	if heavy and show_cell:
		_refresh_cell_inspector()

	# Refresh open modals that depend on live tick (heavy-throttled)
	if heavy and warehouse_win and warehouse_win.visible: _rebuild_warehouse_window()
	if heavy and sys_win and sys_win.visible: _rebuild_systems_window()
	if heavy and research_win and research_win.visible: _rebuild_research_window()
	if heavy and debug_win and debug_win.visible: _refresh_debug_log()
	if work_win and work_win.visible:
		var wsig := ""
		for wp_p in pawns:
			if wp_p is Dictionary: wsig += str(wp_p.get("id", "")) + ","
		if wsig != work_built_sig:
			work_built_sig = wsig
			_rebuild_work_window()

func _pawn_death_text(p: Dictionary) -> String:
	var cause_v = p.get("death_cause", null)
	var detail_v = p.get("death_detail", null)
	var health_v = p.get("health", null)
	if (cause_v == null or str(cause_v) in ["", "<null>"]) and health_v is Dictionary:
		cause_v = (health_v as Dictionary).get("death_cause", null)
		detail_v = (health_v as Dictionary).get("death_detail", detail_v)
	var cause := "" if cause_v == null else str(cause_v)
	var detail := "" if detail_v == null else str(detail_v)
	return I18n.death_cause_text(cause, detail)

func _pawn_death_short(p: Dictionary) -> String:
	var cause_v = p.get("death_cause", null)
	var health_v = p.get("health", null)
	if (cause_v == null or str(cause_v) in ["", "<null>"]) and health_v is Dictionary:
		cause_v = (health_v as Dictionary).get("death_cause", null)
	var cause := "" if cause_v == null else str(cause_v)
	return I18n.death_cause_short(cause)

func _refresh_pawn_bar(pawns: Array) -> void:
	var seen: Dictionary = {}
	var alive_order: Array[int] = []
	var dead_order: Array[int] = []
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
			vb.offset_left = 6; vb.offset_right = -6; vb.offset_top = 6; vb.offset_bottom = -5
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
			l_job.add_theme_color_override("font_color", COL_MUTED)
			vb.add_child(l_job)
			var cap_pid := pid
			btn.pressed.connect(func() -> void:
				selected = cap_pid
				selected_animal_id = -1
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
		var p_alive := bool(p.get("alive", true))
		if p_alive:
			alive_order.append(pid)
			var has_dir := p.get("direction") is Dictionary
			var jv = p.get("job", null)
			var jraw := "" if (jv == null or str(jv) == "") else str(jv)
			var jzh := I18n.action_name(jraw)
			var jicon := I18n.action_icon(jraw)
			var p_away := bool(p.get("away", false))
			lname.text = (tr_key("ui.s0532") if bool(p.get("needs_rescue", false)) else "") + (tr_key("ui.s0533") if p_away else "") + pname
			lname.remove_theme_color_override("font_color")
			ljob.text = tr_key("ui.s0534") if p_away else "%s %s" % [jicon, jzh]
			ljob.add_theme_color_override("font_color", COL_MUTED)
			var mood := float(p.get("mood", 50.0))
			mbar_c.value = mood
			mbar_c.modulate = Color.WHITE
			btn_c.tooltip_text = tr_key("ui.s0535") % [pname, tr_key("ui.s0536") if bool(p.get("needs_rescue", false)) else "", tr_key("ui.s0537") % str(p.get("expedition_id", "?")) if p_away else "", jzh, int(mood)]
			if pid == selected:
				btn_c.add_theme_stylebox_override("normal", _make_panel_style(Color(0.98, 0.90, 0.80, 0.97), COL_VERMILION, 2))
			else:
				btn_c.add_theme_stylebox_override("normal", _make_panel_style(Color(COL_WASHI, 0.92), COL_WOOD, 2))
		else:
			dead_order.append(pid)
			var d_short := _pawn_death_short(p)
			var d_full := _pawn_death_text(p)
			lname.text = "✕ " + pname
			lname.add_theme_color_override("font_color", Color(0.42, 0.36, 0.34))
			ljob.text = "✕ " + d_short
			ljob.add_theme_color_override("font_color", COL_VERMILION)
			mbar_c.value = 0.0
			mbar_c.modulate = Color(0.55, 0.55, 0.55, 0.55)
			btn_c.tooltip_text = tr_key("ui.s0538") % [pname, d_full]
			var dborder := COL_VERMILION if pid == selected else Color(0.56, 0.50, 0.46)
			btn_c.add_theme_stylebox_override("normal", _make_panel_style(Color(0.84, 0.80, 0.76, 0.78), dborder, 2))
	var order_idx := 0
	for opid in alive_order:
		pawn_bar_box.move_child(pawn_cards[opid]["btn"], order_idx)
		order_idx += 1
	for opid in dead_order:
		pawn_bar_box.move_child(pawn_cards[opid]["btn"], order_idx)
		order_idx += 1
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
		parts.append(I18n.zone_name(int(zone_map[hover_cell]))
			+ _zone_moisture_text(hover_cell))
	if bp_map.has(hover_cell):
		var bp: Dictionary = bp_map[hover_cell]
		var tot := float(bp.get("work_total", 1))
		var left := float(bp.get("work_left", tot))
		var pct := int(round(clampf(1.0 - left / maxf(1.0, tot), 0.0, 1.0) * 100.0))
		parts.append(tr_key("ui.s0539") % [I18n.structure_name(str(bp.get("structure", ""))), pct])
	if obj_map.has(hover_cell):
		var o: Dictionary = obj_map[hover_cell]
		var oname := _tree_name(o) if int(o.get("kind", 0)) == 1 \
			else I18n.object_name(int(o.get("kind", 0)))
		var dur = o.get("durability", null)
		var mdur = o.get("max_durability", null)
		if dur != null and mdur != null:
			parts.append("%s (%d/%d)" % [oname, int(dur), int(mdur)])
		else:
			parts.append(oname)
		if int(o.get("kind", 0)) == 25:
			var hst := _sprinkler_state(o)
			parts.append(tr_key("ui.s0540") % _fmt_num(hst["radius"]) \
				if bool(hst["active"]) else \
				(tr_key("ui.s0541") if bool(hst["broken"]) else tr_key("ui.s0542")))
	else:
		var wv_arr = snap.get("wires", [])
		if wv_arr is Array:
			for wv in wv_arr:
				if wv is Dictionary and int(wv.get("x", -999)) == hover_cell.x and int(wv.get("y", -999)) == hover_cell.y:
					parts.append(tr_key("ui.s0543") % (tr_key("ui.s0083") if bool(wv.get("powered", true)) else tr_key("ui.s0084")))
					break
	for rv in snap.get("resources", []):
		if rv is Dictionary and int(floor(float(rv.get("x", -999)))) == hover_cell.x and int(floor(float(rv.get("y", -999)))) == hover_cell.y:
			parts.append(tr_key("ui.s0544") % [I18n.item_name(str(rv.get("kind", "scrap"))), int(rv.get("quantity", 0))])
			break
	var h_items: Array[String] = []
	for itv in snap.get("items", []):
		if itv is Dictionary and int(itv.get("x", -999)) == hover_cell.x and int(itv.get("y", -999)) == hover_cell.y:
			h_items.append("%s×%d" % [I18n.item_name(str(itv.get("item", ""))), int(itv.get("count", 1))])
	if not h_items.is_empty():
		parts.append(tr_key("ui.s0545") + "、".join(h_items))
	for cv in snap.get("crops", []):
		if cv is Dictionary and int(cv.get("x", -999)) == hover_cell.x and int(cv.get("y", -999)) == hover_cell.y:
			parts.append(tr_key("ui.s0546") % [I18n.item_name(str(cv.get("crop", ""))), int(round(float(cv.get("growth", 0.0)) * 100.0))])
			break
	for p in snap.get("pawns", []):
		if p is Dictionary and int(p.get("x", -99)) == hover_cell.x and int(p.get("y", -99)) == hover_cell.y:
			var pnm := str(p.get("name", "?"))
			parts.append(pnm if bool(p.get("alive", true)) else tr_key("ui.s0547") % [pnm, _pawn_death_short(p)])
			break
	for a in snap.get("animals", []):
		if a is Dictionary and int(a.get("x", -99)) == hover_cell.x and int(a.get("y", -99)) == hover_cell.y:
			var asp := str(a.get("species", ""))
			var astate := tr_key("ui.s0548") if bool(a.get("tamed", false)) else tr_key("ui.s0058")
			parts.append(tr_key("ui.s0549") % [I18n.animal_name(asp), astate])
			break
	for hv in snap.get("hostiles", []):
		if hv is Dictionary and int(hv.get("x", -99)) == hover_cell.x \
				and int(hv.get("y", -99)) == hover_cell.y:
			var hfrac := _hostile_hp_frac(hv)
			parts.append(tr_key("ui.s0550") % [
				_hostile_name_text(hv),
				" HP %d%%" % int(round(hfrac * 100.0))
				if hfrac >= 0.0 else ""])
			break
	lbl_tile_info.text = "\n".join(parts)

func _l3_enabled() -> bool: # T-WEB-110 L3 off: hide direction/AI items
	var ai_obj = snap.get("ai", null)
	return ai_obj is Dictionary and ai_obj.get("config") is Dictionary \
		and bool(ai_obj["config"].get("enabled", false))

func _refresh_pawn_inspector() -> void:
	var sel_p := _find_pawn(selected)
	if sel_p.is_empty():
		for ab in action_buttons: ab.disabled = not live_connected
		if btn_ai_pawn: btn_ai_pawn.disabled = not live_connected
		if btn_clear_dir: btn_clear_dir.disabled = not live_connected
		if btn_cancel_job: btn_cancel_job.disabled = not live_connected
		inspector_panel.set_title(tr_key("ui.s0008"))
		if insp_portrait:
			insp_portrait.texture = null
		lbl_sel_name.remove_theme_color_override("font_color")
		lbl_sel_job.remove_theme_color_override("font_color")
		lbl_sel_name.text = tr_key("ui.hud.no_pawn")
		if lbl_sel_sub: lbl_sel_sub.text = ""
		lbl_sel_meta.text = ""
		lbl_sel_job.text = ""
		if lbl_sel_next: lbl_sel_next.text = tr_key("ui.s0010")
		if btn_dir_chip: btn_dir_chip.text = tr_key("ui.s0011")
		if bar_job_prog: bar_job_prog.visible = false
		lbl_sel_dir.text = tr_key("ui.hud.direction_none")
		lbl_sel_dir_meta.text = ""
		_refresh_health_gear({})
		return

	var sel_alive := bool(sel_p.get("alive", true))
	var sel_away := bool(sel_p.get("away", false))
	var can_command := live_connected and sel_alive and not sel_away
	for ab in action_buttons: ab.disabled = not can_command
	if btn_ai_pawn: btn_ai_pawn.disabled = not live_connected or not sel_alive
	if btn_clear_dir: btn_clear_dir.disabled = not live_connected or not sel_alive
	if btn_cancel_job: btn_cancel_job.disabled = not live_connected or not sel_alive
	var l3_on := _l3_enabled()
	if btn_ai_pawn: btn_ai_pawn.visible = l3_on
	if btn_clear_dir: btn_clear_dir.visible = l3_on
	if lbl_sel_dir: lbl_sel_dir.visible = l3_on
	if lbl_sel_dir_meta: lbl_sel_dir_meta.visible = l3_on
	if btn_dir_chip: btn_dir_chip.visible = l3_on

	var pname := str(sel_p.get("name", "?"))
	var sp_raw := str(sel_p.get("species", ""))
	var bg_raw := str(sel_p.get("background", ""))
	var pers_raw := str(sel_p.get("personality", ""))
	var sp_zh := I18n.species_name(sp_raw) if (sp_raw != "" and sp_raw != "<null>") else ""
	var bg_txt := bg_raw if (bg_raw != "" and bg_raw != "<null>") else ""
	var sub_parts: Array[String] = []
	if sp_zh != "": sub_parts.append(sp_zh)
	if bg_txt != "": sub_parts.append(bg_txt)

	# Chrome title bar + rounded portrait
	if sel_alive:
		lbl_sel_name.remove_theme_color_override("font_color")
		lbl_sel_job.remove_theme_color_override("font_color")
		lbl_sel_name.text = (tr_key("ui.s0533") if sel_away else "") + pname
		inspector_panel.set_title(pname + (" · " + sp_zh if sp_zh != "" else ""))
	else:
		lbl_sel_name.text = "✕ " + pname + tr_key("ui.s0551")
		lbl_sel_name.add_theme_color_override("font_color", COL_VERMILION)
		inspector_panel.set_title("✕ " + pname + tr_key("ui.s0551"))
	if lbl_sel_sub:
		lbl_sel_sub.text = " · ".join(sub_parts)
	if insp_portrait:
		var sp_pid := _pawn_sprite_id(int(sel_p.get("id", 0)), sp_raw, int(sel_p.get("char_index", -1)) if sel_p.get("char_index", null) != null else -1)
		var pframes: Dictionary = pawn_frames.get(sp_pid, {})
		var ptex: Texture2D = pframes.get("idle", pawn_textures.get(sp_pid, null))
		insp_portrait.texture = ptex
		insp_portrait.modulate = Color.WHITE if sel_alive else Color(0.55, 0.55, 0.55, 0.85)

	# Status Banner (T-08 color badges + job progress + next + direction chip)
	var jv = sel_p.get("job", null)
	var jraw := "" if (jv == null or str(jv) == "") else str(jv)
	var jt = sel_p.get("job_target", null)
	var is_drafted_now := sel_alive and _is_drafted(sel_p)
	var st_lbl := tr_key("ui.s0096")
	var st_bg := Color(0.84, 0.80, 0.74)
	var st_fg := COL_INK
	if not sel_alive:
		st_lbl = tr_key("ui.s0552"); st_bg = COL_VERMILION; st_fg = COL_PAPER_TEXT
	elif sel_away:
		st_lbl = tr_key("ui.s0062"); st_bg = Color(0.357, 0.498, 0.651); st_fg = COL_PAPER_TEXT
	elif jraw in ["core:attack", "attack"] or is_drafted_now:
		st_lbl = tr_key("ui.s0098") if jraw in ["core:attack", "attack"] else tr_key("ui.s0553")
		st_bg = COL_VERMILION; st_fg = COL_PAPER_TEXT
	elif jraw in ["core:sleep", "core:relax"]:
		st_lbl = tr_key("ui.s0094"); st_bg = Color(0.306, 0.337, 0.471); st_fg = COL_PAPER_TEXT
	elif jraw in ["core:goto", "core:haul", "core:deliver", "core:move_object"]:
		st_lbl = tr_key("ui.s0020"); st_bg = Color(0.357, 0.498, 0.651); st_fg = COL_PAPER_TEXT
	elif jraw != "":
		st_lbl = tr_key("ui.s0554"); st_bg = COL_MOSS; st_fg = COL_PAPER_TEXT
	var new_st_sig := st_lbl + "|" + str(st_bg)
	if insp_status_badge_box and new_st_sig != insp_status_sig:
		insp_status_sig = new_st_sig
		for ch in insp_status_badge_box.get_children():
			ch.queue_free()
		insp_status_badge_box.add_child(_make_badge(st_lbl, st_bg, st_fg))

	if not sel_alive:
		var dt_v = sel_p.get("death_tick", null)
		var dt_suffix := (tr_key("ui.s0555") % int(dt_v)) if dt_v != null else ""
		lbl_sel_job.text = tr_key("ui.s0556") % [_pawn_death_text(sel_p), dt_suffix]
		lbl_sel_job.add_theme_color_override("font_color", COL_VERMILION)
		if bar_job_prog: bar_job_prog.visible = false
	elif sel_away:
		lbl_sel_job.text = tr_key("ui.s0557") % str(sel_p.get("expedition_id", "?"))
		if bar_job_prog: bar_job_prog.visible = false
	else:
		var job_txt := I18n.action_name(jraw)
		if jt is Dictionary and jt.has("x") and jt.has("y") and jraw != "":
			job_txt += " → (%d,%d)" % [int(jt.get("x", 0)), int(jt.get("y", 0))]
		var assign_txt := _assignment_text(sel_p.get("leader_assignment", null))
		if assign_txt != "":
			job_txt += tr_key("ui.s0558") + assign_txt + "）"
		lbl_sel_job.text = job_txt
		if bar_job_prog:
			var has_job := jraw != ""
			bar_job_prog.visible = has_job
			if has_job:
				var ph := int(jt.get("phase", 0)) if jt is Dictionary else 0
				bar_job_prog.max_value = 100.0
				bar_job_prog.value = clampf(68.0 if ph > 0 else 36.0 + 18.0 * (0.5 + 0.5 * sin(elapsed_total * 2.4)), 10.0, 98.0)
				_set_bar_fill(bar_job_prog, st_bg if st_lbl != tr_key("ui.s0096") else COL_MOSS, 3)

	# Next action / queue line
	if lbl_sel_next:
		if not sel_alive:
			lbl_sel_next.text = tr_key("ui.s0559")
		else:
			var jq = sel_p.get("job_queue", [])
			var nxt_txt := tr_key("ui.s0231")
			if jq is Array and not (jq as Array).is_empty():
				var first_q = (jq as Array)[0]
				var qid := str(first_q.get("action_id", first_q)) if first_q is Dictionary else str(first_q)
				if qid not in ["", "<null>"]:
					nxt_txt = I18n.action_name(qid)
			elif sel_p.get("next_action", null) != null:
				var na := str(sel_p.get("next_action", ""))
				if na not in ["", "<null>"]:
					nxt_txt = I18n.action_name(na)
			lbl_sel_next.text = tr_key("ui.s0560") + nxt_txt

	# Direction chip in Status Banner + full detail in Bio tab
	var dir_v = sel_p.get("direction", null)
	if not sel_alive:
		if btn_dir_chip:
			btn_dir_chip.text = tr_key("ui.s0561")
			btn_dir_chip.disabled = true
		lbl_sel_dir.text = tr_key("ui.s0562")
		lbl_sel_dir_meta.text = ""
	elif dir_v is Dictionary:
		var goal_s := str(dir_v.get("goal", ""))
		var rat := I18n.ai_rationale_text(str(dir_v.get("rationale", "")))
		var is_mock := rat == tr_key("ui.s0563") or rat.contains("mock direction") or rat.contains("fallback")
		var src_label := tr_key("ui.s0563") if is_mock else I18n.source_name(str(dir_v.get("source", "")))
		if btn_dir_chip:
			btn_dir_chip.disabled = false
			var short_goal := goal_s if goal_s.length() <= 10 else goal_s.left(9) + "…"
			btn_dir_chip.text = tr_key("ui.s0564") + short_goal
			btn_dir_chip.tooltip_text = goal_s + tr_key("ui.s0565")
		lbl_sel_dir.text = "◎ %s [%s]" % [goal_s, src_label]
		var dm: Array[String] = []
		var eff_v = sel_p.get("direction_effect", null)
		if eff_v is Dictionary:
			var raw_st := str(eff_v.get("status", "none"))
			var st_zh := (tr_key("ui.s0566") if is_mock else tr_key("ui.s0199")) if raw_st == "active" \
				else (tr_key("ui.s0065") if raw_st == "completed" else (tr_key("ui.s0177") if raw_st == "none" else raw_st))
			dm.append(tr_key("ui.hud.direction_status").format({"status": st_zh}))
		if rat != "" and rat != "<null>":
			dm.append(tr_key("ui.hud.direction_rationale").format({"rationale": rat}))
		lbl_sel_dir_meta.text = "\n".join(dm)
	else:
		if btn_dir_chip:
			btn_dir_chip.disabled = false
			btn_dir_chip.text = tr_key("ui.s0011")
			btn_dir_chip.tooltip_text = tr_key("ui.s0567")
		lbl_sel_dir.text = tr_key("ui.hud.direction_none")
		lbl_sel_dir_meta.text = ""

	# Needs & dynamic color gradient (moss -> warm yellow -> vermilion)
	var is_bot := (sp_raw == "Robot" or sp_raw == "Android")
	for nk in need_bars.keys():
		var b: ProgressBar = need_bars[nk]
		var val := clampf(float(sel_p.get(nk, 50.0)), 0.0, 100.0)
		b.value = val
		if need_vals.has(nk):
			var vl: Label = need_vals[nk]
			vl.text = "%d%%" % int(round(val))
			vl.add_theme_color_override("font_color", COL_MOSS if val >= 60.0 else (Color(0.75, 0.50, 0.14) if val >= 30.0 else COL_VERMILION))
		var ncol := COL_MOSS if val >= 60.0 else (Color(0.831, 0.604, 0.227) if val >= 30.0 else COL_VERMILION)
		_set_bar_fill(b, ncol, 4)
	if need_labels.has("hunger"):
		var hl: Label = need_labels["hunger"]
		hl.text = tr_key("ui.s0568") if is_bot else tr_key("ui.hud.need_hunger")
	var can_charge := (sp_raw == "Robot" or sp_raw == "Android" or sp_raw == "Uploaded")
	for ab in action_buttons:
		if ab is Button and ab.tooltip_text == "core:charge":
			ab.visible = can_charge

	# Mood modifiers Thought Log cards (Tab 1)
	if mood_sources_box:
		var ms_v = sel_p.get("mood_sources", [])
		var ms_arr: Array = ms_v if ms_v is Array else []
		var ms_sig := str(selected) + "|"
		for m in ms_arr:
			if m is Dictionary:
				ms_sig += "%s:%d|" % [str(m.get("key", "")), int(round(float(m.get("value", 0.0))))]
		if ms_sig != mood_sources_sig:
			mood_sources_sig = ms_sig
			for ch in mood_sources_box.get_children():
				ch.queue_free()
			if ms_arr.is_empty():
				var ec := _make_insp_card(Color(0.955, 0.930, 0.890), Color(0.84, 0.79, 0.72), 6, 3)
				var el := Label.new()
				el.text = tr_key("ui.s0569")
				el.add_theme_font_size_override("font_size", maxi(13, ui_font_size - 2))
				el.add_theme_color_override("font_color", COL_MUTED)
				ec.add_child(el)
				mood_sources_box.add_child(ec)
			else:
				for m in ms_arr:
					if not (m is Dictionary): continue
					var mk := str(m.get("key", ""))
					var mv := float(m.get("value", 0.0))
					var mcard := _make_insp_card(Color(0.955, 0.930, 0.890), Color(0.84, 0.79, 0.72), 6, 3)
					var mh := HBoxContainer.new()
					mh.add_theme_constant_override("separation", 6)
					mcard.add_child(mh)
					var ml := Label.new()
					ml.text = _mood_source_label(mk)
					ml.size_flags_horizontal = Control.SIZE_EXPAND_FILL
					ml.add_theme_font_size_override("font_size", maxi(13, ui_font_size - 2))
					mh.add_child(ml)
					var mval_l := Label.new()
					mval_l.text = "%+d" % int(round(mv))
					mval_l.add_theme_font_size_override("font_size", maxi(13, ui_font_size - 2))
					mval_l.add_theme_color_override("font_color", COL_MOSS if mv > 0.0 else (COL_VERMILION if mv < 0.0 else COL_MUTED))
					mh.add_child(mval_l)
					mood_sources_box.add_child(mcard)

	_refresh_health_gear(sel_p)

	# Alert badges in Status Banner (right-side urgent vermilion pills)
	if insp_alert_badges_box:
		var alerts: Array[String] = []
		if sel_alive:
			var h_dict: Dictionary = sel_p.get("health", {}) if sel_p.get("health") is Dictionary else {}
			if _pct(h_dict.get("bleeding", null)) > 0.5:
				alerts.append(tr_key("ui.s0570"))
			var cond_list = h_dict.get("conditions", [])
			if cond_list is Array and not (cond_list as Array).is_empty():
				alerts.append(tr_key("ui.s0571"))
			if float(sel_p.get("mood", 50.0)) < 25.0:
				alerts.append(tr_key("ui.s0572"))
			if bool(sel_p.get("needs_rescue", false)):
				alerts.append(tr_key("ui.s0573"))
			if not is_bot and float(sel_p.get("hunger", 100.0)) < 20.0:
				alerts.append(tr_key("ui.s0574"))
		var asig := str(selected) + "|" + ",".join(alerts)
		if asig != insp_alert_sig:
			insp_alert_sig = asig
			for ch in insp_alert_badges_box.get_children():
				ch.queue_free()
			for al in alerts:
				insp_alert_badges_box.add_child(_make_badge(al, COL_VERMILION, COL_PAPER_TEXT))

	# Tab 3: Trait chips (no duplicate occupation/species) + 2x6 Skills ProgressBars
	if bio_chips_flow:
		var tr_v = sel_p.get("traits", [])
		var tr_arr: Array = tr_v if tr_v is Array else []
		var csig := str(selected) + "|" + str(tr_arr)
		if csig != bio_chips_sig:
			bio_chips_sig = csig
			for ch in bio_chips_flow.get_children():
				ch.queue_free()
			for t in tr_arr:
				bio_chips_flow.add_child(_make_badge(I18n.trait_name(str(t)), Color(0.95, 0.91, 0.84), COL_WOOD, Color(0.80, 0.72, 0.60)))
	lbl_sel_meta.text = (tr_key("ui.s0575") + I18n.personality_text(pers_raw)) if (pers_raw != "" and pers_raw != "<null>") else ""

	var sk_v = sel_p.get("skills", {})
	var sk_dict: Dictionary = sk_v if sk_v is Dictionary else {}
	for sk_id in I18n.SKILL_ORDER:
		var info = sk_dict.get(sk_id, null)
		var lv := int(info.get("level", 0)) if info is Dictionary else 0
		var pas := int(info.get("passion", 0)) if info is Dictionary else 0
		var xpp := clampf(float(info.get("xp_progress", 0.0)) * 100.0, 0.0, 100.0) if info is Dictionary else 0.0
		if skill_lvls.has(sk_id):
			(skill_lvls[sk_id] as Label).text = str(lv)
		if skill_passions.has(sk_id):
			(skill_passions[sk_id] as Label).text = "★ " if pas >= 2 else ("☆ " if pas == 1 else "")
		if skill_bars.has(sk_id):
			var sb_sk: ProgressBar = skill_bars[sk_id]
			sb_sk.value = xpp
			_set_bar_fill(sb_sk, COL_VERMILION if pas >= 2 else Color(0.357, 0.498, 0.651), 3)

	if ai_orders_detail_box:
		ai_orders_detail_box.visible = true

	# Recent chat inside collapsible AI section (speaker -> listener, Hu)
	var slog_v = snap.get("social_log", [])
	var c_lines: Array[String] = []
	var slog_names := {}
	for sp in snap.get("pawns", []):
		if sp is Dictionary:
			slog_names[int(sp.get("id", -1))] = str(sp.get("name", "")).split("（")[0]
	if slog_v is Array:
		for entry in slog_v:
			if entry is Dictionary and (int(entry.get("pawn_id", -1)) == selected or int(entry.get("listener_id", -2)) == selected):
				var pfx := str(slog_names.get(int(entry.get("pawn_id", -1)), ""))
				if entry.get("listener_id") != null:
					pfx += " → " + str(slog_names.get(int(entry.get("listener_id", -1)), ""))
				elif str(entry.get("topic", "")) == "topic.player_dialogue":
					pfx += " → " + tr_key("ui.hud.commander")
				c_lines.append(pfx + "：" + str(entry.get("text", "")))
				if c_lines.size() >= 4: break
	# T-WEB-93: relationship toward every other pawn (six dims)
	var rel_lines: Array[String] = []
	var rels_v = sel_p.get("relationships", [])
	if rels_v is Array and not rels_v.is_empty():
		var rels: Array = rels_v.duplicate()
		rels.sort_custom(func(a, b): return float(a.get("affection", 0)) + float(a.get("intimacy", 0)) > float(b.get("affection", 0)) + float(b.get("intimacy", 0)))
		rel_lines.append(tr_key("ui.hud.rel_title"))
		for r in rels:
			if not (r is Dictionary): continue
			var aff := float(r.get("affection", 0)); var tru := float(r.get("trust", 0))
			var fea := float(r.get("fear", 0)); var inti := float(r.get("intimacy", 0)); var deb := float(r.get("debt", 0))
			var lb := "ui.hud.rel_normal"
			if str(r.get("bond", "")) == "married": lb = "ui.hud.rel_married"
			elif str(r.get("bond", "")) == "cohabiting": lb = "ui.hud.rel_cohabiting"
			elif str(r.get("bond", "")) == "dating": lb = "ui.hud.rel_dating"
			elif bool(r.get("grudge", false)): lb = "ui.hud.rel_grudge"
			elif fea >= 30: lb = "ui.hud.rel_fear"
			elif aff >= 50 and inti >= 30: lb = "ui.hud.rel_intimate"
			elif aff >= 30: lb = "ui.hud.rel_friendly"
			elif aff <= -30: lb = "ui.hud.rel_hostile"
			elif aff <= -10: lb = "ui.hud.rel_cold"
			elif tru >= 30: lb = "ui.hud.rel_trust"
			elif deb >= 20: lb = "ui.hud.rel_debt"
			var nm := str(r.get("name", "")).split("（")[0]
			if bool(r.get("is_focus", false)): nm += tr_key("ui.hud.rel_focus")
			if bool(r.get("away", false)): nm += tr_key("ui.hud.rel_away")
			if not bool(r.get("alive", true)): nm += tr_key("ui.hud.rel_dead")
			rel_lines.append(nm + " " + tr_key(lb) + "(" + str(int(round(aff))) + ")") # T-WEB-115 label(affection)
			rel_lines.append(tr_key("ui.hud.rel_dims") % [int(round(aff)), int(round(tru)), int(round(float(r.get("respect", 0)))), int(round(inti)), int(round(fea)), int(round(deb))])
	var social_text := "\n".join(rel_lines)
	if not c_lines.is_empty():
		social_text += ("\n" if social_text != "" else "") + "\n".join(c_lines)
	lbl_social.text = tr_key("ui.hud.social_empty") if social_text == "" else social_text


# ---- Health / gear / draft (core contract, graceful fallback) ----
# pawn.drafted, pawn.health{overall,mobility,consciousness,manipulation,
# bleeding,conditions[{kind,severity,progress,immunity}],medical_policy},
# pawn.gear{clothing,weapon,carrying,carrying_count,load_kg,capacity_kg}.
# Values may arrive as 0..1 or 0..100; _pct normalises. Missing blocks
# render as "—" placeholders instead of errors.
func _fmt_num(v: Variant) -> String:
	if v == null:
		return "—"
	var f := float(v)
	if absf(f - roundf(f)) < 0.001:
		return str(int(roundf(f)))
	var txt := "%.2f" % f
	while txt.ends_with("0"):
		txt = txt.left(txt.length() - 1)
	return txt.trim_suffix(".")

# Markup may arrive as multiplier (1.5), fraction (0.5) or percent (50).
func _markup_text(f: float) -> String:
	if f <= 0.0:
		return tr_key("ui.s0177")
	if f <= 1.0:
		return "+%d%%" % int(round(f * 100.0))
	if f <= 10.0:
		return "×%s（+%d%%）" % [_fmt_num(f), int(round((f - 1.0) * 100.0))]
	return "+%d%%" % int(round(f))

# Bonus may arrive as fraction (0.1) or percent (10).
func _bonus_text(f: float) -> String:
	if f == 0.0:
		return tr_key("ui.s0177")
	if absf(f) <= 1.0:
		return "+%d%%" % int(round(f * 100.0))
	return "+%s%%" % _fmt_num(f)

# pawn.clothing may be a string id, a dict {item/kind/name,quality,...},
# an array of those, or absent (fall back to gear.clothing).
func _clothing_text(p: Dictionary, gear: Dictionary) -> String:
	var v = p.get("clothing", null)
	if v == null or (v is String and str(v) in ["", "<null>"]) \
			or (v is Array and v.is_empty()) \
			or (v is Dictionary and v.is_empty()):
		v = gear.get("clothing", "")
	return _value_name_text(v)

func _value_name_text(v: Variant) -> String:
	if v == null:
		return "—"
	if v is Dictionary:
		var nm := ""
		for k in ["name", "item", "kind", "id", "type"]:
			if str(v.get(k, "")) not in ["", "<null>"]:
				nm = str(v.get(k, ""))
				break
		var out := I18n.item_name(nm) if nm != "" else tr_key("ui.s0027")
		var q = v.get("quality", null)
		if q is String and str(q) not in ["", "<null>"]:
			out += "（%s）" % str(q)
		elif q != null:
			out += tr_key("ui.s0576") % int(round(_pct(q)))
		var cond = v.get("condition", null)
		if cond != null and not (cond is String):
			out += tr_key("ui.s0577") % int(round(_pct(cond)))
		return out
	if v is Array:
		var names: Array[String] = []
		for e in v:
			names.append(_value_name_text(e))
		return "、".join(names) if not names.is_empty() else "—"
	if v is bool:
		return tr_key("ui.s0578") if bool(v) else "—"
	var txt := str(v)
	if txt == "" or txt == "<null>":
		return "—"
	return I18n.item_name(txt)

# "（土壤濕度 62%，已灌溉）" or "" when core provides neither field.
func _zone_moisture_text(cell: Vector2i) -> String:
	var z = zone_info_map.get(cell, {})
	if not (z is Dictionary) or z.is_empty():
		return ""
	var parts: Array[String] = []
	if z.get("moisture", null) != null:
		parts.append(tr_key("ui.s0579") % int(round(_pct(z.get("moisture")))))
	if z.get("irrigated", null) != null:
		parts.append(tr_key("ui.s0580") if bool(z.get("irrigated", false)) else tr_key("ui.s0581"))
	if parts.is_empty():
		return ""
	return "（" + "，".join(parts) + "）"

func _pct(v: Variant) -> float:
	if v == null:
		return -1.0
	var f := float(v)
	if f <= 1.0:
		f *= 100.0
	return clampf(f, 0.0, 100.0)

func _is_drafted(p: Dictionary) -> bool:
	var pid := int(p.get("id", -1))
	if force_drafted and pid == selected:
		return true
	var snap_val := bool(p.get("drafted", false))
	if drafted_override.has(pid):
		if bool(drafted_override[pid]) == snap_val and p.has("drafted"):
			drafted_override.erase(pid)
		else:
			return bool(drafted_override[pid])
	return snap_val

func _toggle_draft(pid: int) -> void:
	var p := _find_pawn(pid)
	if p.is_empty() or not bool(p.get("alive", true)):
		return
	var target := not _is_drafted(p)
	drafted_override[pid] = target
	if not _send_json_line({"type": "draft", "pawn_id": pid,
			"drafted": target}):
		_show_toast(tr_key("ui.s0582"), true)
	else:
		_show_toast(tr_key("ui.s0583") % str(p.get("name", "?")) if target
			else tr_key("ui.s0584") % str(p.get("name", "?")))
	hud_dirty = true
	queue_redraw()

func _refresh_health_gear(sel_p: Dictionary) -> void:
	if not btn_draft:
		return
	var has_pawn := not sel_p.is_empty()
	var is_alive := has_pawn and bool(sel_p.get("alive", true))
	var drafted := _is_drafted(sel_p) if is_alive else false
	btn_draft.disabled = (not is_alive) or (not live_connected)
	btn_draft.text = tr_key("ui.s0585") if drafted else tr_key("ui.s0009")
	if drafted:
		btn_draft.add_theme_color_override("font_color", COL_VERMILION)
	else:
		btn_draft.remove_theme_color_override("font_color")
	lbl_draft_state.text = tr_key("ui.s0586") if drafted else ""
	lbl_draft_state.visible = drafted
	var health: Dictionary = sel_p.get("health", {}) \
		if sel_p.get("health") is Dictionary else {}
	for key in health_bars.keys():
		var bar: ProgressBar = health_bars[key]
		var val_lbl: Label = health_vals[key]
		var pct := _pct(health.get(key, null))
		if pct < 0.0:
			bar.value = 0.0
			val_lbl.text = "—"
		else:
			bar.value = pct
			val_lbl.text = "%d%%" % int(round(pct))
			var fill := COL_MOSS if pct >= 70.0 else \
				(Color(0.85, 0.62, 0.25) if pct >= 40.0 else COL_VERMILION)
			var fg := StyleBoxFlat.new()
			fg.bg_color = fill
			fg.set_corner_radius_all(5)
			bar.add_theme_stylebox_override("fill", fg)
	var bleed := _pct(health.get("bleeding", null))
	if bleed > 0.5:
		lbl_bleeding.visible = true
		lbl_bleeding.text = tr_key("ui.s0587") % int(round(bleed))
		lbl_bleeding.add_theme_color_override("font_color", COL_VERMILION)
	else:
		lbl_bleeding.visible = false
	# Conditions: progress (vermilion) vs immunity (moss) race bars.
	var conds: Array = health.get("conditions", []) \
		if health.get("conditions") is Array else []
	var d_cause := str(sel_p.get("death_cause", health.get("death_cause", "")))
	var d_detail := str(sel_p.get("death_detail", health.get("death_detail", "")))
	var d_tick = sel_p.get("death_tick", health.get("death_tick", null))
	var sig := "%d|%d|%s|%s|%s" % [selected, 1 if is_alive else 0, d_cause, d_detail, str(d_tick)]
	for c in conds:
		if c is Dictionary:
			sig += "|%s:%d:%d:%d" % [str(c.get("kind", "")),
				int(_pct(c.get("severity", 0))),
				int(_pct(c.get("progress", 0))),
				int(_pct(c.get("immunity", 0)))]
	if sig != conditions_sig:
		conditions_sig = sig
		for ch in conditions_box.get_children():
			ch.queue_free()
		if not is_alive and has_pawn:
			var dead_card := _make_insp_card(Color(0.96, 0.89, 0.87, 0.96), COL_VERMILION, 8, 6)
			var dv := VBoxContainer.new()
			dv.add_theme_constant_override("separation", 2)
			dead_card.add_child(dv)
			var dt_txt := (tr_key("ui.s0555") % int(d_tick)) if d_tick != null else ""
			var dlbl := Label.new()
			dlbl.text = tr_key("ui.s0588") % [_pawn_death_text(sel_p), dt_txt]
			dlbl.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
			dlbl.add_theme_font_size_override("font_size", maxi(13, ui_font_size - 1))
			dlbl.add_theme_color_override("font_color", COL_VERMILION)
			dv.add_child(dlbl)
			conditions_box.add_child(dead_card)
		elif conds.is_empty():
			var good_card := _make_insp_card(
				Color(0.89, 0.94, 0.87, 0.96) if not health.is_empty() else Color(0.955, 0.930, 0.890),
				COL_MOSS if not health.is_empty() else Color(0.84, 0.79, 0.72), 8, 3)
			var none_lbl := Label.new()
			none_lbl.text = tr_key("ui.s0589") if not health.is_empty() \
				else tr_key("ui.s0590")
			none_lbl.add_theme_font_size_override("font_size", maxi(13, ui_font_size - 1))
			none_lbl.add_theme_color_override("font_color", Color(0.24, 0.44, 0.24) if not health.is_empty() else COL_MUTED)
			good_card.add_child(none_lbl)
			conditions_box.add_child(good_card)
		for c in conds:
			if not (c is Dictionary):
				continue
			var kind := str(c.get("kind", ""))
			var sev := _pct(c.get("severity", null))
			var treated := c.get("treated_quality", null) != null
			var ccard := _make_insp_card(Color(0.97, 0.92, 0.90), Color(0.84, 0.62, 0.56), 8, 4)
			var cv := VBoxContainer.new()
			cv.add_theme_constant_override("separation", 3)
			ccard.add_child(cv)
			var head := Label.new()
			var c_part := str(c.get("body_part", ""))
			var c_part_txt := (" · " + I18n.body_part_name(c_part)) if (c_part != "" and c_part != "<null>") else ""
			head.text = "%s%s%s%s%s" % [
				I18n.condition_name(kind),
				c_part_txt,
				tr_key("ui.s0591") % int(round(sev)) if sev >= 0.0 else "",
				tr_key("ui.s0592") if treated else tr_key("ui.s0593"),
				tr_key("ui.s0594") if bool(health.get(
					"needs_bed_rest", false)) else ""]
			head.add_theme_font_size_override("font_size", maxi(13, ui_font_size - 1))
			head.add_theme_color_override("font_color", COL_VERMILION)
			cv.add_child(head)
			for race in [[tr_key("ui.s0595"), _pct(c.get("progress", null)), COL_VERMILION],
					[tr_key("ui.s0596"), _pct(c.get("immunity", null)), COL_MOSS]]:
				var rrow := HBoxContainer.new()
				rrow.add_theme_constant_override("separation", 6)
				var rl := Label.new()
				rl.text = race[0]
				rl.add_theme_font_size_override("font_size", maxi(13, ui_font_size - 2))
				rrow.add_child(rl)
				var rb := _make_bar(race[2])
				rb.custom_minimum_size = Vector2(0, 8)
				rb.size_flags_horizontal = Control.SIZE_EXPAND_FILL
				rb.value = maxf(0.0, float(race[1]))
				rrow.add_child(rb)
				var rv := Label.new()
				rv.text = "%d%%" % int(round(float(race[1]))) \
					if float(race[1]) >= 0.0 else "—"
				rv.add_theme_font_size_override("font_size", maxi(13, ui_font_size - 2))
				rrow.add_child(rv)
				cv.add_child(rrow)
			conditions_box.add_child(ccard)
	# Medical policy dropdown (programmatic select emits no signal).
	var policy := str(medical_override.get(selected,
		health.get("medical_policy", "herbal")))
	var pidx := MEDICAL_POLICIES.find(policy)
	var want_idx := pidx if pidx >= 0 else 1
	if opt_medical.selected != want_idx:
		opt_medical.select(want_idx)
	opt_medical.disabled = not has_pawn or not is_alive
	# Gear Cards (clothing, weapon, carrying + icons).
	var gear: Dictionary = sel_p.get("gear", {}) \
		if sel_p.get("gear") is Dictionary else {}
	var carry_raw := str(gear.get("carrying", ""))
	var carry_n := int(gear.get("carrying_count", 0))
	var has_carry := carry_raw != "" and carry_raw != "<null>" and carry_n > 0
	var needs_rescue := is_alive and bool(sel_p.get("needs_rescue", false))
	if rescue_row:
		rescue_row.visible = needs_rescue
		btn_rescue.disabled = not needs_rescue or not live_connected
		lbl_rescue.text = tr_key("ui.s0597")
	if lbl_gear_clothing:
		lbl_gear_clothing.text = _clothing_text(sel_p, gear) if has_pawn else "—"
	if icon_gear_clothing:
		var cloth_id := ""
		var cv_raw = sel_p.get("clothing", gear.get("clothing", null))
		if cv_raw is String:
			cloth_id = cv_raw
		elif cv_raw is Dictionary:
			cloth_id = str(cv_raw.get("item", cv_raw.get("id", cv_raw.get("kind", ""))))
		icon_gear_clothing.texture = item_textures.get(cloth_id, null)
		icon_gear_clothing.visible = icon_gear_clothing.texture != null
	if lbl_gear_weapon:
		lbl_gear_weapon.text = _weapon_detail_text(sel_p) if has_pawn else "—"
	if icon_gear_weapon:
		var cur_wid := _weapon_id_of(sel_p.get("weapon", null))
		if cur_wid == "":
			cur_wid = _weapon_id_of(gear.get("weapon", null))
		icon_gear_weapon.texture = item_textures.get(cur_wid, null)
		icon_gear_weapon.visible = icon_gear_weapon.texture != null
	if lbl_gear_carry:
		lbl_gear_carry.text = ("%s ×%d" % [I18n.item_name(carry_raw), carry_n]) if has_carry else tr_key("ui.s0177")
	if icon_gear_carry:
		icon_gear_carry.texture = item_textures.get(carry_raw, null) if has_carry else null
		icon_gear_carry.visible = icon_gear_carry.texture != null
	var load_kg := float(gear.get("load_kg", -1.0))
	var cap_kg := float(gear.get("capacity_kg", -1.0))
	if load_kg >= 0.0 and cap_kg > 0.0:
		bar_load.max_value = cap_kg
		bar_load.value = load_kg
		lbl_load.text = tr_key("ui.s0598") % [load_kg, cap_kg]
		lbl_load.add_theme_color_override("font_color",
			COL_VERMILION if load_kg > cap_kg else COL_INK)
		_set_bar_fill(bar_load, COL_VERMILION if load_kg > cap_kg else Color(0.831, 0.604, 0.227), 4)
	else:
		bar_load.max_value = 1.0
		bar_load.value = 0.0
		lbl_load.text = tr_key("ui.s0026")
		lbl_load.remove_theme_color_override("font_color")
	_refresh_prosthetics(sel_p)
	_refresh_weapon_box(sel_p)

# Installed prosthetics + install buttons (stock-gated). Command:
# {"type":"pawn","op":"install_prosthetic","pawn_id":id,"item":item}
func _refresh_prosthetics(sel_p: Dictionary) -> void:
	if not lbl_prosthetics or not prosthetics_box:
		return
	var installed := _prosthetics_list(sel_p)
	var stock: Dictionary = snap.get("stock", {}) \
		if snap.get("stock") is Dictionary else {}
	var away := bool(sel_p.get("away", false))
	var sig := "%d|%s|%s|%d|%d|%d|%s" % [selected, ",".join(installed),
		str(away), int(stock.get("prosthetic_arm", 0)),
		int(stock.get("prosthetic_leg", 0)),
		int(stock.get("neural_implant", 0)), str(live_connected)]
	if sig == prosthetics_sig:
		return
	prosthetics_sig = sig
	for ch in prosthetics_box.get_children():
		ch.queue_free()
	if sel_p.is_empty():
		lbl_prosthetics.text = tr_key("ui.s0030")
		return
	var names: Array[String] = []
	for it in installed:
		names.append(I18n.item_name(it))
	lbl_prosthetics.text = tr_key("ui.s0599") % \
		("、".join(names) if not names.is_empty() else tr_key("ui.s0177"))
	var any_stock := false
	for item in ["prosthetic_arm", "prosthetic_leg", "neural_implant"]:
		if int(stock.get(item, 0)) > 0:
			any_stock = true
			break
	if not any_stock:
		return
	for item in ["prosthetic_arm", "prosthetic_leg", "neural_implant"]:
		var have := int(stock.get(item, 0))
		if installed.has(item) or have <= 0:
			continue
		var b := Button.new()
		b.text = tr_key("ui.s0600") % [I18n.item_name(item), have]
		b.size_flags_horizontal = Control.SIZE_SHRINK_BEGIN
		b.focus_mode = Control.FOCUS_NONE
		b.disabled = away or not live_connected
		b.tooltip_text = tr_key("ui.s0601") if away else tr_key("ui.s0602")
		var cap_item: String = item
		var cap_pid := int(sel_p.get("id", selected))
		b.pressed.connect(func() -> void:
			if not _send_json_line({"type": "pawn",
					"op": "install_prosthetic", "pawn_id": cap_pid,
					"item": cap_item}):
				_show_toast(tr_key("ui.s0603"), true)
			else:
				_show_toast(tr_key("ui.s0604") % I18n.item_name(cap_item))
			prosthetics_sig = ""
			hud_dirty = true)
		prosthetics_box.add_child(b)


# Weapon equip buttons (combat contract). Candidates: known weapon
# ids in stock, plus snap.weapons / snap.available_weapons /
# pawn.available_weapons entries (string or {id/item,count,...}).
# Command: {"type":"combat","op":"equip","pawn_id":id,"weapon":wid}
func _refresh_weapon_box(sel_p: Dictionary) -> void:
	if not weapon_box:
		return
	var stock: Dictionary = snap.get("stock", {}) \
		if snap.get("stock") is Dictionary else {}
	var gear: Dictionary = sel_p.get("gear", {}) \
		if sel_p.get("gear") is Dictionary else {}
	var current := _weapon_id_of(sel_p.get("weapon", null))
	if current == "":
		current = _weapon_id_of(gear.get("weapon", null))
	var candidates: Dictionary = {}  # wid -> count (-1 unknown)
	for wid in I18n.WEAPON_IDS:
		var have := int(stock.get(wid, 0))
		if have > 0:
			candidates[wid] = have
	for src in [snap.get("weapons", null),
			snap.get("available_weapons", null),
			sel_p.get("available_weapons", null)]:
		if src is Array:
			for entry in src:
				var wid2 := _weapon_id_of(entry)
				if wid2 == "":
					continue
				var cnt := -1
				if entry is Dictionary \
						and entry.get("count", null) != null:
					cnt = int(entry.get("count", 0))
				elif stock.has(wid2):
					cnt = int(stock.get(wid2, 0))
				if not candidates.has(wid2):
					candidates[wid2] = cnt
	var away := bool(sel_p.get("away", false))
	var combat_sig := _pawn_combat(sel_p)
	var sig := "%d|%s|%s|%s|%s|%s|%s|%s" % [selected, current, str(away),
		str(live_connected), str(candidates),
		str(combat_sig.get("ammo")), str(combat_sig.get("quiver")),
		str(combat_sig.get("cover"))]
	if sig == weapon_sig:
		return
	weapon_sig = sig
	for ch in weapon_box.get_children():
		ch.queue_free()
	if sel_p.is_empty():
		return
	var btn_flow := HFlowContainer.new()
	btn_flow.add_theme_constant_override("h_separation", 4)
	btn_flow.add_theme_constant_override("v_separation", 4)
	weapon_box.add_child(btn_flow)
	if current == "bow":
		var rb := Button.new()
		rb.text = tr_key("ui.s0605")
		rb.size_flags_horizontal = Control.SIZE_SHRINK_BEGIN
		rb.focus_mode = Control.FOCUS_NONE
		rb.disabled = away or not live_connected
		var cap_rpid := int(sel_p.get("id", selected))
		rb.pressed.connect(func() -> void:
			if not _send_json_line({"type": "combat", "op": "reload",
					"pawn_id": cap_rpid}):
				_show_toast(tr_key("ui.s0606"), true)
			else:
				_show_toast(tr_key("ui.s0607"))
			weapon_sig = ""
			hud_dirty = true)
		btn_flow.add_child(rb)
	if current != "":
		var ub := Button.new()
		ub.text = tr_key("ui.s0608") % I18n.weapon_name(current)
		ub.size_flags_horizontal = Control.SIZE_SHRINK_BEGIN
		ub.focus_mode = Control.FOCUS_NONE
		ub.disabled = away or not live_connected
		var cap_cur := current
		var cap_pid2 := int(sel_p.get("id", selected))
		ub.pressed.connect(func() -> void:
			if not _send_json_line({"type": "combat", "op": "unequip",
					"pawn_id": cap_pid2, "weapon": cap_cur,
					"item": cap_cur}):
				_show_toast(tr_key("ui.s0609"), true)
			else:
				_show_toast(tr_key("ui.s0610") % I18n.weapon_name(cap_cur))
			weapon_sig = ""
			hud_dirty = true)
		btn_flow.add_child(ub)
	var wids: Array = candidates.keys()
	wids.sort()
	if wids.is_empty() and current == "":
		var none_lbl := Label.new()
		none_lbl.text = tr_key("ui.s0611")
		none_lbl.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
		none_lbl.add_theme_color_override("font_color", COL_MUTED)
		weapon_box.add_child(none_lbl)
	for wid_v in wids:
		var wid := str(wid_v)
		if wid == current:
			continue
		var have := int(candidates[wid_v])
		var b := Button.new()
		b.text = tr_key("ui.s0612") % [I18n.weapon_name(wid), ("(%d)" % have) if have >= 0 else ""]
		b.size_flags_horizontal = Control.SIZE_SHRINK_BEGIN
		b.focus_mode = Control.FOCUS_NONE
		b.disabled = away or not live_connected or have == 0
		b.tooltip_text = tr_key("ui.s0613") if away else tr_key("ui.s0614")
		var cap_wid := wid
		var cap_pid := int(sel_p.get("id", selected))
		b.pressed.connect(func() -> void:
			if not _send_json_line({"type": "combat", "op": "equip",
					"pawn_id": cap_pid, "weapon": cap_wid,
					"item": cap_wid}):
				_show_toast(tr_key("ui.s0615"), true)
			else:
				_show_toast(tr_key("ui.s0616") % I18n.weapon_name(cap_wid))
			weapon_sig = ""
			hud_dirty = true)
		btn_flow.add_child(b)

# WaterTank (kind 13) level from snapshot: stored_item /
# stored_amount (litres) / tank_capacity / tank_level_pct.
# Older cores may only send stored_count (and no capacity):
# amount falls back to it and pct stays -1 (unknown, no bar).
# An empty tank sends no stored_* fields but keeps
# tank_capacity, so it reads as 0 / capacity (0%).
func _tank_level(obj: Dictionary) -> Dictionary:
	var item := str(obj.get("stored_item", ""))
	if item == "<null>":
		item = ""
	var capacity := maxf(0.0, float(obj.get("tank_capacity", 0.0)))
	var amount := 0.0
	if obj.get("stored_amount", null) != null:
		amount = maxf(0.0, float(obj["stored_amount"]))
	elif obj.get("stored_count", null) != null:
		amount = maxf(0.0, float(obj["stored_count"]))
	var pct := -1.0
	if obj.get("tank_level_pct", null) != null:
		pct = clampf(float(obj["tank_level_pct"]), 0.0, 100.0)
	elif capacity > 0.0:
		pct = clampf(amount / capacity * 100.0, 0.0, 100.0)
	return {"item": item, "amount": amount,
		"capacity": capacity, "pct": pct}

func _tank_color(item: String) -> Color:
	match item:
		"clean_water":
			return Color(0.22, 0.52, 0.84)
		"raw_water":
			return Color(0.42, 0.58, 0.44)
		_:
			return Color(0.80, 0.58, 0.24)

# Thin level strip along the tile's bottom edge (2D map):
# readable at a glance without covering the tank sprite.
func _draw_tank_level_bar(canvas: Node2D, r: Rect2, obj: Dictionary) -> void:
	var tl := _tank_level(obj)
	var pct := float(tl["pct"])
	if pct < 0.0:
		return
	var bw := TILE * 0.72
	var bh := maxf(3.0, TILE * 0.11)
	var bx := r.position.x + (TILE - bw) * 0.5
	var by := r.position.y + TILE * 0.97 - bh
	canvas.draw_rect(Rect2(bx, by, bw, bh), Color(0.10, 0.09, 0.07, 0.72))
	if pct > 0.0:
		canvas.draw_rect(Rect2(bx, by, bw * pct / 100.0, bh),
			_tank_color(str(tl["item"])))
	canvas.draw_rect(Rect2(bx, by, bw, bh),
		Color(0.95, 0.92, 0.85, 0.55), false, 1.0)

func _refresh_cell_inspector() -> void:
	for ch in cell_actions_box.get_children():
		ch.queue_free()
	if cell_btns_flow:
		for ch in cell_btns_flow.get_children():
			ch.queue_free()
	var add_cbtn := func(txt: String, on_press: Callable, is_dis: bool = false) -> void:
		var b := Button.new()
		b.text = txt
		b.focus_mode = Control.FOCUS_NONE
		b.size_flags_horizontal = Control.SIZE_SHRINK_BEGIN
		b.disabled = is_dis
		b.pressed.connect(on_press)
		if cell_btns_flow:
			cell_btns_flow.add_child(b)
		else:
			cell_actions_box.add_child(b)
	if selected_animal_id >= 0:
		var a := _find_animal(selected_animal_id)
		if not a.is_empty():
			var aid := int(a.get("id", -1))
			var sp := str(a.get("species", ""))
			var tamed := bool(a.get("tamed", false))
			var hunt_des := bool(a.get("hunt_designated", false))
			var tame_des := bool(a.get("tame_designated", false))
			var slaughter_des := bool(a.get("slaughter_designated", false))
			lbl_cell_title.text = "%s #%d（%s）" % [I18n.animal_name(sp), aid, tr_key("ui.s0548") if tamed else tr_key("ui.s0058")]
			var alines: Array[String] = [
				tr_key("ui.s0617") % [int(a.get("x", 0)), int(a.get("y", 0))],
				tr_key("ui.s0618") % int(round(float(a.get("health", 100.0)))),
				tr_key("ui.s0619") % int(round(float(a.get("hunger", 100.0)))),
			]
			if tamed:
				var owner = a.get("owner_id", null)
				var owner_nm := str(_find_pawn(int(owner)).get("name", "#%d" % int(owner))) if owner != null else tr_key("ui.s0177")
				alines.append(tr_key("ui.s0620") % [tr_key("ui.s0170") if bool(a.get("pet", false)) else tr_key("ui.s0171"), owner_nm])
				if str(a.get("product", "")) != "":
					alines.append(tr_key("ui.s0621") % I18n.item_name(str(a.get("product", ""))))
			else:
				alines.append(tr_key("ui.s0622") % int(round(float(a.get("tame_progress", 0.0)) * 100.0)))
			var yparts: Array[String] = []
			if a.get("meat_yield", null) != null: yparts.append(tr_key("ui.s0623") + _fmt_num(a.get("meat_yield")))
			if a.get("leather_yield", null) != null: yparts.append(tr_key("ui.s0624") + _fmt_num(a.get("leather_yield")))
			if not yparts.is_empty():
				alines.append(tr_key("ui.s0625") + "、".join(yparts))
			var tags: Array[String] = []
			if hunt_des: tags.append(tr_key("ui.s0626"))
			if tame_des: tags.append(tr_key("ui.s0627"))
			if slaughter_des: tags.append(tr_key("ui.s0173"))
			if not tags.is_empty():
				alines.append(tr_key("ui.s0628") + " ".join(tags))
			lbl_cell_body.text = "\n".join(alines)
			var mk_abtn := func(txt: String, op: String, msg: String) -> void:
				add_cbtn.call(txt, func() -> void: _cmd_animal(aid, op, msg), not live_connected)
			if tamed:
				if slaughter_des:
					mk_abtn.call(tr_key("ui.s0174"), "cancel_slaughter", tr_key("ui.s0629"))
				else:
					mk_abtn.call(tr_key("ui.s0175"), "designate_slaughter", tr_key("ui.s0630") % [I18n.animal_name(sp), aid])
				mk_abtn.call(tr_key("ui.s0176"), "release", tr_key("ui.s0631") % [I18n.animal_name(sp), aid])
			else:
				if hunt_des:
					mk_abtn.call(tr_key("ui.s0632"), "cancel_hunt", tr_key("ui.s0633"))
				else:
					mk_abtn.call(tr_key("ui.s0634"), "designate_hunt", tr_key("ui.s0635") % [I18n.animal_name(sp), aid])
				if tame_des:
					mk_abtn.call(tr_key("ui.s0182"), "cancel_tame", tr_key("ui.s0636"))
				else:
					mk_abtn.call(tr_key("ui.s0637"), "designate_tame", tr_key("ui.s0638") % [I18n.animal_name(sp), aid])
			if cell_inspector_panel:
				cell_inspector_panel.set_title("%s (%d, %d)" % [I18n.animal_name(sp), int(a.get("x", 0)), int(a.get("y", 0))])
			_position_cell_popover()
			return
	var w := int(snap.get("w", 0))
	var h := int(snap.get("h", 0))
	if inspect_cell.x < 0 or inspect_cell.y < 0 or inspect_cell.x >= w or inspect_cell.y >= h:
		lbl_cell_title.text = tr_key("ui.hud.tile_info_title")
		lbl_cell_body.text = ""
		return
	var idx := inspect_cell.y * w + inspect_cell.x
	var terrain_arr = snap.get("terrain", [])
	var tcode := int(terrain_arr[idx]) if (terrain_arr is Array and idx < terrain_arr.size()) else 0
	var lines: Array[String] = []
	var title_txt := I18n.terrain_name(tcode)

	if bp_map.has(inspect_cell):
		var bp: Dictionary = bp_map[inspect_cell]
		var st := str(bp.get("structure", ""))
		var is_move_bp := bp.get("move_from", null) is Array
		var bp_needs_chk = bp.get("needs", {})
		var is_deploy_bag := (not is_move_bp and bp_needs_chk is Dictionary and (bp_needs_chk as Dictionary).has("sleeping_bag"))
		if is_move_bp:
			title_txt = tr_key("ui.s0639") + I18n.structure_name(st)
		elif is_deploy_bag:
			title_txt = tr_key("ui.s0640")
		else:
			title_txt = tr_key("ui.s0641") + I18n.structure_name(st)
		var tot := float(bp.get("work_total", 1))
		var left := float(bp.get("work_left", tot))
		var pct := int(round(clampf(1.0 - left / maxf(1.0, tot), 0.0, 1.0) * 100.0))
		var bp_card := _make_insp_card(Color(0.937, 0.902, 0.847), Color(0.835, 0.784, 0.710), 8, 6)
		var bp_v := VBoxContainer.new()
		bp_v.add_theme_constant_override("separation", 4)
		bp_card.add_child(bp_v)
		var bp_hdr := HBoxContainer.new()
		bp_v.add_child(bp_hdr)
		var bp_pl := Label.new()
		bp_pl.text = tr_key("ui.s0642")
		bp_pl.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		bp_pl.add_theme_font_size_override("font_size", maxi(13, ui_font_size - 2))
		bp_hdr.add_child(bp_pl)
		var bp_pv := Label.new()
		bp_pv.text = "%d%%" % pct
		bp_pv.add_theme_font_size_override("font_size", maxi(13, ui_font_size - 2))
		bp_hdr.add_child(bp_pv)
		var bp_bar := _make_bar(COL_MOSS if pct >= 100 else Color(0.357, 0.498, 0.651))
		bp_bar.max_value = 100.0
		bp_bar.value = float(pct)
		bp_bar.custom_minimum_size = Vector2(0, 7)
		bp_v.add_child(bp_bar)
		var bp_needs = bp.get("needs", {})
		var bp_deliv = bp.get("delivered", {})
		if bp_needs is Dictionary and not (bp_needs as Dictionary).is_empty():
			var nks: Array = (bp_needs as Dictionary).keys()
			nks.sort()
			for nk in nks:
				var nid := str(nk)
				var need_n := int(bp_needs[nk])
				var del_n := int(bp_deliv.get(nid, 0)) if bp_deliv is Dictionary else 0
				if nid == "wire_metal" and bp_deliv is Dictionary:
					# T-CORE-21 copper/iron/scrap alternatives
					del_n = int(bp_deliv.get("scrap_metal", 0)) + int(bp_deliv.get("copper_ore", 0)) + int(bp_deliv.get("iron_ore", 0))
				var mrow := HBoxContainer.new()
				mrow.add_theme_constant_override("separation", 4)
				if item_textures.has(nid):
					var mit := TextureRect.new()
					mit.texture = item_textures[nid]
					mit.custom_minimum_size = Vector2(16, 16)
					mit.expand_mode = TextureRect.EXPAND_IGNORE_SIZE
					mit.stretch_mode = TextureRect.STRETCH_KEEP_ASPECT_CENTERED
					mrow.add_child(mit)
				var ml := Label.new()
				ml.text = "%s %d/%d" % [I18n.item_name(nid), del_n, need_n]
				ml.add_theme_font_size_override("font_size", maxi(13, ui_font_size - 2))
				ml.custom_minimum_size = Vector2(84, 0)
				mrow.add_child(ml)
				var mbar := _make_bar(COL_MOSS if del_n >= need_n else Color(0.831, 0.604, 0.227))
				mbar.max_value = float(maxi(need_n, 1))
				mbar.value = float(mini(del_n, maxi(need_n, 1)))
				mbar.size_flags_horizontal = Control.SIZE_EXPAND_FILL
				mbar.custom_minimum_size = Vector2(0, 6)
				mrow.add_child(mbar)
				bp_v.add_child(mrow)
		var bp_wires = snap.get("wires", [])
		if bp_wires is Array:
			for bw in bp_wires:
				if bw is Dictionary and int(bw.get("x", -999)) == inspect_cell.x and int(bw.get("y", -999)) == inspect_cell.y:
					var bpw := bool(bw.get("powered", true))
					var bnet := int(bw.get("network_id", 0)) + 1
					bp_v.add_child(_make_badge(tr_key("ui.s0643") % [bnet, tr_key("ui.s0083") if bpw else tr_key("ui.s0084")], COL_MOSS if bpw else COL_VERMILION, COL_PAPER_TEXT))
					break
		cell_actions_box.add_child(bp_card)
		var b_cancel := Button.new()
		b_cancel.text = tr_key("ui.s0644") if is_move_bp else tr_key("ui.s0645")
		b_cancel.focus_mode = Control.FOCUS_NONE
		var cx := inspect_cell.x; var cy := inspect_cell.y
		b_cancel.pressed.connect(func() -> void:
			if is_move_bp:
				_send_json_line({"type": "cancel_move_object", "x": cx, "y": cy})
			else:
				_send_json_line({"type": "cancel_blueprint", "x": cx, "y": cy})
		)
		cell_actions_box.add_child(b_cancel)

	# T-WEB-64: caravan selectable (merchant+pack animal visual
	# bounds) with trade entry, like web popup.
	var trade_v = snap.get("trade", {})
	var caravan_v = trade_v.get("caravan", null) if trade_v is Dictionary else null
	if caravan_v is Dictionary:
		var cvx := int(caravan_v.get("x", -999))
		var cvy := int(caravan_v.get("y", -999))
		if inspect_cell.x >= cvx - 1 and inspect_cell.x <= cvx + 1 \
				and inspect_cell.y >= cvy - 1 and inspect_cell.y <= cvy:
			title_txt = str(caravan_v.get("name", "商隊"))
			var cstate := str(caravan_v.get("state", "trading"))
			lines.append({"arriving": "前往營地中", "trading": "停留交易中",
				"leaving": "離開中"}.get(cstate, cstate))
			if cstate == "trading":
				var b_trade := Button.new()
				b_trade.text = "交易"
				b_trade.focus_mode = Control.FOCUS_NONE
				b_trade.pressed.connect(func() -> void: _open_systems("trade"))
				cell_actions_box.add_child(b_trade)

	if obj_map.has(inspect_cell):
		var o: Dictionary = obj_map[inspect_cell]
		var ok := int(o.get("kind", 0))
		title_txt = _tree_name(o) if ok == 1 else I18n.object_name(ok)
		if ok == 1:
			if int(o.get("footprint", 1)) >= 2:
				lines.append(tr_key("ui.s0646"))
			elif str(o.get("species", "")) == "bamboo":
				lines.append(tr_key("ui.s0647"))
			else:
				lines.append(tr_key("ui.s0648"))
		var mat := str(o.get("material", ""))
		if mat != "" and mat != "<null>":
			lines.append(tr_key("ui.s0649") % I18n.material_name(mat))
		var dur = o.get("durability", null)
		var mdur = o.get("max_durability", null)
		var is_natural := (ok == 1 or ok == 17)
		if not is_natural and dur != null and mdur != null:
			lines.append(tr_key("ui.s0650") % [int(dur), int(mdur)])
		var qty = o.get("quantity", null)
		if qty != null and (is_natural or int(qty) > 1):
			lines.append((tr_key("ui.s0651") if is_natural else tr_key("ui.s0652")) % int(qty))
		if ok == 31:
			lines.append(tr_key("ui.defense.cover") % int(round(float(o.get("cover", 0.55)) * 100.0)))
		elif ok == 32:
			lines.append(tr_key("ui.defense.trap_armed") if bool(o.get("armed", false)) else tr_key("ui.defense.trap_reset") % int(o.get("rearm_in", 0)))
		elif ok == 33:
			lines.append(tr_key("ui.defense.turret") % [tr_key("ui.defense.unpowered") if o.get("powered", true) == false else tr_key("ui.defense.powered"), int(o.get("ammo", 0)), int(o.get("ammo_capacity", 40)), int(o.get("turret_range", 14))])
		if ok == 25:
			var sst := _sprinkler_state(o)
			var sstate := tr_key("ui.s0653") if bool(sst["active"]) else \
				(tr_key("ui.s0654") if bool(sst["broken"]) else \
				(tr_key("ui.s0655") if not bool(sst["powered"]) else tr_key("ui.s0096")))
			lines.append(tr_key("ui.s0656") % sstate)
			lines.append(tr_key("ui.s0657") % (tr_key("ui.s0658") if bool(sst["broken"]) else tr_key("ui.s0659")))
			lines.append(tr_key("ui.s0660") % _fmt_num(sst["radius"]))
		elif o.get("broken", null) != null and bool(o.get("broken", false)):
			lines.append(tr_key("ui.s0661"))
		if POWER_OBJ_KINDS.has(ok):
			var net_txt := _object_network_text(o)
			if net_txt != "":
				lines.append(net_txt)
		var regrow = o.get("regrow_in", null)
		if regrow != null and int(regrow) > 0:
			lines.append(tr_key("ui.s0662") % int(regrow))
		var cx := inspect_cell.x; var cy := inspect_cell.y
		if ok == 3 or ok == 19:
			# Bed / sleeping bag assignment (core assign_bed):
			# snapshot bed_owner is the owning pawn id, absent
			# when unassigned. Clear must name the owner pawn.
			var owner_v = o.get("bed_owner", null)
			var owner_id := int(owner_v) if owner_v != null else -1
			var owner_p := _find_pawn(owner_id) if owner_id >= 0 else {}
			var owner_name := str(owner_p.get("name",
				"#%d" % owner_id)) if owner_id >= 0 \
				else tr_key("ui.bed.unassigned")
			lines.append(tr_key("ui.bed.owner", {"name": owner_name}))
			var sel_p := _find_pawn(selected) if selected >= 0 else {}
			var sel_ok := not sel_p.is_empty() \
				and bool(sel_p.get("alive", true))
			if not sel_ok:
				lines.append(tr_key("ui.bed.select_pawn_hint"))
			var cap_pid := selected
			var cap_sel_name := str(sel_p.get("name", ""))
			add_cbtn.call(tr_key("ui.bed.assign_selected"), func() -> void:
				if _send_json_line({"type": "assign", "op": "bed",
						"pawn_id": cap_pid, "x": cx, "y": cy}):
					_show_toast(tr_key("ui.bed.assigned_toast",
						{"name": cap_sel_name})),
				not sel_ok or not live_connected or cap_pid == owner_id)
			var cap_owner := owner_id
			add_cbtn.call(tr_key("ui.bed.clear"), func() -> void:
				if _send_json_line({"type": "assign", "op": "bed",
						"pawn_id": cap_owner, "x": cx, "y": cy,
						"clear": true}):
					_show_toast(tr_key("ui.bed.cleared_toast")),
				owner_id < 0 or not live_connected)
		if ok == 13:
			var tl := _tank_level(o)
			var tl_item := str(tl["item"])
			lines.append(tr_key("ui.tank.contents", {"item":
				I18n.item_name(tl_item) if tl_item != "" \
				else tr_key("ui.tank.empty")}))
			if float(tl["capacity"]) > 0.0:
				var tl_card := _make_insp_card(
					Color(0.937, 0.902, 0.847),
					Color(0.835, 0.784, 0.710), 8, 6)
				var tl_v := VBoxContainer.new()
				tl_v.add_theme_constant_override("separation", 4)
				tl_card.add_child(tl_v)
				var tl_hdr := HBoxContainer.new()
				tl_v.add_child(tl_hdr)
				var tl_lbl := Label.new()
				tl_lbl.text = tr_key("ui.tank.level", {
					"amount": _fmt_num(tl["amount"]),
					"capacity": _fmt_num(tl["capacity"])})
				tl_lbl.size_flags_horizontal = Control.SIZE_EXPAND_FILL
				tl_lbl.add_theme_font_size_override("font_size",
					maxi(13, ui_font_size - 2))
				tl_hdr.add_child(tl_lbl)
				var tl_pct := Label.new()
				tl_pct.text = "%d%%" % int(round(float(tl["pct"])))
				tl_pct.add_theme_font_size_override("font_size",
					maxi(13, ui_font_size - 2))
				tl_hdr.add_child(tl_pct)
				var tl_bar := _make_bar(_tank_color(tl_item))
				tl_bar.max_value = 100.0
				tl_bar.value = float(tl["pct"])
				tl_bar.custom_minimum_size = Vector2(0, 7)
				tl_v.add_child(tl_bar)
				cell_actions_box.add_child(tl_card)
			else:
				# Fallback: no capacity in snapshot, count only.
				lines.append(tr_key("ui.tank.level_count",
					{"count": _fmt_num(tl["amount"])}))
		if ok == 1:
			add_cbtn.call(tr_key("ui.s0663"), func() -> void: _send_json_line({"type": "designate", "kind": "chop", "x": cx, "y": cy}))
		elif ok == 17:
			if int(o.get("quantity", 0)) > 0:
				add_cbtn.call(tr_key("ui.s0664"), func() -> void: _send_json_line({"type": "designate", "kind": "gather", "x": cx, "y": cy}))
			else:
				lines.append(tr_key("ui.s0665"))
		elif ok == 18:
			add_cbtn.call(tr_key("ui.s0666"), func() -> void: _send_json_line({"type": "designate", "kind": "fetch_water", "x": cx, "y": cy}))
		elif ok == 6 or ok == 14:
			add_cbtn.call(tr_key("ui.s0667"), func() -> void: _toggle_modal(research_win))
		if MOVABLE_OBJ_KINDS.has(ok):
			if _has_pending_move_for(inspect_cell):
				add_cbtn.call(tr_key("ui.s0644"), func() -> void:
					_send_json_line({"type": "cancel_move_object", "x": cx, "y": cy})
					_show_toast(tr_key("ui.s0668") % I18n.object_name(ok)))
			else:
				add_cbtn.call(tr_key("ui.s0669"), func() -> void:
					tool_move_from = Vector2i(cx, cy)
					tool_move_name = I18n.object_name(ok)
					_enter_tool_mode("move", "", "", ""))
		if ok == 19:
			add_cbtn.call(tr_key("ui.s0670"), func() -> void:
				_send_json_line({"type": "pack_sleeping_bag", "x": cx, "y": cy})
				_show_toast(tr_key("ui.s0671")))

	var wires_v = snap.get("wires", [])
	if wires_v is Array:
		for wv in wires_v:
			if wv is Dictionary and int(wv.get("x", -999)) == inspect_cell.x and int(wv.get("y", -999)) == inspect_cell.y:
				var wire_nid_str := str(int(wv.get("network_id", 0)) + 1) if wv.get("network_id", null) != null else "—"
				var wire_pw_str := tr_key("ui.s0084") if not bool(wv.get("powered", true)) else tr_key("ui.s0083")
				if not obj_map.has(inspect_cell):
					title_txt = tr_key("ui.s0672")
					lines.append(tr_key("ui.s0673") % [wire_nid_str, wire_pw_str])
				elif not POWER_OBJ_KINDS.has(int((obj_map[inspect_cell] as Dictionary).get("kind", 0))):
					lines.append(tr_key("ui.s0674") % [wire_nid_str, wire_pw_str])
				break
	if zone_map.has(inspect_cell):
		var zk := int(zone_map[inspect_cell])
		lines.append(tr_key("ui.s0675") % I18n.zone_name(zk))
		var moist_text := _zone_moisture_text(inspect_cell)
		if moist_text != "":
			lines.append(tr_key("ui.s0676") + moist_text)
		elif zk == 7:
			lines.append(tr_key("ui.s0677"))
		if zk == 5:
			var stock: Dictionary = snap.get("stock", {}) if snap.get("stock") is Dictionary else {}
			var sparts: Array[String] = []
			for k in SURVIVAL_KEYS:
				sparts.append("%s×%d" % [I18n.item_name(k), _stock_val(stock, k)])
			lines.append(tr_key("ui.s0678") + " ".join(sparts))
		var z_cx := inspect_cell.x; var z_cy := inspect_cell.y
		if zk == 5 or zk == 9:
			var zinfo: Dictionary = zone_info_map.get(inspect_cell, {})
			var cur_prio := int(zinfo.get("priority", 1))
			var prio_labels := [tr_key("stockpile.priority.0"), tr_key("stockpile.priority.1"), tr_key("stockpile.priority.2"), tr_key("stockpile.priority.3")]
			for pi in range(4):
				var cap_pi := pi
				add_cbtn.call(("● " if cur_prio == pi else "") + tr_key("stockpile.priority") + "：" + prio_labels[pi], func() -> void:
					_send_json_line({"type": "stockpile_settings", "x": z_cx, "y": z_cy, "priority": cap_pi}))
			var allowed_arr: Array = zinfo.get("allowed", []) if zinfo.get("allowed", []) is Array else []
			for cat in ["food", "materials", "textiles", "medicine", "other"]:
				var cap_cat: String = cat
				var on := allowed_arr.is_empty() or allowed_arr.has(cat)
				add_cbtn.call(("● " if on else "○ ") + tr_key("stockpile.cat." + cat), func() -> void:
					var all_cats := ["food", "materials", "textiles", "medicine", "other"]
					var cur: Array = allowed_arr.duplicate() if not allowed_arr.is_empty() else all_cats.duplicate()
					if cur.has(cap_cat):
						cur.erase(cap_cat)
					else:
						cur.append(cap_cat)
					_send_json_line({"type": "stockpile_settings", "x": z_cx, "y": z_cy, "allowed": [] if cur.size() == all_cats.size() else cur}))
		if zk == 7:
			var crop_defs_v = snap.get("crop_defs", [])
			if crop_defs_v is Array:
				for cd in crop_defs_v:
					if cd is Dictionary:
						var cap_crop := str(cd.get("id", "potato"))
						add_cbtn.call(cap_crop, func() -> void:
							_set_crop_connected(z_cx, z_cy, cap_crop))
		add_cbtn.call(tr_key("ui.s0679"), func() -> void: _send_json_line({"type": "delete_zone", "x": z_cx, "y": z_cy}))
	if zone_overlay_map.has(inspect_cell):
		for okind in zone_overlay_map[inspect_cell]:
			lines.append(I18n.zone_name(int(okind)))
		var o_cx := inspect_cell.x; var o_cy := inspect_cell.y
		add_cbtn.call(tr_key("area.shrink"), func() -> void:
			_send_json_line({"type": "shrink_area", "x": o_cx, "y": o_cy, "x2": o_cx, "y2": o_cy}))

	# Resource nodes at cell
	var res_arr = snap.get("resources", [])
	if res_arr is Array:
		for rv in res_arr:
			if not (rv is Dictionary): continue
			if int(floor(float(rv.get("x", -999)))) == inspect_cell.x and int(floor(float(rv.get("y", -999)))) == inspect_cell.y:
				var rkind := str(rv.get("kind", "scrap"))
				if not obj_map.has(inspect_cell) and not bp_map.has(inspect_cell):
					title_txt = I18n.item_name(rkind)
				lines.append(tr_key("ui.s0544") % [I18n.item_name(rkind), int(rv.get("quantity", 0))])
				var rx_i := inspect_cell.x; var ry_i := inspect_cell.y
				add_cbtn.call(tr_key("ui.s0680"), func() -> void: _send_json_line({"type": "designate", "kind": "mine", "x": rx_i, "y": ry_i}))

	# Ground items at cell
	var items_arr = snap.get("items", [])
	if items_arr is Array:
		var cell_items: Array[String] = []
		var has_packed_bag := false
		for itv in items_arr:
			if not (itv is Dictionary): continue
			if int(itv.get("x", -999)) == inspect_cell.x and int(itv.get("y", -999)) == inspect_cell.y:
				var iname_c := str(itv.get("item", ""))
				if iname_c == "sleeping_bag":
					has_packed_bag = true
				cell_items.append("%s ×%d" % [I18n.item_name(iname_c), int(itv.get("count", 1))])
		if not cell_items.is_empty():
			if not obj_map.has(inspect_cell) and not bp_map.has(inspect_cell) and title_txt == I18n.terrain_name(tcode):
				title_txt = tr_key("ui.s0681")
			lines.append(tr_key("ui.s0545") + "、".join(cell_items))
			if has_packed_bag:
				add_cbtn.call(tr_key("ui.s0682"), func() -> void: _enter_tool_mode("deploy_sleeping_bag", "", "", ""))
			if not (zone_map.has(inspect_cell) and int(zone_map[inspect_cell]) == 5):
				var hx_i := inspect_cell.x; var hy_i := inspect_cell.y
				add_cbtn.call(tr_key("ui.s0683"), func() -> void: _send_json_line({"type": "designate", "kind": "haul", "x": hx_i, "y": hy_i}))

	# Crops at cell
	var crops_arr = snap.get("crops", [])
	if crops_arr is Array:
		for cv in crops_arr:
			if not (cv is Dictionary): continue
			if int(cv.get("x", -999)) == inspect_cell.x and int(cv.get("y", -999)) == inspect_cell.y:
				var cname := str(cv.get("crop", ""))
				var gpct := int(round(float(cv.get("growth", 0.0)) * 100.0))
				lines.append(tr_key("ui.s0684") % [I18n.item_name(cname), gpct])
				break

	if tcode == 5 or tcode == 6:
		var b_fw_cx := inspect_cell.x; var b_fw_cy := inspect_cell.y
		add_cbtn.call(tr_key("ui.s0666"), func() -> void: _send_json_line({"type": "designate", "kind": "fetch_water", "x": b_fw_cx, "y": b_fw_cy}))

	if (not obj_map.has(inspect_cell) and not bp_map.has(inspect_cell)) or lines.is_empty():
		lines.push_front(tr_key("ui.s0685") % I18n.terrain_name(tcode))

	cell_inspector_panel.set_title("%s (%d, %d)" % [title_txt, inspect_cell.x, inspect_cell.y])
	lbl_cell_title.text = title_txt
	lbl_cell_body.text = "\n".join(lines)
	_position_cell_popover()

# ---- World Drawing ----
func _tile_hash(x: int, y: int) -> float:
	var n := ((x * 73856093) ^ (y * 19349663)) & 0xffff
	return float(n) / 65535.0

func _draw_ellipse_shadow(center: Vector2, rx: float, alpha: float = 0.32) -> void:
	_draw_ellipse_shadow_on(self, center, rx, alpha)

func _draw_ellipse_shadow_on(canvas: Node2D, center: Vector2, rx: float, alpha: float = 0.32) -> void:
	var pts := PackedVector2Array()
	for i in range(20):
		var a := TAU * float(i) / 20.0
		pts.append(center + Vector2(cos(a) * rx, sin(a) * rx * 0.35))
	canvas.draw_colored_polygon(pts, Color(0.10, 0.08, 0.05, alpha))

func _draw_resource(res_node: Dictionary) -> void:
	_draw_resource_on(self, res_node, true)

# T-WEB-94: ore IS the rock (RimWorld reference: a mineable ore
# tile is a natural wall tile, same rock texture, ore colour
# flecked through the stone, vein = cluster of tiles). No centred
# pocket medallion, no socket shadow, no outline, no glint.
# Flecks keyed by global coords so the pattern continues across
# neighbouring ore tiles; same-kind neighbours bridged at edges.
func _draw_ore_vein_on(canvas: Node2D, res_node: Dictionary) -> void:
	var rxi := int(floor(float(res_node.get("x", 0.0))))
	var ryi := int(floor(float(res_node.get("y", 0.0))))
	var kind := str(res_node.get("kind", "stone"))
	var cfg: Array = ORE_VEIN_COLORS.get(kind, ORE_VEIN_COLORS["stone"])
	var frac := 1.0
	var max_dur := float(res_node.get("max_durability", 0.0))
	if max_dur > 0.0 and res_node.has("durability"):
		frac = clampf(float(res_node.get("durability", max_dur)) / max_dur, 0.25, 1.0)
	for gy in range(4):
		for gx in range(4):
			var h := _tile_hash(rxi * 4 + gx, ryi * 4 + gy)
			if h > 0.18 + 0.78 * frac:
				continue
			var fx: float = float(rxi) + (float(gx) + 0.12 + _tile_hash(rxi * 4 + gx + 101, ryi * 4 + gy) * 0.76) / 4.0
			var fy: float = float(ryi) + (float(gy) + 0.12 + _tile_hash(rxi * 4 + gx, ryi * 4 + gy + 103) * 0.76) / 4.0
			var r := TILE * (0.065 + _tile_hash(rxi * 4 + gx + 107, ryi * 4 + gy) * 0.09)
			var rot := _tile_hash(rxi * 4 + gx, ryi * 4 + gy + 109) * PI
			var pts := PackedVector2Array()
			for j in range(6):
				var a := rot + float(j) / 6.0 * TAU
				var rr := r * (0.7 + _tile_hash(rxi * 4 + gx + j * 13, ryi * 4 + gy) * 0.55)
				pts.append(Vector2(fx * TILE + cos(a) * rr, fy * TILE + sin(a) * rr * 0.8))
			var col: Color = cfg[1] if h < 0.16 else cfg[0]
			col.a = 0.92
			canvas.draw_colored_polygon(pts, col)

func _draw_resource_on(canvas: Node2D, res_node: Dictionary, draw_glint: bool = true) -> void:
	var rxi := int(floor(float(res_node.get("x", 0.0))))
	var ryi := int(floor(float(res_node.get("y", 0.0))))
	var kind := str(res_node.get("kind", "scrap"))
	var col: Color = RESOURCE_COLORS.get(kind, Color(0.6, 0.6, 0.6))
	var c := Vector2(float(rxi) + 0.5, float(ryi) + 0.5) * TILE
	# T-WEB-94: ore in rock terrain (code 8) is the rock itself:
	# flecked texture only, no sprite/shadow/label/glint.
	if ORE_VEIN_COLORS.has(kind):
		var terr: Array = snap.get("terrain", [])
		var tw := int(snap.get("w", 0))
		if tw > 0 and _terrain_at(terr, tw, int(snap.get("h", 0)), rxi, ryi, 0) == 8:
			_draw_ore_vein_on(canvas, res_node)
			return
	_draw_ellipse_shadow_on(canvas, c + Vector2(0, TILE * 0.34), TILE * 0.44, 0.30)
	if res_textures.has(kind):
		var rtex: Texture2D = res_textures[kind]
		var rw := TILE * 1.45
		var rh_tex := rw * float(rtex.get_height()) / maxf(1.0, float(rtex.get_width()))
		canvas.draw_texture_rect(rtex, Rect2(c.x - rw * 0.5, c.y - rh_tex + TILE * 0.35, rw, rh_tex), false)
	else:
		var rh := _tile_hash(rxi, ryi)
		var rock := Color(0.52, 0.50, 0.48)
		var rock_d := rock.darkened(0.30)
		var rock_l := rock.lightened(0.18)
		for b in [[-0.30, 0.16, 0.30], [0.28, 0.20, 0.26], [0.0, -0.08, 0.42]]:
			var bc := c + Vector2(float(b[0]) * TILE, float(b[1]) * TILE)
			var br := float(b[2]) * TILE
			var pts := PackedVector2Array()
			for i in range(7):
				var a := TAU * float(i) / 7.0 + rh * 0.8
				var rr := br * (0.78 + 0.30 * _tile_hash(
					rxi * 7 + i, ryi * 7 + i))
				pts.append(bc + Vector2(cos(a) * rr, sin(a) * rr * 0.82))
			canvas.draw_colored_polygon(pts, rock)
			canvas.draw_polyline(pts + PackedVector2Array([pts[0]]), rock_d, 1.6)
			canvas.draw_line(bc + Vector2(-br * 0.4, -br * 0.35),
				bc + Vector2(br * 0.15, -br * 0.55), rock_l, 2.2)
		for i in range(4):
			var nh := _tile_hash(rxi + i * 13, ryi + i * 29)
			var np := c + Vector2((nh - 0.5) * TILE * 0.85,
				(fmod(nh * 5.0, 1.0) - 0.62) * TILE * 0.55)
			canvas.draw_circle(np, TILE * 0.085, col)
			canvas.draw_circle(np + Vector2(-1.2, -1.2), TILE * 0.035,
				Color(1, 1, 1, 0.75))
	if draw_glint:
		_draw_resource_glint(res_node)
	var fs := clampi(content_font_size - 3, 9, 22)
	canvas.draw_string_outline(ui_font, c + Vector2(-14, TILE * 0.58), I18n.item_name(kind), HORIZONTAL_ALIGNMENT_LEFT, -1, fs, 4, Color(0.16, 0.13, 0.10, 0.85))
	canvas.draw_string(ui_font, c + Vector2(-14, TILE * 0.58), I18n.item_name(kind), HORIZONTAL_ALIGNMENT_LEFT, -1, fs, COL_PAPER_TEXT)

func _draw_resource_glint(res_node: Dictionary) -> void:
	var rxi := int(floor(float(res_node.get("x", 0.0))))
	var ryi := int(floor(float(res_node.get("y", 0.0))))
	var kind := str(res_node.get("kind", "scrap"))
	var c := Vector2(float(rxi) + 0.5, float(ryi) + 0.5) * TILE
	var glint_cfg: Array = RESOURCE_GLINT.get(kind, [Color.WHITE, 0.4])
	for i in range(3):
		var h := _tile_hash(rxi + i * 31, ryi + i * 17)
		var ph := fmod(elapsed_total / 2.8 + h, 1.0)
		var env := pow(maxf(0.0, sin(ph * PI)), 6.0)
		var alpha := env * float(glint_cfg[1])
		if alpha < 0.03:
			continue
		var gc := c + Vector2((h - 0.5) * TILE * 0.7,
			-TILE * (0.15 + fmod(h * 7.0, 1.0) * 0.45))
		var r := TILE * (0.10 + 0.16 * env)
		var q := r * 0.45
		var gcol: Color = glint_cfg[0]
		gcol.a = alpha
		var lw := maxf(1.0, TILE * 0.045)
		draw_line(gc + Vector2(-r, 0), gc + Vector2(r, 0), gcol, lw, true)
		draw_line(gc + Vector2(0, -r), gc + Vector2(0, r), gcol, lw, true)
		draw_line(gc + Vector2(-q, -q), gc + Vector2(q, q), gcol, lw, true)
		draw_line(gc + Vector2(-q, q), gc + Vector2(q, -q), gcol, lw, true)
		draw_circle(gc, maxf(1.0, TILE * 0.035),
			Color(1, 1, 1, minf(1.0, alpha * 1.1)))

func _pawn_sprite_id(pid: int, sp: String, char_index: int = -1) -> int:
	# T-UI-10: the selected character's own sprite set wins; pawn ids
	# are just spawn order after selection, so id-based faces are
	# wrong for anyone picked out of pool order. Missing char_index
	# (old snapshots/saves) falls back to the legacy id mapping.
	if char_index >= 0 and pawn_frames.has(char_index) \
			and not (pawn_frames[char_index] as Dictionary).is_empty():
		return char_index
	if pawn_frames.has(pid) and not (pawn_frames[pid] as Dictionary).is_empty():
		return pid
	var pool: Array[int] = [0, 1, 3, 4, 6]
	if sp == "Robot":
		pool = [2, 7]
	elif sp == "Uploaded":
		pool = [5]
	var pick: int = pool[absi(pid) % pool.size()]
	if pawn_frames.has(pick) and not (pawn_frames[pick] as Dictionary).is_empty():
		return pick
	return absi(pid) % 8

func _pawn_carrying_item(p: Dictionary) -> String:
	var jt = p.get("job_target", null)
	if jt is Dictionary:
		var jcarry = jt.get("carrying", null)
		if jcarry is Dictionary and int(jcarry.get("count", 1)) > 0:
			var jid := str(jcarry.get("item", ""))
			if jid != "" and jid != "<null>":
				return jid
	var gv = p.get("gear", null)
	if gv is Dictionary and int(gv.get("carrying_count", 0)) > 0:
		var gc = gv.get("carrying", null)
		if gc != null:
			var gid := str(gc)
			if gid != "" and gid != "<null>":
				return gid
	return ""

func _draw_pawn(p: Dictionary) -> void:
	var pid := int(p.get("id", -1))
	var alive := bool(p.get("alive", true))
	var away := bool(p.get("away", false))  # on expedition: ghost + 遠
	var c := _pawn_world_pos(p)
	var sp := str(p.get("species", "Human"))
	var pcol: Color = SPECIES_COLORS.get(sp, Color(0.95, 0.85, 0.60)) if alive else Color(0.45, 0.45, 0.45)
	_draw_ellipse_shadow(c + Vector2(0, 11), 12.0, 0.10 if away else 0.34)
	if _is_drafted(p) and alive:
		# Drafted ring (spec 8.2): vermilion outer + warm-gold inner
		# ellipse at the feet, gentle pulse.
		var pulse := 0.75 + 0.25 * sin(elapsed_total * 3.2)
		for ring in [[16.0, Color(COL_VERMILION, 0.9 * pulse), 2.6],
				[12.5, Color(0.92, 0.72, 0.32, 0.85 * pulse), 1.8]]:
			var pts := PackedVector2Array()
			for i in range(28):
				var a := TAU * float(i) / 28.0
				pts.append(c + Vector2(cos(a) * float(ring[0]),
					11.0 + sin(a) * float(ring[0]) * 0.36))
			pts.append(pts[0])
			draw_polyline(pts, ring[1], float(ring[2]), true)
	if pid == selected:
		draw_arc(c + Vector2(0, 2), 15.0, 0.0, TAU, 24, COL_VERMILION, 2.5)
	elif alive and not away:
		var dt_2d := _sample_daynight_tint(_visual_hour())
		var dk_2d := clampf(1.0 - (0.2126 * dt_2d.r + 0.7152 * dt_2d.g + 0.0722 * dt_2d.b), 0.0, 1.0)
		if dk_2d > 0.20 and not _is_drafted(p):
			var nr_a := clampf(dk_2d * 0.36, 0.0, 0.26)
			var npts := PackedVector2Array()
			for i in range(20):
				var na := TAU * float(i) / 20.0
				npts.append(c + Vector2(cos(na) * 11.5, 11.0 + sin(na) * 11.5 * 0.36))
			npts.append(npts[0])
			draw_polyline(npts, Color(0.84, 0.90, 0.98, nr_a), 1.4, true)
	var jv_pre = p.get("job", null)
	var job_pre := "" if (jv_pre == null or str(jv_pre) == "") else str(jv_pre)
	var moving_pre := c.distance_to(Vector2(float(p.get("x", 0)) + 0.5,
		float(p.get("y", 0)) + 0.5) * TILE) > 1.0
	var frame_name := _pawn_frame_name(p, job_pre, moving_pre) if alive else "downed"
	var sp_pid := _pawn_sprite_id(pid, sp, int(p.get("char_index", -1)) if p.get("char_index", null) != null else -1)
	var frames: Dictionary = pawn_frames.get(sp_pid, {})
	var tex: Texture2D = frames.get(frame_name, null)
	if tex == null and FRAME_FALLBACK.has(frame_name):
		tex = frames.get(FRAME_FALLBACK[frame_name], null)
	if tex == null:
		tex = frames.get("idle", pawn_textures.get(sp_pid, null))
	if _draw_appearance_layers(p, c, frame_name, away, alive):
		pass
	elif tex:
		# Real character sprite, original aspect, 1.5 tiles tall, feet at
		# the tile base. Breathing is a LOCAL motion only (Hu 2026-12-29:
		# 呼吸不應該變形): the upper slice (head/shoulders) shifts by at
		# most ~1px while the lower body stays put -- no scale/squash,
		# no whole-body bobbing or floating.
		var h_px := TILE * 1.5
		var w_px := h_px * float(tex.get_width()) / float(maxi(tex.get_height(), 1))
		var facing := float(pawn_facing.get(pid, 1.0))
		var jv0 = p.get("job", null)
		var job_raw := "" if (jv0 == null or str(jv0) == "") else str(jv0)
		var moving := c.distance_to(Vector2(float(p.get("x", 0)) + 0.5,
			float(p.get("y", 0)) + 0.5) * TILE) > 1.0
		var idle := job_raw == "" or job_raw.contains("relax") \
			or job_raw.contains("social")
		var breath := 0.0
		if idle and alive and not moving and frame_name in ["idle", "blink", "happy", "talk", "tired", "sad", "angry"]:
			# 2.5-3.5s period, per-pawn phase.
			var period := 2.5 + float(abs(pid) % 5) * 0.25
			breath = (sin(elapsed_total * TAU / period
				+ float(pid) * 1.7) * 0.5 + 0.5) * 1.1
		var modulate_col := Color(1, 1, 1, 0.32) if away else \
			(Color.WHITE if alive else Color(0.55, 0.55, 0.55, 0.9))
		if frame_name in ["sleep", "downed"]:
			# Lying sprite is already vertical head-north/feet-south
			# (uniform spec 2026-12-31): draw flat, NO rotation,
			# exact aspect fitted into the bed / tile rect.
			var cell := Vector2i(int(p.get("x", 0)), int(p.get("y", 0)))
			var obj_v = obj_map.get(cell, null)
			var bag := obj_v is Dictionary and int(obj_v.get("kind", 0)) == 19
			var ar := float(tex.get_width()) / float(maxi(tex.get_height(), 1))
			# T-WEB-65: lie IN the drawn bag/bed rect, head on pillow
			var max_len := TILE * (1.5 if bag else 1.45)
			var max_wid := TILE * 0.85
			var len_px := minf(max_len, max_wid / ar)
			var wid_px := len_px * ar
			var bed_h := TILE * (1.6 if bag else 1.65) # T-WEB-115 bag ~1.5T pawn
			var bed_top := (float(cell.y) + 0.97) * TILE - bed_h
			var center := c if frame_name == "downed" else Vector2(
				(float(cell.x) + 0.5) * TILE,
				bed_top + TILE * 0.10 + len_px * 0.5)
			draw_texture_rect(tex, Rect2(center - Vector2(wid_px, len_px) * 0.5,
				Vector2(wid_px, len_px)), false, modulate_col)
			if frame_name == "sleep":
				# blanket/flap over lower body, bag-width, tucked
				var bl_w := TILE * (1.11 if bag else 1.08)
				var bl_y := center.y - len_px * 0.5 + len_px * 0.52
				var bl_bot := bed_top + bed_h - TILE * 0.03
				var bl_col := Color(0.50, 0.45, 0.30) if bag else Color(0.36, 0.49, 0.60)
				var bl := PackedVector2Array([
					Vector2(center.x - bl_w * 0.5, bl_y + TILE * 0.08),
					Vector2(center.x, bl_y - TILE * 0.06),
					Vector2(center.x + bl_w * 0.5, bl_y + TILE * 0.08),
					Vector2(center.x + bl_w * 0.46, bl_bot),
					Vector2(center.x - bl_w * 0.46, bl_bot)])
				draw_colored_polygon(bl, bl_col)
				draw_line(Vector2(center.x - bl_w * 0.5, bl_y + TILE * 0.08),
					Vector2(center.x + bl_w * 0.5, bl_y + TILE * 0.08),
					Color(1, 1, 1, 0.22), maxf(1.5, TILE * 0.05))
		else:
			var base_y := c.y + TILE * 0.42
			var split := 0.46  # upper slice fraction (head + shoulders)
			var src_w := float(tex.get_width())
			var src_h := float(tex.get_height())
			# Lower body: static.
			var lower_src := Rect2(0, src_h * split, src_w, src_h * (1.0 - split))
			var lower_dst := Rect2(c.x - w_px * 0.5, base_y - h_px * (1.0 - split),
				w_px, h_px * (1.0 - split))
			# Upper slice overlaps the seam by 3 source px and rises <=1.1px.
			var upper_src := Rect2(0, 0, src_w, src_h * split + 3.0)
			var upper_h := h_px * split + 1.0
			var upper_dst := Rect2(c.x - w_px * 0.5,
				base_y - h_px - breath, w_px, upper_h)
			if facing < 0.0:
				# Flip by negative-width destination rects (aspect preserved).
				lower_dst = Rect2(lower_dst.end.x, lower_dst.position.y,
					-lower_dst.size.x, lower_dst.size.y)
				upper_dst = Rect2(upper_dst.end.x, upper_dst.position.y,
					-upper_dst.size.x, upper_dst.size.y)
			draw_texture_rect_region(tex, lower_dst, lower_src, modulate_col)
			draw_texture_rect_region(tex, upper_dst, upper_src, modulate_col)
	else:
		draw_circle(c, 8.5, Color(pcol, 0.32) if away else pcol)
		draw_arc(c, 8.5, 0.0, TAU, 18, Color(0.23, 0.20, 0.16, 0.4 if away else 1.0), 1.5)
	if alive and not away and not frame_name in ["sleep", "downed"]:
		var carry_id := _pawn_carrying_item(p)
		if carry_id != "" and item_textures.has(carry_id):
			var ctex: Texture2D = item_textures[carry_id]
			var facing_c := float(pawn_facing.get(pid, 1.0))
			var carry_pos := c + Vector2(facing_c * 9.0, 2.0)
			draw_texture_rect(ctex, Rect2(carry_pos - Vector2(9.0, 9.0), Vector2(18.0, 18.0)), false, Color.WHITE)
	if alive:
		var jv = p.get("job", null)
		var jicon := tr_key("ui.s0686") if away else I18n.action_icon("" if (jv == null or str(jv) == "") else str(jv))
		draw_string(ui_font, c + Vector2(10, -14), jicon, HORIZONTAL_ALIGNMENT_LEFT, -1, 11, Color.WHITE)
	else:
		draw_string(ui_font, c + Vector2(10, -14), "✕", HORIZONTAL_ALIGNMENT_LEFT, -1, 12, COL_VERMILION)
	var nm := str(p.get("name", "?"))
	var nm_w := ui_font.get_string_size(nm, HORIZONTAL_ALIGNMENT_LEFT, -1, content_font_size).x
	var nm_pos := Vector2(c.x - nm_w * 0.5, c.y - TILE * 1.5 + 8.0)
	var nm_col := Color(0.75, 0.70, 0.66, 0.85) if not alive else (Color(COL_PAPER_TEXT, 0.55) if away else COL_PAPER_TEXT)
	draw_string_outline(ui_font, nm_pos, nm, HORIZONTAL_ALIGNMENT_LEFT, -1, content_font_size, 4, Color(0.16, 0.13, 0.10, 0.85))
	draw_string(ui_font, nm_pos, nm, HORIZONTAL_ALIGNMENT_LEFT, -1, content_font_size, nm_col)
	if alive:
		var mood := clampf(float(p.get("mood", 50.0)) / 100.0, 0.0, 1.0)
		var bar_col := COL_MOSS if mood >= 0.55 else (Color(0.85, 0.62, 0.25) if mood >= 0.3 else COL_VERMILION)
		draw_rect(Rect2(c.x - 10, c.y + 14, 20, 3), Color(0.18, 0.16, 0.14, 0.8))
		draw_rect(Rect2(c.x - 10, c.y + 14, 20 * mood, 3), bar_col)


# ---- Terrain organic blending (autotile equivalent, spec 2.1) ----
# A true TileMapLayer + TerrainSet needs a hand-authored tileset atlas;
# this client draws terrain procedurally from the snapshot, so blending
# is done equivalently in immediate mode:
#   pass 1  base fill shaded by continuous value noise (no per-tile
#           checkerboard), road tiles get an inset rounded shape over a
#           dirt underlay so road edges are organic too;
#   pass 2  soft colour blobs spilling across tile borders;
#   pass 3  wavy-edged neighbour-colour strips on every differing edge
#           (two alpha layers = gradient), corner fans on diagonal-only
#           differences, shoreline foam + wet-sand strips, road arms
#           joining road neighbours (rounded caps);
#   pass 4  decor speckles / plank seams / animated water ripples.
func _vnoise(fx: float, fy: float) -> float:
	# Bilinear value noise over the tile-hash lattice: continuous across
	# tiles, so large areas shade as drifts, not squares.
	var ix := int(floor(fx))
	var iy := int(floor(fy))
	var tx := fx - float(ix)
	var ty := fy - float(iy)
	tx = tx * tx * (3.0 - 2.0 * tx)
	ty = ty * ty * (3.0 - 2.0 * ty)
	var a := _tile_hash(ix, iy)
	var b := _tile_hash(ix + 1, iy)
	var c := _tile_hash(ix, iy + 1)
	var d := _tile_hash(ix + 1, iy + 1)
	return lerpf(lerpf(a, b, tx), lerpf(c, d, tx), ty)

func _terrain_at(terrain: Array, w: int, h: int, x: int, y: int,
		fallback: int) -> int:
	if x < 0 or y < 0 or x >= w or y >= h:
		return fallback
	var idx := y * w + x
	if idx >= terrain.size():
		return fallback
	return int(terrain[idx])

func _is_water(code: int) -> bool:
	return code == 5 or code == 6

# Wavy strip polygon inside tile (x,y) along edge dir (0=N,1=S,2=W,3=E),
# reaching `depth` px inward with hash-varied depth along the edge.
func _edge_strip(x: int, y: int, dir: int, depth: float) -> PackedVector2Array:
	var o := Vector2(x, y) * TILE
	var pts := PackedVector2Array()
	var inner: Array[Vector2] = []
	for i in range(5):
		var t := float(i) / 4.0
		var hv := _tile_hash(x * 7 + dir * 131 + i * 17, y * 11 + dir * 57)
		var d := depth * (0.55 + hv * 0.9)
		# Taper at the corners so perpendicular strips meet softly.
		if i == 0 or i == 4:
			d *= 0.45
		match dir:
			0: inner.append(o + Vector2(t * TILE, d))
			1: inner.append(o + Vector2(t * TILE, TILE - d))
			2: inner.append(o + Vector2(d, t * TILE))
			3: inner.append(o + Vector2(TILE - d, t * TILE))
	match dir:
		0: pts.append(o); pts.append(o + Vector2(TILE, 0))
		1: pts.append(o + Vector2(0, TILE)); pts.append(o + Vector2(TILE, TILE))
		2: pts.append(o); pts.append(o + Vector2(0, TILE))
		3: pts.append(o + Vector2(TILE, 0)); pts.append(o + Vector2(TILE, TILE))
	inner.reverse()
	for v in inner:
		pts.append(v)
	return pts

# Quarter fan at a tile corner (cx,cy in 0..1) for diagonal blending.
func _corner_fan(x: int, y: int, cx: int, cy: int,
		radius: float) -> PackedVector2Array:
	var corner := Vector2(x + cx, y + cy) * TILE
	var pts := PackedVector2Array([corner])
	# Sweep from the vertical edge direction to the horizontal one,
	# always through the tile interior quadrant.
	var a_vert := PI * 0.5 if cy == 0 else -PI * 0.5
	var a_horiz := 0.0 if cx == 0 else (PI if cy == 0 else -PI)
	for i in range(5):
		var t := float(i) / 4.0
		var ang := lerpf(a_vert, a_horiz, t)
		var hv := _tile_hash(x * 13 + cx * 71 + i * 19, y * 17 + cy * 37)
		pts.append(corner + Vector2(cos(ang), sin(ang)) * radius * (0.7 + hv * 0.6))
	return pts

# T-WEB-111 full dual-grid terrain contact transitions (Hu
# decision 2027-01-02; same mechanism/table as web stampDualGrid
# and the 2.5D shader): render grid offset half a tile, each
# dual cell's corners are logic-tile centres, terrain shapes are
# the 16 dual-grid masks generated once from a corner kernel at
# feather/mid/body/inner thresholds, stamped per terrain layer
# in priority order. Replaces per-terrain edge strips.
var _dual_shapes_cache: Array = []
var _dual_shapes_water_cache: Array = []  # T-WEB-112 water shape set
func _dual_kernel(mask: int, u: float, v: float) -> float:
	var f := 0.0
	var cs := [[0.0, 0.0, 1], [1.0, 0.0, 2], [0.0, 1.0, 4], [1.0, 1.0, 8]]
	for c in cs:
		if mask & int(c[2]) == 0:
			continue
		var dx := u - float(c[0])
		var dy := v - float(c[1])
		var d2 := dx * dx + dy * dy
		if d2 < 0.81:
			var t := 1.0 - d2 / 0.81
			f += t * t
	return f
# T-WEB-112 shape-table extension: water codes 5/6 use the
# narrower feather set [0.28, 0.42, 0.5, 0.68] (feather hugs
# the shoreline, inner/deep colour earlier); land keeps
# [0.16, 0.32, 0.5, 0.78]. Both polygonised once, cached.
func _dual_shapes(water: bool = false) -> Array:
	if water and not _dual_shapes_water_cache.is_empty():
		return _dual_shapes_water_cache
	if not water and not _dual_shapes_cache.is_empty():
		return _dual_shapes_cache
	var ths := [0.28, 0.42, 0.5, 0.68] if water else [0.16, 0.32, 0.5, 0.78]
	var built: Array = []
	var sub := 6
	for mask in range(16):
		var by_th: Array = []
		for _i in range(ths.size()):
			by_th.append([])
		if mask == 15:
			for i in range(ths.size()):
				by_th[i].append(PackedVector2Array(
					[Vector2.ZERO, Vector2.RIGHT, Vector2.ONE, Vector2.DOWN]))
		elif mask != 0:
			for sy in range(sub):
				for sx in range(sub):
					var x0 := -0.25 + float(sx) * (1.5 / sub)
					var y0 := -0.25 + float(sy) * (1.5 / sub)
					var x1 := -0.25 + float(sx + 1) * (1.5 / sub)
					var y1 := -0.25 + float(sy + 1) * (1.5 / sub)
					var quad := [[x0, y0], [x1, y0], [x1, y1], [x0, y1]]
					var vals: Array = []
					var vmax := 0.0
					for q in quad:
						var fv := _dual_kernel(mask, q[0], q[1])
						vals.append(fv)
						vmax = maxf(vmax, fv)
					for ti in range(ths.size()):
						var th := float(ths[ti])
						if vmax < th:
							continue
						var pts := PackedVector2Array()
						for i in range(4):
							var a: Array = quad[i]
							var b: Array = quad[(i + 1) % 4]
							var va := float(vals[i])
							var vb := float(vals[(i + 1) % 4])
							if va >= th:
								pts.append(Vector2(a[0], a[1]))
							if (va >= th) != (vb >= th):
								var t := (th - va) / (vb - va)
								pts.append(Vector2(
									a[0] + (b[0] - a[0]) * t,
									a[1] + (b[1] - a[1]) * t))
						if pts.size() >= 3:
							by_th[ti].append(pts)
		built.append(by_th)
	if water:
		_dual_shapes_water_cache = built
		return built
	_dual_shapes_cache = built
	return built
func _dual_stamp(ci: RID, terrain: Array, w: int, h: int,
		x0: int, y0: int, x1: int, y1: int) -> void:
	var desert := str(snap.get("map_type", "")) == "desert"
	var snow_map := str(snap.get("map_type", "")) == "snow"
	# [code, body, feather, inner] priority low->high (web table)
	# T-WEB-112: deep blue-grey water, dimmer sand/snow, code 9
	# riverbank under shallow water over sand/grass (web table)
	var layers: Array = [
		[4, Color(0.79, 0.68, 0.49), Color(0.83, 0.73, 0.54), Color(0, 0, 0, 0)],
		[0, Color(0.40, 0.45, 0.29), Color(0.49, 0.54, 0.35), Color(0, 0, 0, 0)],
		[1, Color(0.66, 0.55, 0.38), Color(0.72, 0.60, 0.43), Color(0, 0, 0, 0)],
		[9, Color(0.54, 0.48, 0.32), Color(0.63, 0.55, 0.37), Color(0, 0, 0, 0)],
		[5, Color(0.37, 0.53, 0.60), Color(0.53, 0.66, 0.71), Color(0.29, 0.44, 0.51)],
		[6, Color(0.24, 0.35, 0.43), Color(0.33, 0.47, 0.55), Color(0.18, 0.28, 0.35)],
		[8, Color(0.53, 0.47, 0.37), Color(0.69, 0.60, 0.46), Color(0.61, 0.54, 0.42)],
	] if desert else [
		[0, Color(0.40, 0.45, 0.29), Color(0.49, 0.54, 0.35), Color(0, 0, 0, 0)],
		[1, Color(0.66, 0.55, 0.38), Color(0.72, 0.60, 0.43), Color(0, 0, 0, 0)],
		[4, Color(0.79, 0.68, 0.49), Color(0.83, 0.73, 0.54), Color(0, 0, 0, 0)],
		[7, Color(0.90, 0.93, 0.96), Color(0.93, 0.95, 0.97), Color(0, 0, 0, 0)],
		[9, Color(0.54, 0.48, 0.32), Color(0.63, 0.55, 0.37), Color(0, 0, 0, 0)],
		[5, Color(0.37, 0.53, 0.60), Color(0.53, 0.66, 0.71), Color(0.29, 0.44, 0.51)],
		[6, Color(0.24, 0.35, 0.43), Color(0.33, 0.47, 0.55), Color(0.18, 0.28, 0.35)],
		[8, Color(0.47, 0.42, 0.36), Color(0.63, 0.56, 0.45), Color(0.55, 0.50, 0.42)],
	]
	var base_code := 4 if desert else 0
	var shapes_land := _dual_shapes()
	var shapes_water := _dual_shapes(true)  # T-WEB-112
	# base surface
	RenderingServer.canvas_item_add_rect(ci,
		Rect2(x0 * TILE, y0 * TILE, (x1 - x0 + 1) * TILE, (y1 - y0 + 1) * TILE),
		layers[0][1])
	for li in range(1, layers.size()):
		var code := int(layers[li][0])
		if code in [5, 6]:
			continue # T-WEB-114 water continuous field below
		var shapes: Array = shapes_land
		var passes := [[0, layers[li][2], 0.30], [1, layers[li][2], 0.55],
			[2, layers[li][1], 1.0]]
		if (layers[li][3] as Color).a > 0.0:
			var inner: Color = layers[li][3]
			if code == 8 and snow_map:
				inner = Color(0.87, 0.91, 0.94)
			passes.append([3, inner, 1.0])
		for ps in passes:
			var col: Color = ps[1]
			col.a = float(ps[2])
			for y in range(y0 - 1, y1 + 1):
				for x in range(x0 - 1, x1 + 1):
					var mask := 0
					var corners := [[x, y, 1], [x + 1, y, 2],
						[x, y + 1, 4], [x + 1, y + 1, 8]]
					for cn in corners:
						var cc := _terrain_at(terrain, w, h,
							clampi(cn[0], 0, w - 1), clampi(cn[1], 0, h - 1), base_code)
						if cc == 2 or cc == 3:
							cc = base_code
						if cc == code:
							mask |= int(cn[2])
					if mask == 0 or (mask == 15 and int(ps[0]) < 2):
						continue
					var origin := Vector2(x + 0.5, y + 0.5) * TILE
					for poly in shapes[mask][int(ps[0])]:
						var pts := PackedVector2Array()
						for p in poly:
							# T-WEB-114 absolute-position vertex warp
							var wp: Vector2 = origin / TILE + p
							var off := Vector2(
								(_vnoise(wp.x * 0.5 + 9.1, wp.y * 0.5 + 2.7) - 0.5) * 0.18,
								(_vnoise(wp.x * 0.5 + 4.3, wp.y * 0.5 + 15.9) - 0.5) * 0.18)
							pts.append(origin + (p + off) * TILE)
						RenderingServer.canvas_item_add_polygon(ci, pts,
							PackedColorArray([col]))
	_edge_fade_stamp(ci, terrain, w, h, x0, y0, x1, y1, true)

# T-WEB-113 terrain render modes (Hu: 做成兩套, 設定切換):
# dual = dual-grid above (default); edge = RW-style edge fade
# (continuous scalar field per terrain layer, contour bands;
# T-WEB-114 replaced per-tile gradient quads + strata rows).
# Same core terrain data, client-only, instant switch.
func _terrain_mode() -> String:
	var m := str(settings.get("terrain_mode", "dual"))
	return m if m in ["dual", "edge"] else "dual"
func _edge_fade_stamp(ci: RID, terrain: Array, w: int, h: int,
		x0: int, y0: int, x1: int, y1: int,
		only_water: bool = false) -> void:
	# T-WEB-114: continuous land field per layer (tile-centre
	# indicator, bilinear smoothstep, value-noise domain warp,
	# contour-polygonised feather/body/inner bands) -- replaces
	# per-tile neighbour gradient quads + fixed-row rock strata
	# that squared every contact (Hu iPad Safari screenshot).
	var desert := str(snap.get("map_type", "")) == "desert"
	var base_code := 4 if desert else 0
	var body := {0: Color(0.40, 0.45, 0.29), 1: Color(0.66, 0.55, 0.38),
		4: Color(0.79, 0.68, 0.49), 7: Color(0.90, 0.93, 0.96),
		9: Color(0.54, 0.48, 0.32), 5: Color(0.37, 0.53, 0.60),
		6: Color(0.24, 0.35, 0.43), 8: Color(0.47, 0.42, 0.36)}
	var feather := {0: Color(0.49, 0.54, 0.35), 1: Color(0.72, 0.60, 0.43),
		4: Color(0.83, 0.73, 0.54), 7: Color(0.93, 0.95, 0.97),
		9: Color(0.63, 0.55, 0.37), 8: Color(0.63, 0.56, 0.45)}
	var inner := {8: Color(0.55, 0.50, 0.42)}
	var layers: Array = [4, 0, 1, 9, 8] if desert else [0, 1, 4, 7, 9, 8]
	var code_at := func(x: int, y: int) -> int:
		var c := _terrain_at(terrain, w, h, clampi(x, 0, w - 1),
			clampi(y, 0, h - 1), base_code)
		return base_code if c == 2 or c == 3 else c
	# opaque base over the chunk (pass-1 per-tile shade must not
	# show through feather bands as a checkerboard)
	if not only_water:
		RenderingServer.canvas_item_add_rect(ci,
			Rect2(x0 * TILE, y0 * TILE, (x1 - x0 + 1) * TILE,
				(y1 - y0 + 1) * TILE), body[base_code])
	var present := {}
	for y in range(y0 - 1, y1 + 2):
		for x in range(x0 - 1, x1 + 2):
			present[code_at.call(x, y)] = true
	var lat := func(ix: int, iy: int) -> float:
		var v := sin(float(ix) * 127.1 + float(iy) * 311.7) * 43758.5453
		return v - floor(v)
	var vnoise := func(px: float, py: float) -> float:
		var ix := int(floor(px))
		var iy := int(floor(py))
		var fx: float = px - ix
		var fy: float = py - iy
		var sx: float = fx * fx * (3.0 - 2.0 * fx)
		var sy: float = fy * fy * (3.0 - 2.0 * fy)
		return lat.call(ix, iy) * (1 - sx) * (1 - sy) \
			+ lat.call(ix + 1, iy) * sx * (1 - sy) \
			+ lat.call(ix, iy + 1) * (1 - sx) * sy \
			+ lat.call(ix + 1, iy + 1) * sx * sy
	var sub := 3
	var gx0 := x0 - 1
	var gy0 := y0 - 1
	var nx := (x1 - x0 + 3) * sub + 1
	var ny := (y1 - y0 + 3) * sub + 1
	# contour-polygonise bands of a sampled scalar field
	var contour := func(val_at: Callable, bands: Array) -> void:
		var grid := PackedFloat32Array()
		grid.resize(nx * ny)
		for j in range(ny):
			for i in range(nx):
				grid[j * nx + i] = val_at.call(
					gx0 + float(i) / sub, gy0 + float(j) / sub)
		for band in bands:
			var th := float(band[0])
			var col: Color = band[1]
			for j in range(ny - 1):
				var run := -1
				for i in range(nx):
					var full: bool = i < nx - 1 \
						and grid[j * nx + i] >= th \
						and grid[j * nx + i + 1] >= th \
						and grid[(j + 1) * nx + i] >= th \
						and grid[(j + 1) * nx + i + 1] >= th
					if full and run < 0:
						run = i
					if not full and run >= 0:
						# T-WEB-115 integer-snap: fractional rows striped ponds
						var rx0 := roundf((gx0 + float(run) / sub) * TILE)
						var ry0 := roundf((gy0 + float(j) / sub) * TILE)
						RenderingServer.canvas_item_add_rect(ci, Rect2(
							rx0, ry0,
							roundf((gx0 + float(i) / sub) * TILE) - rx0,
							roundf((gy0 + float(j + 1) / sub) * TILE) - ry0), col)
						run = -1
					if i >= nx - 1 or full:
						continue
					var quad := [[i, j], [i + 1, j], [i + 1, j + 1], [i, j + 1]]
					var vals: Array = []
					var vmax := 0.0
					for q in quad:
						var fv: float = grid[q[1] * nx + q[0]]
						vals.append(fv)
						vmax = maxf(vmax, fv)
					if vmax < th:
						continue
					var pts := PackedVector2Array()
					for k in range(4):
						var a: Array = quad[k]
						var b: Array = quad[(k + 1) % 4]
						var va := float(vals[k])
						var vb := float(vals[(k + 1) % 4])
						if va >= th:
							pts.append(Vector2(gx0 + float(a[0]) / sub,
								gy0 + float(a[1]) / sub) * TILE)
						if (va >= th) != (vb >= th):
							var t := (th - va) / (vb - va)
							pts.append(Vector2(
								gx0 + (float(a[0]) + (float(b[0]) - float(a[0])) * t) / sub,
								gy0 + (float(a[1]) + (float(b[1]) - float(a[1])) * t) / sub) * TILE)
					if pts.size() >= 3:
						RenderingServer.canvas_item_add_polygon(ci, pts,
							PackedColorArray([col]))
	var field_of := func(code: int) -> Callable:
		return func(px: float, py: float) -> float:
			var wx: float = px + (vnoise.call(px * 0.35 + 13.7, py * 0.35 + 4.1) - 0.5) * 0.36
			var wy: float = py + (vnoise.call(px * 0.35 + 7.3, py * 0.35 + 19.9) - 0.5) * 0.36
			var ix := int(floor(wx - 0.5))
			var iy := int(floor(wy - 0.5))
			var fx: float = wx - 0.5 - ix
			var fy: float = wy - 0.5 - iy
			var sx: float = fx * fx * (3.0 - 2.0 * fx)
			var sy: float = fy * fy * (3.0 - 2.0 * fy)
			var va := 1.0 if code_at.call(ix, iy) == code else 0.0
			var vb := 1.0 if code_at.call(ix + 1, iy) == code else 0.0
			var vc := 1.0 if code_at.call(ix, iy + 1) == code else 0.0
			var vd := 1.0 if code_at.call(ix + 1, iy + 1) == code else 0.0
			return va * (1 - sx) * (1 - sy) + vb * sx * (1 - sy) \
				+ vc * (1 - sx) * sy + vd * sx * sy
	for code_v in ([] if only_water else layers):
		var code := int(code_v)
		if code == base_code or not present.has(code):
			continue
		var fc: Color = feather[code]
		var bands := [[0.16, Color(fc, 0.32)], [0.34, Color(fc, 0.55)],
			[0.5, body[code]]]
		if inner.has(code):
			var ic: Color = Color(0.87, 0.91, 0.94) \
				if code == 8 and str(snap.get("map_type", "")) == "snow" \
				else inner[code]
			bands.append([0.78, ic])
		contour.call(field_of.call(code), bands)
	# continuous water depth field, contour bands
	if present.has(5) or present.has(6) or present.has(9):
		var depth_val := func(c: int) -> float:
			return 1.0 if c == 6 else 0.62 if c == 5 else 0.30 if c == 9 else 0.0 # T-WEB-115 sand(4) not water: banded chunks
		var depth_at := func(px: float, py: float) -> float:
			var wx: float = px + (vnoise.call(px * 0.4 + 3.1, py * 0.4 + 8.7) - 0.5) * 0.3
			var wy: float = py + (vnoise.call(px * 0.4 + 11.3, py * 0.4 + 1.9) - 0.5) * 0.3
			var ix := int(floor(wx - 0.5))
			var iy := int(floor(wy - 0.5))
			var fx: float = wx - 0.5 - ix
			var fy: float = wy - 0.5 - iy
			var sx: float = fx * fx * (3.0 - 2.0 * fx)
			var sy: float = fy * fy * (3.0 - 2.0 * fy)
			var va: float = depth_val.call(code_at.call(ix, iy))
			var vb: float = depth_val.call(code_at.call(ix + 1, iy))
			var vc: float = depth_val.call(code_at.call(ix, iy + 1))
			var vd: float = depth_val.call(code_at.call(ix + 1, iy + 1))
			return va * (1 - sx) * (1 - sy) + vb * sx * (1 - sy) \
				+ vc * (1 - sx) * sy + vd * sx * sy
		contour.call(depth_at, [[0.14, Color(0.63, 0.55, 0.37, 0.55)],
			[0.32, Color(0.53, 0.66, 0.71, 0.85)],
			[0.50, Color(0.37, 0.53, 0.60, 1.0)],
			[0.76, Color(0.24, 0.35, 0.43, 1.0)],
			[0.92, Color(0.18, 0.28, 0.35, 1.0)]])
	# rock texture: short hash-placed diagonal hatches inside
	# the rock field -- never fixed-row strata lines
	if present.has(8) and not only_water:
		var rock_f: Callable = field_of.call(8)
		for y in range(y0, y1 + 1):
			for x in range(x0, x1 + 1):
				if code_at.call(x, y) != 8:
					continue
				for s in range(2):
					var h1: float = lat.call(x * 3 + s * 17, y * 5 + s * 29)
					var h2: float = lat.call(x * 7 + s * 11, y * 3 + s * 41)
					var cx := x + 0.2 + h1 * 0.6
					var cy := y + 0.2 + h2 * 0.6
					if rock_f.call(cx, cy) < 0.62:
						continue
					var ang := 0.5 + h1 * 0.9
					var ln := 0.22 + h2 * 0.3
					RenderingServer.canvas_item_add_line(ci,
						Vector2(cx - cos(ang) * ln / 2, cy - sin(ang) * ln / 2) * TILE,
						Vector2(cx + cos(ang) * ln / 2, cy + sin(ang) * ln / 2) * TILE,
						Color(0.20, 0.17, 0.14, 0.30), 1.2, true)
func _draw_terrain_into(ci: RID, terrain: Array, has_terrain: bool,
		w: int, h: int, x0: int, y0: int, x1: int, y1: int,
		snow_cover: float) -> void:
	# Recorded into a TerrainChunk canvas item (static cache).
	# Animated water crests are drawn separately in _draw_water_anim;
	# the crest lines here use elapsed 0 as a static base.
	var d_rect := func(r: Rect2, c: Color) -> void:
		RenderingServer.canvas_item_add_rect(ci, r, c)
	var d_poly := func(pts: PackedVector2Array, c: Color) -> void:
		RenderingServer.canvas_item_add_polygon(ci, pts,
			PackedColorArray([c]))
	var d_line := func(a: Vector2, b: Vector2, c: Color,
			wd: float, aa: bool = false) -> void:
		RenderingServer.canvas_item_add_line(ci, a, b, c, wd, aa)
	var d_circle := func(cen: Vector2, r: float, c: Color) -> void:
		RenderingServer.canvas_item_add_circle(ci, cen, r, c)
	var d_polyline := func(pts: PackedVector2Array, c: Color,
			wd: float, aa: bool = false) -> void:
		RenderingServer.canvas_item_add_polyline(ci, pts,
			PackedColorArray([c]), wd, aa)
	# Pass 1: base fill (continuous noise) + blobs + decor.
	for y in range(y0, y1 + 1):
		for x in range(x0, x1 + 1):
			var code := _terrain_at(terrain, w, h, x, y, 0) if has_terrain else 0
			var base_col: Color = TERRAIN_COLORS.get(code, TERRAIN_COLORS[0])
			if _terrain_mode() == "edge" and (code == 5 or code == 6):
				base_col = Color(0.63, 0.55, 0.37) # T-WEB-113 wet shore underlay
			var nv := _vnoise(float(x) * 0.32, float(y) * 0.32)
			var nv2 := _vnoise(float(x) * 0.09 + 40.0, float(y) * 0.09 + 9.0)
			var shade := (nv - 0.5) * 0.10 + (nv2 - 0.5) * 0.12
			base_col = base_col.lightened(shade) if shade >= 0.0 \
				else base_col.darkened(-shade)
			var rect := Rect2(x * TILE, y * TILE, TILE, TILE)
			if code == 3 and has_terrain:
				# Road: dirt underlay, then an inset rounded stone shape;
				# sides facing another road run full to the edge so arms
				# join without a seam.
				d_rect.call(rect, (TERRAIN_COLORS[1] as Color).darkened(0.06))
				var inset := [3.0, 3.0, 3.0, 3.0]  # N S W E
				var dirs4 := [[0, -1], [0, 1], [-1, 0], [1, 0]]
				for di in range(4):
					var nc := _terrain_at(terrain, w, h,
						x + dirs4[di][0], y + dirs4[di][1], code)
					if nc == 3 or nc == 2:
						inset[di] = 0.0
					else:
						inset[di] = 2.0 + _tile_hash(x * 3 + di * 41,
							y * 5 + di * 23) * 3.0
				var cr := 6.0
				var rp := PackedVector2Array()
				var tl := rect.position + Vector2(inset[2], inset[0])
				var tr := rect.position + Vector2(TILE - inset[3], inset[0])
				var br := rect.position + Vector2(TILE - inset[3], TILE - inset[1])
				var bl := rect.position + Vector2(inset[2], TILE - inset[1])
				rp.append(tl + Vector2(cr, 0))
				rp.append(tr + Vector2(-cr, 0))
				rp.append(tr + Vector2(-cr * 0.29, cr * 0.29))
				rp.append(tr + Vector2(0, cr))
				rp.append(br + Vector2(0, -cr))
				rp.append(br + Vector2(-cr * 0.29, -cr * 0.29))
				rp.append(br + Vector2(-cr, 0))
				rp.append(bl + Vector2(cr, 0))
				rp.append(bl + Vector2(cr * 0.29, -cr * 0.29))
				rp.append(bl + Vector2(0, -cr))
				rp.append(tl + Vector2(0, cr))
				rp.append(tl + Vector2(cr * 0.29, cr * 0.29))
				d_poly.call(rp, base_col)
			else:
				d_rect.call(rect, base_col)
			# Soft blob spilling over borders (kills the grid rhythm);
			# 12-gon instead of draw_circle for software-render cost.
			if code != 2 and code != 3:
				var hv := _tile_hash(x * 5 + 3, y * 7 + 13)
				if hv >= 0.30:
					var blob_col: Color = TERRAIN_COLORS.get(code,
						TERRAIN_COLORS[0])
					blob_col = blob_col.lightened(0.16) if hv < 0.65 \
						else blob_col.darkened(0.16)
					blob_col.a = 0.16
					var bp := Vector2(x, y) * TILE + Vector2(
						_tile_hash(x + 51, y + 7) * TILE,
						_tile_hash(x + 9, y + 63) * TILE)
					var brad := TILE * (0.42 + hv * 0.35)
					var bpts := PackedVector2Array()
					for bi in range(12):
						var ba := TAU * float(bi) / 12.0
						bpts.append(bp + Vector2(cos(ba), sin(ba)) * brad)
					d_poly.call(bpts, blob_col)
			if snow_cover > 0.02 and not _is_water(code) and code != 2 and code != 7:
				d_rect.call(rect, Color(0.94, 0.96, 1.0, snow_cover * 0.38))
			var dh := _tile_hash(x * 3 + 11, y * 5 + 7)
			var dp := rect.position + Vector2(4.0 + dh * (TILE - 8.0),
				5.0 + _tile_hash(x + 31, y + 17) * (TILE - 10.0))
			match code:
				0:  # Grass blades / fallen leaves
					if dh > 0.72:
						var gc := Color(0.24, 0.38, 0.18, 0.8) \
							if dh < 0.92 else Color(0.72, 0.50, 0.24, 0.75)
						d_line.call(dp, dp + Vector2(-2, -5), gc, 1.2)
						d_line.call(dp + Vector2(3, 0), dp + Vector2(4, -6), gc, 1.2)
						d_line.call(dp + Vector2(6, 0), dp + Vector2(8, -4), gc, 1.2)
				1:  # Dirt pebbles
					if dh > 0.68:
						d_circle.call(dp, 1.8, Color(0.48, 0.42, 0.36, 0.8))
						d_circle.call(dp + Vector2(7, 4), 1.3,
							Color(0.52, 0.45, 0.38, 0.7))
				2:  # Floor planks: seam row offset + staggered joints
					var seam_y := TILE * (0.34 + 0.32 * float(y % 2))
					d_line.call(rect.position + Vector2(0, seam_y),
						rect.position + Vector2(TILE, seam_y),
						Color(0.42, 0.33, 0.22, 0.45), 1.0)
					var jx := TILE * (0.25 + 0.5 * _tile_hash(x, y * 3))
					d_line.call(rect.position + Vector2(jx, seam_y),
						rect.position + Vector2(jx, TILE),
						Color(0.42, 0.33, 0.22, 0.35), 1.0)
				3:  # Road stone speckles
					if dh > 0.55:
						d_circle.call(dp, 1.6, Color(0.66, 0.61, 0.54, 0.8))
						d_circle.call(dp + Vector2(8, 6), 1.2,
							Color(0.47, 0.43, 0.38, 0.7))
				4:  # Sand speckle
					if dh > 0.66:
						d_circle.call(dp, 1.5, Color(0.78, 0.70, 0.52, 0.8))
				8:  # Rock strata + facet crack (T-CORE-23)
					for f in [0.3, 0.58, 0.84]:
						d_line.call(rect.position + Vector2(0, TILE * f),
							rect.position + Vector2(TILE, TILE * (f - 0.08)),
							Color(0.24, 0.20, 0.16, 0.55), 1.2)
					d_line.call(rect.position + Vector2(TILE * (0.3 + dh * 0.4), 0),
						rect.position + Vector2(TILE * 0.55, TILE),
						Color(0.85, 0.78, 0.68, 0.35), 1.2)
				7:  # Snow drift hollow + sparkle
					d_circle.call(dp, 2.6, Color(0.72, 0.80, 0.90, 0.35))
					if dh > 0.5:
						d_circle.call(dp + Vector2(5, -3), 1.1, Color(1, 1, 1, 0.95))
				6:  # DeepWater flow: crest segments drift downstream
					for row_i in range(3):
						var wy: float = 7.0 + float(row_i) * 8.0 \
							+ sin(0.0 * 2.0 + float(x) * 0.8 \
							+ float(y) * 1.3 + float(row_i) * 2.2) * 1.2
						var off := fmod(0.0 * 7.0 + dh * 14.0 \
							+ float(row_i) * 9.0, 14.0)
						for seg in range(-1, 2):
							var sx: float = off + float(seg) * 14.0
							d_line.call(rect.position + Vector2(sx, wy),
								rect.position + Vector2(sx + 4.5, wy - 0.8),
								Color(0.67, 0.80, 0.87, 0.17), 1.1)
				5:  # ShallowWater flow shimmer drifting downstream + ford stepping stones
					var so := sin(0.0 * 2.0 + float(x + y * 2)) * 1.2
					var soff := fmod(0.0 * 5.5 + dh * 16.0, 16.0)
					for seg in range(-1, 2):
						var sx2 := soff + float(seg) * 16.0
						d_line.call(rect.position + Vector2(sx2, 14.0 + so),
							rect.position + Vector2(sx2 + 5.0, 13.2 + so),
							Color(0.84, 0.92, 0.95, 0.16), 1.0)
					if has_terrain:
						var w_w := _terrain_at(terrain, w, h, x - 1, y, 0) in [5, 6]
						var w_e := _terrain_at(terrain, w, h, x + 1, y, 0) in [5, 6]
						var w_n := _terrain_at(terrain, w, h, x, y - 1, 0) in [5, 6]
						var w_s := _terrain_at(terrain, w, h, x, y + 1, 0) in [5, 6]
						var near_deep := (_terrain_at(terrain, w, h, x, y - 1, 0) == 6
							or _terrain_at(terrain, w, h, x, y + 1, 0) == 6
							or _terrain_at(terrain, w, h, x - 1, y, 0) == 6
							or _terrain_at(terrain, w, h, x + 1, y, 0) == 6)
						if (w_w and w_e or w_n and w_s) and near_deep:
							d_circle.call(rect.position + Vector2(TILE * 0.30, TILE * 0.42), 2.8, Color(0.62, 0.60, 0.52, 0.82))
							d_circle.call(rect.position + Vector2(TILE * 0.66, TILE * 0.58), 3.1, Color(0.58, 0.56, 0.48, 0.80))
							d_circle.call(rect.position + Vector2(TILE * 0.48, TILE * 0.25), 2.2, Color(0.66, 0.64, 0.56, 0.72))
	# Pass 2: T-WEB-111 full dual-grid contact transitions for
	# every natural terrain pair (replaces edge strips/corner
	# fans), then shoreline foam/wet + road arms decoration.
	if has_terrain:
		if _terrain_mode() == "edge":
			_edge_fade_stamp(ci, terrain, w, h, x0, y0, x1, y1)
		else:
			_dual_stamp(ci, terrain, w, h, x0, y0, x1, y1)
		var dirs4 := [[0, -1], [0, 1], [-1, 0], [1, 0]]
		for y in range(y0, y1 + 1):
			for x in range(x0, x1 + 1):
				var code := _terrain_at(terrain, w, h, x, y, 0)
				for di in range(4):
					var nc := _terrain_at(terrain, w, h,
						x + dirs4[di][0], y + dirs4[di][1], code)
					if nc == code:
						continue
					# Shoreline: foam line on water, wet sand on land.
					if _is_water(code) and not _is_water(nc):
						# T-WEB-112: faint foam only, no white shore outline
						var foam_a := 0.16 + 0.08 * sin(0.0 * 1.6
							+ float(x + y) * 0.7)
						var strip := _edge_strip(x, y, di, 3.2)
						var line_pts := PackedVector2Array()
						for i in range(2, strip.size()):
							line_pts.append(strip[i])
						if line_pts.size() >= 2:
							d_polyline.call(line_pts,
								Color(0.90, 0.94, 0.96, foam_a), 1.2, true)
					elif not _is_water(code) and _is_water(nc) and code != 2:
						var wet := (Color(0.78, 0.86, 0.94) if code == 7 else (TERRAIN_COLORS[4] as Color).darkened(0.18))
						wet.a = 0.32
						d_poly.call(_edge_strip(x, y, di, 3.0), wet)
				# Road arms joining road/floor neighbours, rounded caps.
				if code == 3:
					var centre := Vector2(x + 0.5, y + 0.5) * TILE
					var road_col := (TERRAIN_COLORS[3] as Color).lightened(0.07)
					d_circle.call(centre, TILE * 0.40, road_col)
					for di in range(4):
						var nc := _terrain_at(terrain, w, h,
							x + dirs4[di][0], y + dirs4[di][1], code)
						if nc != 3 and nc != 2:
							continue
						var edge_mid := centre + Vector2(dirs4[di][0],
							dirs4[di][1]) * TILE * 0.5
						d_line.call(centre, edge_mid, road_col,
							TILE * 0.62 if nc == 3 else TILE * 0.44, true)
						d_circle.call(edge_mid, TILE * 0.31 if nc == 3
							else TILE * 0.22, road_col)

func _sync_terrain_chunks() -> void:
	if _is_25d():
		world_25d.mark_terrain_dirty()
		return
	var w := int(snap.get("w", 0))
	var h := int(snap.get("h", 0))
	if w <= 0 or h <= 0:
		return
	var has_terrain := snap.has("terrain") and (snap.get("terrain") is Array)
	var terrain: Array = snap.get("terrain", []) if has_terrain else snap.get("tiles", [])
	var wth := _weather()
	var snow := float(wth["precipitation"]) if str(wth["kind"]) == "snow" else 0.0
	var snow_bucket := snappedf(snow, 0.1)
	var size_changed := w != terrain_cache_w or h != terrain_cache_h
	if size_changed:
		for ch in terrain_chunks:
			(ch as Node).queue_free()
		terrain_chunks.clear()
		terrain_cache = []
		terrain_cache_w = w
		terrain_cache_h = h
		var cy := 0
		while cy < h:
			var cx := 0
			while cx < w:
				var ch := TerrainChunk.new()
				ch.setup(self, cx, cy, mini(cx + TERRAIN_CHUNK - 1, w - 1), mini(cy + TERRAIN_CHUNK - 1, h - 1))
				add_child(ch)
				terrain_chunks.append(ch)
				cx += TERRAIN_CHUNK
			cy += TERRAIN_CHUNK
	var snow_changed := snow_bucket != terrain_cache_snow
	var has_changed := has_terrain != terrain_cache_has
	if not size_changed and not snow_changed and not has_changed \
			and terrain == terrain_cache:
		return
	# Rebuild cached water_cells list when terrain changes.
	if has_terrain and (size_changed or has_changed or terrain != terrain_cache):
		water_cells.clear()
		for wy in range(h):
			var wrow := wy * w
			for wx in range(w):
				var widx := wrow + wx
				var wcode := int(terrain[widx]) if widx < terrain.size() else 0
				if wcode == 5 or wcode == 6:
					water_cells.append(Vector3i(wx, wy, wcode))
	elif not has_terrain:
		water_cells.clear()
	# Dirty chunks: any terrain cell changed inside (plus 1-cell
	# border for edge blending), or snow/has flipped (all).
	for ch_v in terrain_chunks:
		var ch: TerrainChunk = ch_v
		var dirty := size_changed or snow_changed or has_changed
		if not dirty:
			var gx0 := maxi(ch.cx0 - 1, 0)
			var gy0 := maxi(ch.cy0 - 1, 0)
			var gx1 := mini(ch.cx1 + 1, w - 1)
			var gy1 := mini(ch.cy1 + 1, h - 1)
			for yy in range(gy0, gy1 + 1):
				var row := yy * w
				for xx in range(gx0, gx1 + 1):
					var idx := row + xx
					var nv = terrain[idx] if idx < terrain.size() else 0
					var ov = terrain_cache[idx] if idx < terrain_cache.size() else 0
					if nv != ov:
						dirty = true
						break
				if dirty:
					break
		if dirty:
			ch.terrain = terrain
			ch.has_terrain = has_terrain
			ch.map_w = w
			ch.map_h = h
			ch.snow_cover = snow_bucket
			ch.bake()
	terrain_cache = terrain.duplicate()
	terrain_cache_mode = _terrain_mode()
	terrain_cache_has = has_terrain
	terrain_cache_snow = snow_bucket
	_update_chunk_visibility()

func _sync_object_chunks() -> void:
	if _is_25d():
		world_25d.mark_static_dirty()
		world_25d.mark_dynamic_dirty()
		return
	var w := int(snap.get("w", 0))
	var h := int(snap.get("h", 0))
	if w <= 0 or h <= 0:
		return
	var size_changed := w != obj_chunks_w or h != obj_chunks_h
	if size_changed:
		for ch in object_chunks:
			(ch as Node).queue_free()
		object_chunks.clear()
		obj_chunk_map.clear()
		obj_chunks_w = w
		obj_chunks_h = h
		var cy := 0
		var cj := 0
		while cy < h:
			var cx := 0
			var ci := 0
			while cx < w:
				var ch := StaticObjectChunk.new()
				ch.setup(self, cx, cy, mini(cx + TERRAIN_CHUNK - 1, w - 1), mini(cy + TERRAIN_CHUNK - 1, h - 1))
				add_child(ch)
				object_chunks.append(ch)
				obj_chunk_map[Vector2i(ci, cj)] = ch
				cx += TERRAIN_CHUNK
				ci += 1
			cy += TERRAIN_CHUNK
			cj += 1
		obj_chunks_dirty_all = true
	if obj_chunks_dirty_all:
		for ch_v in object_chunks:
			var ch: StaticObjectChunk = ch_v
			ch.objs.clear()
			ch.resources.clear()
		for cell_v in obj_map:
			var obj = obj_map[cell_v]
			if not (obj is Dictionary): continue
			var okind := int(obj.get("kind", 0))
			if DYNAMIC_OBJ_KINDS.has(okind): continue
			var cell: Vector2i = cell_v
			var ck := Vector2i(int(floor(float(cell.x) / float(TERRAIN_CHUNK))), int(floor(float(cell.y) / float(TERRAIN_CHUNK))))
			if obj_chunk_map.has(ck):
				(obj_chunk_map[ck] as StaticObjectChunk).objs.append(obj)
		var res_arr = snap.get("resources", [])
		if res_arr is Array:
			for res_node in res_arr:
				if not (res_node is Dictionary): continue
				var rx := int(res_node.get("x", 0))
				var ry := int(res_node.get("y", 0))
				var ck := Vector2i(int(floor(float(rx) / float(TERRAIN_CHUNK))), int(floor(float(ry) / float(TERRAIN_CHUNK))))
				if obj_chunk_map.has(ck):
					(obj_chunk_map[ck] as StaticObjectChunk).resources.append(res_node)
		for ch_v in object_chunks:
			(ch_v as StaticObjectChunk).bake()
		obj_chunks_dirty_all = false
		dirty_obj_chunks.clear()
		_update_chunk_visibility()
		return
	if dirty_obj_chunks.is_empty():
		return
	var res_arr = snap.get("resources", [])
	for ck_v in dirty_obj_chunks.keys():
		var ck: Vector2i = ck_v
		if not obj_chunk_map.has(ck):
			continue
		var ch: StaticObjectChunk = obj_chunk_map[ck]
		ch.objs.clear()
		ch.resources.clear()
		for yy in range(ch.cy0, ch.cy1 + 1):
			for xx in range(ch.cx0, ch.cx1 + 1):
				var o = obj_map.get(Vector2i(xx, yy), null)
				if o is Dictionary and not DYNAMIC_OBJ_KINDS.has(int(o.get("kind", 0))):
					ch.objs.append(o)
		if res_arr is Array:
			for res_node in res_arr:
				if not (res_node is Dictionary): continue
				var rx := int(res_node.get("x", 0))
				var ry := int(res_node.get("y", 0))
				if rx >= ch.cx0 and rx <= ch.cx1 and ry >= ch.cy0 and ry <= ch.cy1:
					ch.resources.append(res_node)
		ch.bake()
	dirty_obj_chunks.clear()

func _update_chunk_visibility() -> void:
	if _is_25d() or not cam:
		return
	if terrain_chunks.is_empty() and object_chunks.is_empty():
		return
	var vp_size := get_viewport_rect().size
	var half_world := vp_size * 0.5 / cam.zoom.x
	var vx0 := cam.position.x - half_world.x - TILE * 2.0
	var vy0 := cam.position.y - half_world.y - TILE * 2.0
	var vx1 := cam.position.x + half_world.x + TILE * 2.0
	var vy1 := cam.position.y + half_world.y + TILE * 2.0
	for ch_v in terrain_chunks:
		var ch: TerrainChunk = ch_v
		ch.visible = float(ch.cx1 + 1) * TILE >= vx0 \
			and float(ch.cx0) * TILE <= vx1 \
			and float(ch.cy1 + 1) * TILE >= vy0 \
			and float(ch.cy0) * TILE <= vy1
	for ch_v in object_chunks:
		var ch: StaticObjectChunk = ch_v
		ch.visible = float(ch.cx1 + 1) * TILE + StaticObjectChunk.PAD_R >= vx0 \
			and float(ch.cx0) * TILE - StaticObjectChunk.PAD_L <= vx1 \
			and float(ch.cy1 + 1) * TILE + StaticObjectChunk.PAD_B >= vy0 \
			and float(ch.cy0) * TILE - StaticObjectChunk.PAD_T <= vy1

# Animated water crests over the static terrain chunks (iterates cached
# water_cells only instead of scanning the entire viewport grid).
# T-WEB-112 channel tangent from water connectivity structure
# tensor (same as web waterTangent); ZERO when isolated.
func _water_tangent(terrain: Array, w: int, h: int,
		x: int, y: int) -> Vector2:
	var xx2 := 0.0
	var xy2 := 0.0
	var yy2 := 0.0
	var sv := Vector2.ZERO
	var n := 0
	for dy in range(-1, 2):
		for dx in range(-1, 2):
			if dx == 0 and dy == 0:
				continue
			if not _is_water(_terrain_at(terrain, w, h,
					x + dx, y + dy, 0)):
				continue
			var wgt := 0.5 if dx != 0 and dy != 0 else 1.0
			n += 1
			xx2 += dx * dx * wgt
			xy2 += dx * dy * wgt
			yy2 += dy * dy * wgt
			sv += Vector2(dx, dy)
	if n == 0:
		return Vector2.ZERO
	var trace := xx2 + yy2
	var diff := xx2 - yy2
	var aniso := sqrt(diff * diff + 4.0 * xy2 * xy2) / maxf(trace, 1.0)
	var tan: Vector2
	if aniso >= 0.25:
		var th := 0.5 * atan2(2.0 * xy2, diff)
		tan = Vector2(cos(th), sin(th))
	elif sv != Vector2.ZERO:
		tan = sv.normalized()
	else:
		var th2 := _tile_hash(x * 31, y * 17) * PI
		tan = Vector2(cos(th2), sin(th2))
	if tan.x < -0.01 or (absf(tan.x) <= 0.01 and tan.y < 0.0):
		tan = -tan
	return tan

func _draw_water_anim(terrain: Array, has_terrain: bool, w: int,
		h: int, x0: int, y0: int, x1: int, y1: int) -> void:
	# T-WEB-112: elongated streaks along the channel tangent,
	# phase drifting downstream, hash-sparse (not per-tile rows);
	# short foam arcs along the shore tangent.
	if not has_terrain or water_cells.is_empty():
		return
	for wc in water_cells:
		var x := wc.x
		var y := wc.y
		if x < x0 or x > x1 or y < y0 or y > y1:
			continue
		var code := wc.z
		var dh := _tile_hash(x * 3 + 11, y * 5 + 7)
		var shore := false
		var land_dir := Vector2.ZERO
		for d in [Vector2i(1, 0), Vector2i(-1, 0),
				Vector2i(0, 1), Vector2i(0, -1)]:
			if not _is_water(_terrain_at(terrain, w, h,
					x + d.x, y + d.y, code)):
				shore = true
				land_dir += Vector2(d)
		if dh > 0.38 and not (shore and dh < 0.72):
			continue
		var tan := _water_tangent(terrain, w, h, x, y)
		if tan == Vector2.ZERO:
			continue
		var perp := Vector2(-tan.y, tan.x)
		var centre := Vector2(x + 0.5, y + 0.5) * TILE
		var dh2 := _tile_hash(x * 7 + 3, y * 11 + 5)
		if dh <= 0.38:
			var ph := (fmod(elapsed_total * 0.25 + dh * 7.0, 1.0)
				- 0.5) * 0.7
			var off := (dh2 - 0.5) * 0.55
			var len := (0.55 + dh2 * 0.4) * TILE
			var cc := centre + (perp * off + tan * ph) * TILE
			var bend := sin(elapsed_total / 0.9 + dh * 9.0) * 0.05
			var col := Color(0.67, 0.80, 0.87, 0.28) if code == 6 \
				else Color(0.84, 0.92, 0.95, 0.26)
			draw_line(cc - tan * len * 0.5,
				cc + perp * bend * TILE, col, 1.3, true)
			draw_line(cc + perp * bend * TILE,
				cc + tan * len * 0.5, col, 1.3, true)
		if shore and dh >= 0.38:
			var ld := land_dir.normalized() \
				if land_dir != Vector2.ZERO else perp
			var ph2 := (fmod(elapsed_total * 0.17 + dh2 * 5.0, 1.0)
				- 0.5) * 0.4
			var cc2 := centre + (ld * 0.34 + tan * ph2) * TILE
			var len2 := (0.34 + dh2 * 0.2) * TILE
			var fcol := Color(0.92, 0.96, 0.97, 0.32)
			draw_line(cc2 - tan * len2 * 0.5,
				cc2 + ld * 0.05 * TILE, fcol, 1.0, true)
			draw_line(cc2 + ld * 0.05 * TILE,
				cc2 + tan * len2 * 0.5, fcol, 1.0, true)

func _draw() -> void:
	if _is_25d():
		return
	var _perf_t0 := Time.get_ticks_usec() if perf_enabled else 0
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

	# T-WEB-99 scroll background past the border: table, washi
	# sheet (3.2 tiles), mounting band, side rollers. Drawn as
	# strips outside the map rect only (terrain chunks are z-10,
	# this node draws above them, so never fill over the map).
	var view_rect := Rect2(cam.position - half_world, half_world * 2.0)
	var map_rect := Rect2(0, 0, w * TILE, h * TILE)
	if not map_rect.encloses(view_rect):
		var sheet := map_rect.grow(3.2 * TILE)
		var table_col := Color(0.22, 0.19, 0.16)
		var sheet_col := Color(0.94, 0.89, 0.79)
		for strip in [Rect2(view_rect.position, Vector2(view_rect.size.x, map_rect.position.y - view_rect.position.y)),
				Rect2(Vector2(view_rect.position.x, map_rect.end.y), Vector2(view_rect.size.x, view_rect.end.y - map_rect.end.y)),
				Rect2(Vector2(view_rect.position.x, map_rect.position.y), Vector2(map_rect.position.x - view_rect.position.x, map_rect.size.y)),
				Rect2(Vector2(map_rect.end.x, map_rect.position.y), Vector2(view_rect.end.x - map_rect.end.x, map_rect.size.y))]:
			if strip.size.x > 0.0 and strip.size.y > 0.0:
				draw_rect(strip, table_col)
				var on_sheet: Rect2 = strip.intersection(sheet)
				if on_sheet.size.x > 0.0 and on_sheet.size.y > 0.0:
					draw_rect(on_sheet, sheet_col)
		draw_rect(sheet.grow(-0.35 * TILE), Color(0.48, 0.36, 0.26), false, TILE * 0.55)
		draw_rect(sheet.grow(-0.68 * TILE), Color(0.75, 0.62, 0.38, 0.9), false, 2.0)
		for rx in [sheet.position.x - 0.62 * TILE, sheet.end.x + 0.12 * TILE]:
			draw_rect(Rect2(rx, sheet.position.y - 0.55 * TILE, TILE * 0.5, sheet.size.y + 1.1 * TILE), Color(0.42, 0.32, 0.21))
			for ky in [sheet.position.y - 0.55 * TILE, sheet.end.y + 0.55 * TILE]:
				draw_circle(Vector2(rx + TILE * 0.25, ky), TILE * 0.3, Color(0.18, 0.16, 0.14))
		draw_rect(map_rect, Color(0.18, 0.16, 0.14, 0.85), false, 2.5)

	# Layer 1: Terrain — organic autotile-equivalent blending
	# (Godot_spec.md 2.1: never a dead checkerboard / hard straight cut).
	var has_terrain := snap.has("terrain") and (snap.get("terrain") is Array)
	var terrain: Array = snap.get("terrain", []) if has_terrain else snap.get("tiles", [])
	# Static terrain lives in TerrainChunk canvas items (z -10);
	# only animated water crests are drawn here.
	_draw_water_anim(terrain, has_terrain, w, h, x0, y0, x1, y1)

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
			elif zkind == 9:
				draw_rect(r, Color(0.59, 0.51, 0.43, 0.24))
				draw_rect(r, Color(0.67, 0.59, 0.49, 0.80), false, 1.0)
			elif zkind >= 10:
				var ocols := {10: Color(1.0, 0.84, 0.37, 0.20), 11: Color(0.55, 0.43, 0.35, 0.32), 12: Color(0.79, 0.66, 0.42, 0.22), 13: Color(0.90, 0.28, 0.30, 0.22), 14: Color(0.50, 0.81, 1.0, 0.28)}
				var oc: Color = ocols.get(zkind, Color(1, 1, 1, 0.2))
				draw_rect(r, oc)
				var bc := oc
				bc.a = 0.9
				draw_rect(r, bc, false, 1.2)
			elif zkind == 7:
				var moist := _pct(z.get("moisture", null))
				var wet := clampf(moist / 100.0, 0.0, 1.0) \
					if moist >= 0.0 else 0.0
				draw_rect(r, Color(0.28 - 0.10 * wet, 0.76 - 0.22 * wet,
					0.34 + 0.38 * wet, 0.22 + 0.26 * wet))
				draw_rect(r, Color(0.36, 0.85, 0.42, 0.68), false, 1.0)
				if bool(z.get("irrigated", false)) and cam.zoom.x >= 0.75:
					draw_string(ui_font,
						Vector2(zx * TILE + 3, zy * TILE + 13), tr_key("ui.s0687"),
						HORIZONTAL_ALIGNMENT_LEFT, -1, 11, Color.WHITE)

	# Layer 2b: Wires (under objects/blueprints)
	_draw_wires(x0, y0, x1, y1)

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
			var bp_tint := _sample_daynight_tint(_visual_hour())
			var bp_dk := clampf(1.0 - (0.2126 * bp_tint.r + 0.7152 * bp_tint.g + 0.0722 * bp_tint.b), 0.0, 1.0)
			draw_rect(r, Color(0.95, 0.90, 0.80, lerpf(0.35, 0.20, bp_dk)) * bp_tint.lerp(Color.WHITE, 0.25))
			draw_rect(r, COL_WOOD.lerp(Color(0.55, 0.60, 0.70), bp_dk * 0.5), false, 1.5)
			var total := float(bp.get("work_total", 0))
			var left := float(bp.get("work_left", 0))
			if total > 0.0:
				var prog := clampf(1.0 - left / total, 0.0, 1.0)
				draw_rect(Rect2(bx * TILE + 3.0, (by + 1) * TILE - 6.0, (TILE - 6.0) * prog, 3.0), COL_MOSS)
			if has_missing_alert:
				draw_string(ui_font, Vector2((bx + 1) * TILE - 11, by * TILE + 11), "!", HORIZONTAL_ALIGNMENT_LEFT, -1, 10, Color(1.0, 0.78, 0.24))

	# Layer 4a2: Crops (4-stage painterly sprites, behind ground items)
	if snap.has("crops") and (snap.get("crops") is Array):
		for cr in snap.get("crops"):
			if not (cr is Dictionary): continue
			var cx_i := int(cr.get("x", 0)); var cy_i := int(cr.get("y", 0))
			if cx_i < x0 - 1 or cx_i > x1 + 1 or cy_i < y0 - 1 or cy_i > y1 + 1: continue
			var csp := str(cr.get("crop", "potato"))
			var cprog := clampf(float(cr.get("growth", cr.get("progress", 0.5))), 0.0, 1.0)
			var cstage := _crop_stage(cprog)
			var ckey := "%s_%d" % [csp, cstage]
			var ctex: Texture2D = crop_textures.get(ckey, crop_textures.get("potato_%d" % cstage, null))
			if ctex != null:
				var sway_c := sin(elapsed_total * 1.4 + float(cx_i) * 1.7 + float(cy_i) * 2.3) * 1.2
				var cc := Vector2(cx_i + 0.5, cy_i + 0.52) * TILE
				draw_texture_rect(ctex, Rect2(cc - Vector2(14.0 - sway_c, 16.0), Vector2(28.0, 28.0)), false)

	# Layer 4b: Ground Items (deterministic sub-tile fan-out so shared tiles never overlap)
	if snap.has("items") and (snap.get("items") is Array):
		var grouped_items := _group_items_by_cell(snap.get("items"))
		for cell_v in grouped_items.keys():
			var cell: Vector2i = cell_v
			if cell.x < x0 or cell.x > x1 or cell.y < y0 or cell.y > y1: continue
			var cell_list: Array = grouped_items[cell_v]
			var cnt_in_cell := cell_list.size()
			for si in range(cnt_in_cell):
				var it: Dictionary = cell_list[si]
				var lay := _item_slot_layout(si, cnt_in_cell)
				var off: Vector2 = lay["off"]
				var sc: float = lay["scale"]
				var c := Vector2(float(cell.x) + 0.5 + off.x, float(cell.y) + 0.5 + off.y) * TILE
				var iname := str(it.get("item", ""))
				var icnt := int(it.get("count", 1))
				var itex: Texture2D = item_textures.get(iname, null)
				if itex != null:
					var dsz := 24.0 * sc
					_draw_ellipse_shadow(c + Vector2(0, dsz * 0.34), dsz * 0.40, 0.28)
					draw_texture_rect(itex, Rect2(c - Vector2(dsz * 0.5, dsz * 0.5), Vector2(dsz, dsz)), false)
					if cam.zoom.x >= 0.75:
						var ic_fs := clampi(int(round(float(content_font_size - 3) * maxf(0.75, sc))), 8, 22)
						var ic_txt := str(icnt)
						var tpos := c + Vector2(dsz * 0.10, dsz * 0.42)
						draw_string_outline(ui_font, tpos, ic_txt, HORIZONTAL_ALIGNMENT_LEFT, -1, ic_fs, 3, Color(0.14, 0.12, 0.10, 0.85))
						draw_string(ui_font, tpos, ic_txt, HORIZONTAL_ALIGNMENT_LEFT, -1, ic_fs, Color.WHITE)
				else:
					var bsz := 12.0 * sc
					var icol := Color(0.86, 0.66, 0.36)
					if iname == "food" or iname == "preserved_food": icol = Color(0.86, 0.42, 0.36)
					elif iname == "wood": icol = Color(0.60, 0.40, 0.22)
					elif iname == "plank": icol = Color(0.76, 0.56, 0.32)
					elif iname.contains("water"): icol = Color(0.36, 0.68, 0.92)
					draw_rect(Rect2(c - Vector2(bsz * 0.5, bsz * 0.5), Vector2(bsz, bsz)), icol)
					draw_rect(Rect2(c - Vector2(bsz * 0.5, bsz * 0.5), Vector2(bsz, bsz)), Color(0.1, 0.1, 0.1, 0.7), false, 1.0)
					if cam.zoom.x >= 0.75:
						draw_string(ui_font, c + Vector2(-3, 4), str(icnt), HORIZONTAL_ALIGNMENT_LEFT, -1, clampi(content_font_size - 3, 8, 22), Color.WHITE)

	# Layer 4c: Designations
	var desigs = snap.get("designations", [])
	if desigs is Array:
		for d in desigs:
			if not (d is Dictionary): continue
			var dk := str(d.get("kind", ""))
			if dk == "build": continue
			var dx := int(d.get("x", 0)); var dy := int(d.get("y", 0))
			if dx < x0 or dx > x1 or dy < y0 or dy > y1: continue
			var sym := I18n.designation_icon(dk)
			var scol := Color(1.0, 0.36, 0.36) if dk == "demolish" else Color(1.0, 0.92, 0.44)
			var br := Rect2(dx * TILE + 2, dy * TILE + 2, 18, 18)
			draw_rect(br, Color(COL_CHARCOAL, 0.88))
			draw_rect(br, scol, false, 1.3)
			draw_string_outline(ui_font, Vector2(br.position.x + 2, br.position.y + 14), sym, HORIZONTAL_ALIGNMENT_LEFT, -1, 12, 3, Color(0.10, 0.08, 0.06, 0.95))
			draw_string(ui_font, Vector2(br.position.x + 2, br.position.y + 14), sym, HORIZONTAL_ALIGNMENT_LEFT, -1, 12, scol)

	# Layer 4d: Room labels
	var rooms = snap.get("rooms", [])
	if rooms is Array:
		for rm in rooms:
			if not (rm is Dictionary): continue
			var cx := float(rm.get("cx", rm.get("x", 0)))
			var cy := float(rm.get("cy", rm.get("y", 0)))
			var rk := str(rm.get("label_key", ""))
			if rk != "":
				draw_string(ui_font, Vector2(cx * TILE - 18, cy * TILE), I18n.room_name(rk), HORIZONTAL_ALIGNMENT_LEFT, -1, 12, Color(0.95, 0.95, 0.85, 0.70))

	# Layer 3: Static objects/resources live in StaticObjectChunk (z -2).
	# Here we draw only cheap mineral glints, dynamic objects, entities,
	# and burning flames/smoke.
	if snap.has("resources") and (snap.get("resources") is Array):
		for res_node in snap.get("resources"):
			if not (res_node is Dictionary): continue
			var rx := float(res_node.get("x", 0.0)); var ry := float(res_node.get("y", 0.0))
			if rx < x0 - 1 or rx > x1 + 1 or ry < y0 - 1 or ry > y1 + 1: continue
			_draw_resource_glint(res_node)
	var drawables: Array = []
	for cell_v in dynamic_objs:
		var cell: Vector2i = cell_v
		if cell.x < x0 - 1 or cell.x > x1 + 1 or cell.y < y0 - 1 or cell.y > y1 + 1: continue
		var obj: Dictionary = dynamic_objs[cell_v]
		var okind := int(obj.get("kind", 0))
		var sy: float = float(cell.y + 1) * TILE
		if okind == 8: sy = float(cell.y) * TILE
		drawables.append({"sort_y": sy, "type": "obj", "x": cell.x, "y": cell.y, "data": obj})
	if (not snap.has("objects")) and (not has_terrain):
		for y in range(y0, y1 + 1):
			for x in range(x0, x1 + 1):
				var code := int(terrain[y * w + x])
				if code > 0:
					drawables.append({"sort_y": float(y + 1) * TILE, "type": "obj", "x": x, "y": y, "data": {"kind": code}})
	for a in snap.get("animals", []):
		if not (a is Dictionary): continue
		var ax := int(a.get("x", 0)); var ay := int(a.get("y", 0))
		if ax < x0 - 1 or ax > x1 + 1 or ay < y0 - 1 or ay > y1 + 1:
			continue
		drawables.append({"sort_y": float(ay + 1) * TILE,
			"type": "animal", "data": a})
	var trade_v = snap.get("trade", {})
	if trade_v is Dictionary:
		var caravan_v = trade_v.get("caravan", null)
		if caravan_v is Dictionary:
			drawables.append({"sort_y": float(
				int(caravan_v.get("y", 0)) + 1) * TILE,
				"type": "caravan", "data": caravan_v})
	for hv in snap.get("hostiles", []):
		if not (hv is Dictionary): continue
		var hx := float(hv.get("x", 0)); var hy := float(hv.get("y", 0))
		if hx < x0 - 1 or hx > x1 + 1 or hy < y0 - 1 or hy > y1 + 1:
			continue
		drawables.append({"sort_y": (hy + 1.0) * TILE,
			"type": "hostile", "data": hv})
	for p in snap.get("pawns", []):
		if not (p is Dictionary): continue
		var pc := _pawn_world_pos(p)
		drawables.append({"sort_y": pc.y + 10.0, "type": "pawn", "data": p})
	drawables.sort_custom(func(a: Dictionary, b: Dictionary) -> bool:
		return float(a["sort_y"]) < float(b["sort_y"]))
	for d in drawables:
		match str(d["type"]):
			"obj": _draw_object_on(self, int(d["x"]), int(d["y"]), d["data"], false)
			"pawn": _draw_pawn(d["data"])
			"animal": _draw_animal(d["data"])
			"caravan": _draw_caravan(d["data"])
			"hostile": _draw_hostile(d["data"])

	# Burning objects: layered flames + dark smoke (tracked incrementally).
	for cell_v in burning_objs:
		var bcell: Vector2i = cell_v
		if bcell.x < x0 - 1 or bcell.x > x1 + 1 or bcell.y < y0 - 1 or bcell.y > y1 + 1: continue
		_draw_flames((float(bcell.x) + 0.5) * TILE, (float(bcell.y) + 0.82) * TILE,
			_tile_hash(bcell.x, bcell.y), 1.15)
		_draw_smoke_puffs((float(bcell.x) + 0.5) * TILE, (float(bcell.y) + 0.1) * TILE,
			_tile_hash(bcell.x, bcell.y), 1.25, true)

	# Layer 5a: Selected pawn target line
	var sel_p := _find_pawn(selected)
	if not sel_p.is_empty() and bool(sel_p.get("alive", true)):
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

	# Selected cell highlight (respect 2x2 big-tree / multi-tile footprint)
	if inspect_cell.x >= 0 and inspect_cell.y >= 0:
		var span := 1.0
		if obj_map.has(inspect_cell) and int((obj_map[inspect_cell] as Dictionary).get("footprint", 1)) >= 2:
			span = 2.0
		draw_rect(Rect2(inspect_cell.x * TILE, inspect_cell.y * TILE, TILE * span, TILE * span), Color(1.0, 0.88, 0.30, 0.92), false, 2.0)

	# Tool placement preview
	if tool_drag_active:
		var drect := _tool_drag_rect()
		var pcol := Color(0.96, 0.36, 0.36, 0.28) if tool_mode in ["erase", "cancel_designation"] else Color(0.32, 0.88, 0.44, 0.26)
		var border_col := pcol.lightened(0.35)
		border_col.a = 0.95
		var box_px := Rect2(drect.position.x * TILE, drect.position.y * TILE, drect.size.x * TILE, drect.size.y * TILE)
		draw_rect(box_px, pcol)
		draw_rect(box_px, border_col, false, 2.2)
		if tool_mode == "area" or tool_mode == "shrink" or (tool_mode == "blueprint" and tool_structure in ["stockpile", "growing", "dumping"]):
			for dy in range(drect.position.y, drect.position.y + drect.size.y):
				for dx in range(drect.position.x, drect.position.x + drect.size.x):
					var ok := _zone_cell_ok(Vector2i(dx, dy))
					draw_rect(Rect2(dx * TILE + 1, dy * TILE + 1, TILE - 2, TILE - 2), Color(0.43, 0.86, 0.47, 0.40) if ok else Color(0.90, 0.27, 0.27, 0.45))
		if tool_mode == "designate":
			for dy in range(drect.position.y, drect.position.y + drect.size.y):
				for dx in range(drect.position.x, drect.position.x + drect.size.x):
					var dc := Vector2i(dx, dy)
					if _cell_matches_designate(tool_designate_kind, dc):
						draw_rect(Rect2(dx * TILE + 2, dy * TILE + 2, TILE - 4, TILE - 4), Color(1.0, 0.88, 0.30, 0.35))
						draw_rect(Rect2(dx * TILE + 2, dy * TILE + 2, TILE - 4, TILE - 4), Color(1.0, 0.92, 0.48, 0.95), false, 1.6)
					elif tool_designate_kind == "gather" and _cell_is_regrowing_berry(dc):
						draw_rect(Rect2(dx * TILE + 2, dy * TILE + 2, TILE - 4, TILE - 4), Color(0.62, 0.48, 0.34, 0.24))
						draw_rect(Rect2(dx * TILE + 2, dy * TILE + 2, TILE - 4, TILE - 4), Color(0.76, 0.56, 0.36, 0.78), false, 1.3)
	elif tool_mode != "" and hover_cell.x >= 0 and hover_cell.y >= 0 and hover_cell.x < w and hover_cell.y < h:
		if tool_mode == "prefab":
			var pf := _find_prefab(tool_prefab)
			if not pf.is_empty():
				var pw := int(pf.get("w", 1)); var ph := int(pf.get("h", 1))
				var origin := _prefab_origin(hover_cell, pf, tool_prefab_rot)
				var cells = pf.get("cells", [])
				if cells is Array:
					for cl in cells:
						if not (cl is Dictionary): continue
						var rdx := int(cl.get("dx", 0)); var rdy := int(cl.get("dy", 0))
						var rot := posmod(tool_prefab_rot, 4)
						var rx := rdx; var ry := rdy
						if rot == 1: rx = ph - 1 - rdy; ry = rdx
						elif rot == 2: rx = pw - 1 - rdx; ry = ph - 1 - rdy
						elif rot == 3: rx = rdy; ry = pw - 1 - rdx
						var tx := origin.x + rx
						var ty := origin.y + ry
						draw_rect(Rect2(tx * TILE + 1, ty * TILE + 1, TILE - 2, TILE - 2), Color(0.32, 0.88, 0.44, 0.45))
						draw_rect(Rect2(tx * TILE + 1, ty * TILE + 1, TILE - 2, TILE - 2), Color(0.55, 1.0, 0.65, 0.9), false, 1.2)
		else:
			var pcol := Color(0.96, 0.36, 0.36, 0.40) if tool_mode in ["erase", "cancel_designation"] else Color(0.32, 0.88, 0.44, 0.40)
			draw_rect(Rect2(hover_cell.x * TILE, hover_cell.y * TILE, TILE, TILE), pcol)
			draw_rect(Rect2(hover_cell.x * TILE, hover_cell.y * TILE, TILE, TILE), pcol.lightened(0.3), false, 2.0)
	if perf_enabled:
		var _dms := float(Time.get_ticks_usec() - _perf_t0) / 1000.0
		perf_draw_ms = lerpf(perf_draw_ms, _dms, 0.1)
		perf_draw_max = maxf(perf_draw_max, _dms)
		perf_draws += 1

func _find_prefab(pf_id: String) -> Dictionary:
	var pfs = snap.get("prefabs", [])
	if pfs is Array:
		for pf in pfs:
			if pf is Dictionary and str(pf.get("id", "")) == pf_id:
				return pf
	return {}

func _prefab_origin(center_cell: Vector2i, pf: Dictionary, rot: int) -> Vector2i:
	var pw := int(pf.get("w", 1))
	var ph := int(pf.get("h", 1))
	var r := posmod(rot, 4)
	var rw := pw if (r % 2 == 0) else ph
	var rh := ph if (r % 2 == 0) else pw
	return Vector2i(center_cell.x - (rw >> 1), center_cell.y - (rh >> 1))

func _draw_speech_overlay() -> void:
	if snap.is_empty() or not cam or not ui_font:
		return
	var vp_size := get_viewport_rect().size
	var is_3d := _is_25d()
	var xform := get_viewport().get_canvas_transform()
	var font_sz := clampi(content_font_size, 12, 22)

	if is_3d:
		# Room labels
		var rooms = snap.get("rooms", [])
		if rooms is Array:
			for rm in rooms:
				if not (rm is Dictionary): continue
				var rk := str(rm.get("label_key", ""))
				if rk == "": continue
				var rpos := _world_2d_to_screen(Vector2(float(rm.get("cx", rm.get("x", 0))), float(rm.get("cy", rm.get("y", 0)))) * TILE, 0.05)
				if rpos.x < -80.0 or rpos.x > vp_size.x + 80.0 or rpos.y < -40.0 or rpos.y > vp_size.y + 40.0: continue
				var rlbl := I18n.room_name(rk)
				speech_overlay.draw_string_outline(ui_font, rpos + Vector2(-18, 0), rlbl, HORIZONTAL_ALIGNMENT_LEFT, -1, 12, 3, Color(0.14, 0.12, 0.10, 0.78))
				speech_overlay.draw_string(ui_font, rpos + Vector2(-18, 0), rlbl, HORIZONTAL_ALIGNMENT_LEFT, -1, 12, Color(0.95, 0.95, 0.85, 0.82))

		# Designations
		var desigs = snap.get("designations", [])
		if desigs is Array:
			for d in desigs:
				if not (d is Dictionary): continue
				var dk := str(d.get("kind", ""))
				if dk == "build": continue
				var dpos := _world_2d_to_screen(Vector2(float(d.get("x", 0)) + 0.5, float(d.get("y", 0)) + 0.5) * TILE, 0.78)
				if dpos.x < -30.0 or dpos.x > vp_size.x + 30.0 or dpos.y < -30.0 or dpos.y > vp_size.y + 30.0: continue
				var sym := I18n.designation_icon(dk)
				var scol := Color(1.0, 0.36, 0.36) if dk == "demolish" else Color(1.0, 0.92, 0.44)
				var br := Rect2(dpos.x - 10.0, dpos.y - 10.0, 20.0, 20.0)
				speech_overlay.draw_rect(br, Color(COL_CHARCOAL, 0.88))
				speech_overlay.draw_rect(br, scol, false, 1.4)
				var sw := ui_font.get_string_size(sym, HORIZONTAL_ALIGNMENT_LEFT, -1, 13).x
				var sp := Vector2(dpos.x - sw * 0.5, dpos.y + 5.0)
				speech_overlay.draw_string_outline(ui_font, sp, sym, HORIZONTAL_ALIGNMENT_LEFT, -1, 13, 3, Color(0.10, 0.08, 0.06, 0.95))
				speech_overlay.draw_string(ui_font, sp, sym, HORIZONTAL_ALIGNMENT_LEFT, -1, 13, scol)

		# Blueprint missing-material warning icon
		var ma = snap.get("material_alerts", [])
		if ma is Array and not ma.is_empty() and snap.get("blueprints") is Array:
			for bp in snap.get("blueprints"):
				if not (bp is Dictionary) or bool(bp.get("done", false)) or bool(bp.get("cancelled", false)): continue
				var bpos := _world_2d_to_screen(Vector2(float(bp.get("x", 0)) + 0.85, float(bp.get("y", 0)) + 0.25) * TILE, 0.45)
				if bpos.x < -30.0 or bpos.x > vp_size.x + 30.0 or bpos.y < -30.0 or bpos.y > vp_size.y + 30.0: continue
				speech_overlay.draw_string(ui_font, bpos, "!", HORIZONTAL_ALIGNMENT_LEFT, -1, 11, Color(1.0, 0.78, 0.24))

		# Ground item counts (micro LOD, fanned out matching 2.5D sub-tile positions)
		if cam.zoom.x >= 0.75 and snap.get("items") is Array:
			var grouped_ov := _group_items_by_cell(snap.get("items"))
			var base_ic_fs := clampi(content_font_size - 3, 9, 20)
			for cell_v in grouped_ov.keys():
				var cell: Vector2i = cell_v
				var cell_list: Array = grouped_ov[cell_v]
				var cnt_in_cell := cell_list.size()
				for si in range(cnt_in_cell):
					var it: Dictionary = cell_list[si]
					var lay := _item_slot_layout(si, cnt_in_cell)
					var off: Vector2 = lay["off"]
					var sc: float = lay["scale"]
					var ipos := _world_2d_to_screen(Vector2(float(cell.x) + 0.5 + off.x, float(cell.y) + 0.72 + off.y) * TILE, 0.18 * sc)
					if ipos.x < -30.0 or ipos.x > vp_size.x + 30.0 or ipos.y < -30.0 or ipos.y > vp_size.y + 30.0: continue
					var ic_fs := maxi(8, int(round(float(base_ic_fs) * (0.82 if cnt_in_cell > 4 else 1.0))))
					var itxt := str(int(it.get("count", 1)))
					speech_overlay.draw_string_outline(ui_font, ipos + Vector2(3, 8), itxt, HORIZONTAL_ALIGNMENT_LEFT, -1, ic_fs, 3, Color(0.14, 0.12, 0.10, 0.82))
					speech_overlay.draw_string(ui_font, ipos + Vector2(3, 8), itxt, HORIZONTAL_ALIGNMENT_LEFT, -1, ic_fs, Color.WHITE)

		# Animal designation badges (always visible) & species names (micro LOD / selected)
		if snap.get("animals") is Array:
			var afs := clampi(content_font_size - 3, 9, 20)
			for a in snap.get("animals"):
				if not (a is Dictionary): continue
				var aid := int(a.get("id", -1))
				var asp := str(a.get("species", ""))
				var av: Dictionary = _animal_visual_state("a" + str(a.get("id", asp)), float(a.get("x", 0)), float(a.get("y", 0)))
				var apos_v: Vector2 = av["pos"]
				var sc_a := _world_2d_to_screen(Vector2(apos_v.x + 0.5, apos_v.y + 0.88) * TILE, 0.05)
				if sc_a.x < -80.0 or sc_a.x > vp_size.x + 80.0 or sc_a.y < -60.0 or sc_a.y > vp_size.y + 60.0: continue
				var badge := ""
				if bool(a.get("hunt_designated", false)):
					badge += tr_key("ui.s0332")
				elif bool(a.get("slaughter_designated", false)):
					badge += tr_key("ui.s0333")
				if bool(a.get("tame_designated", false)):
					badge += tr_key("ui.s0331")
				elif bool(a.get("tamed", false)):
					badge += tr_key("ui.s0329") if bool(a.get("pet", false)) else tr_key("ui.s0330")
				if badge != "":
					var sc_top := _world_2d_to_screen(Vector2(apos_v.x + 0.5, apos_v.y + 0.88) * TILE, 1.05)
					speech_overlay.draw_string(ui_font, sc_top + Vector2(-8, -2), badge, HORIZONTAL_ALIGNMENT_LEFT, -1, 13, Color.WHITE)
				if cam.zoom.x >= 0.85 or aid == selected_animal_id:
					var anm := I18n.animal_name(asp)
					var anm_w := ui_font.get_string_size(anm, HORIZONTAL_ALIGNMENT_LEFT, -1, afs).x
					speech_overlay.draw_string_outline(ui_font, sc_a + Vector2(-anm_w * 0.5, 14), anm, HORIZONTAL_ALIGNMENT_LEFT, -1, afs, 3, Color(0.16, 0.13, 0.10, 0.85))
					speech_overlay.draw_string(ui_font, sc_a + Vector2(-anm_w * 0.5, 14), anm, HORIZONTAL_ALIGNMENT_LEFT, -1, afs, Color(1.0, 0.90, 0.58) if aid == selected_animal_id else COL_PAPER_TEXT)

		# Caravan label
		var trade_v = snap.get("trade", {})
		if trade_v is Dictionary and trade_v.get("caravan", null) is Dictionary:
			var cv: Dictionary = trade_v["caravan"]
			var cpos := _world_2d_to_screen(Vector2(float(cv.get("x", 0)) + 0.5, float(cv.get("y", 0)) + 0.65) * TILE, 1.55)
			if cpos.x > -80.0 and cpos.x < vp_size.x + 80.0 and cpos.y > -60.0 and cpos.y < vp_size.y + 60.0:
				var cfs := clampi(content_font_size - 2, 10, 22)
				speech_overlay.draw_string_outline(ui_font, cpos + Vector2(-16, 0), tr_key("ui.s0335"), HORIZONTAL_ALIGNMENT_LEFT, -1, cfs, 4, Color(0.16, 0.13, 0.10, 0.85))
				speech_overlay.draw_string(ui_font, cpos + Vector2(-16, 0), tr_key("ui.s0335"), HORIZONTAL_ALIGNMENT_LEFT, -1, cfs, COL_PAPER_TEXT)

		# Hostile labels & HP bars
		if snap.get("hostiles") is Array:
			var hfs := clampi(content_font_size - 2, 10, 22)
			for hv in snap.get("hostiles"):
				if not (hv is Dictionary): continue
				var halive := bool(hv.get("alive", true))
				var htop := _world_2d_to_screen(Vector2(float(hv.get("x", 0)) + 0.5, float(hv.get("y", 0)) + 0.55) * TILE, 1.65)
				if htop.x < -100.0 or htop.x > vp_size.x + 100.0 or htop.y < -80.0 or htop.y > vp_size.y + 80.0: continue
				var hnm := _hostile_name_text(hv)
				var hcov := _cover_pct(hv.get("cover", null))
				if hcov >= 0: hnm += tr_key("ui.s0337") % hcov
				var hnm_w := ui_font.get_string_size(hnm, HORIZONTAL_ALIGNMENT_LEFT, -1, hfs).x
				var hnm_p := htop + Vector2(-hnm_w * 0.5, -10.0)
				speech_overlay.draw_string_outline(ui_font, hnm_p, hnm, HORIZONTAL_ALIGNMENT_LEFT, -1, hfs, 4, Color(0.16, 0.10, 0.08, 0.9))
				speech_overlay.draw_string(ui_font, hnm_p, hnm, HORIZONTAL_ALIGNMENT_LEFT, -1, hfs, Color(1.0, 0.82, 0.74) if halive else COL_PAPER_TEXT)
				var frac := _hostile_hp_frac(hv)
				if halive and frac >= 0.0:
					var bw := 26.0
					speech_overlay.draw_rect(Rect2(htop.x - bw * 0.5 - 1, htop.y - 5, bw + 2, 6), Color(0.14, 0.10, 0.09, 0.85))
					var hcol := COL_VERMILION if frac < 0.35 else (Color(0.88, 0.55, 0.22) if frac < 0.7 else Color(0.78, 0.30, 0.24))
					speech_overlay.draw_rect(Rect2(htop.x - bw * 0.5, htop.y - 4, bw * frac, 4), hcol)

		# Pawn nameplates, job icons, mood bars
		for p in snap.get("pawns", []):
			if not (p is Dictionary): continue
			var alive := bool(p.get("alive", true))
			var away := bool(p.get("away", false))
			var wc := _pawn_world_pos(p)
			var head_sc := _world_2d_to_screen(wc + Vector2(0, TILE * 0.22), 1.65)
			var foot_sc := _world_2d_to_screen(wc + Vector2(0, TILE * 0.22), 0.0)
			if head_sc.x < -120.0 or head_sc.x > vp_size.x + 120.0 or head_sc.y < -80.0 or head_sc.y > vp_size.y + 120.0:
				continue
			if alive:
				var jv = p.get("job", null)
				var jicon := tr_key("ui.s0686") if away else I18n.action_icon("" if (jv == null or str(jv) == "") else str(jv))
				speech_overlay.draw_string(ui_font, head_sc + Vector2(10, 8), jicon, HORIZONTAL_ALIGNMENT_LEFT, -1, 11, Color.WHITE)
			var nm := str(p.get("name", "?"))
			var nm_w := ui_font.get_string_size(nm, HORIZONTAL_ALIGNMENT_LEFT, -1, content_font_size).x
			var nm_pos := Vector2(head_sc.x - nm_w * 0.5, head_sc.y - 4.0)
			var nm_col := Color(0.75, 0.70, 0.66, 0.82) if not alive else (Color(COL_PAPER_TEXT, 0.55) if away else COL_PAPER_TEXT)
			speech_overlay.draw_string_outline(ui_font, nm_pos, nm, HORIZONTAL_ALIGNMENT_LEFT, -1, content_font_size, 4, Color(0.16, 0.13, 0.10, 0.85))
			speech_overlay.draw_string(ui_font, nm_pos, nm, HORIZONTAL_ALIGNMENT_LEFT, -1, content_font_size, nm_col)
			if alive:
				var mood := clampf(float(p.get("mood", 50.0)) / 100.0, 0.0, 1.0)
				var bar_col := COL_MOSS if mood >= 0.55 else (Color(0.85, 0.62, 0.25) if mood >= 0.3 else COL_VERMILION)
				speech_overlay.draw_rect(Rect2(foot_sc.x - 10, foot_sc.y + 4, 20, 3), Color(0.18, 0.16, 0.14, 0.8))
				speech_overlay.draw_rect(Rect2(foot_sc.x - 10, foot_sc.y + 4, 20 * mood, 3), bar_col)
			else:
				speech_overlay.draw_string(ui_font, foot_sc + Vector2(-6, -2), "✕", HORIZONTAL_ALIGNMENT_LEFT, -1, 13, COL_VERMILION)

	for p in snap.get("pawns", []):
		if not (p is Dictionary): continue
		if not bool(p.get("alive", true)): continue
		var sp_v = p.get("speech", null)
		if not (sp_v is Dictionary): continue
		var sp_text := str(sp_v.get("text", ""))
		if sp_text == "": continue
		var world_c := _pawn_world_pos(p)
		var tail_tip: Vector2
		if is_3d:
			var sc_h := _world_2d_to_screen(world_c + Vector2(0, TILE * 0.22), 1.65)
			if sc_h.x < -160.0 or sc_h.x > vp_size.x + 160.0 or sc_h.y < -120.0 or sc_h.y > vp_size.y + 200.0:
				continue
			tail_tip = Vector2(sc_h.x, sc_h.y - ui_font.get_ascent(content_font_size) - 8.0)
		else:
			var screen_c := xform * world_c
			if screen_c.x < -160.0 or screen_c.x > vp_size.x + 160.0 or screen_c.y < -120.0 or screen_c.y > vp_size.y + 200.0:
				continue
			var world_name_top := Vector2(world_c.x, world_c.y - 12.0 - ui_font.get_ascent(content_font_size))
			tail_tip = (xform * world_name_top) + Vector2(0.0, -4.0)
		_draw_speech_bubble_overlay(speech_overlay, str(p.get("name", "")), sp_text, str(sp_v.get("source", "")), tail_tip, font_sz)

	if tool_drag_active:
		var drect := _tool_drag_rect()
		var lbl := tr_key("ui.s0688") % [drect.size.x, drect.size.y, drect.size.x * drect.size.y]
		if tool_mode == "designate":
			var hits := _count_drag_targets(drect)
			if tool_designate_kind == "gather":
				var reg := _count_regrowing_berries(drect)
				lbl = (tr_key("ui.s0689") % [drect.size.x, drect.size.y, hits, reg]) if reg > 0 \
					else (tr_key("ui.s0690") % [drect.size.x, drect.size.y, hits])
			else:
				lbl = tr_key("ui.s0690") % [drect.size.x, drect.size.y, hits]
		var end_wc := Vector2(float(drect.position.x + drect.size.x), float(drect.position.y + drect.size.y)) * TILE
		var sc_p := _world_2d_to_screen(end_wc, 0.1) if is_3d else (xform * end_wc)
		var lsz := maxi(12, ui_font_size - 1)
		var tw := ui_font.get_string_size(lbl, HORIZONTAL_ALIGNMENT_LEFT, -1, lsz).x
		var tag_r := Rect2(sc_p.x + 8.0, sc_p.y + 6.0, tw + 14.0, float(lsz) + 10.0)
		speech_overlay.draw_rect(tag_r, Color(COL_CHARCOAL, 0.92), true)
		speech_overlay.draw_rect(tag_r, COL_VERMILION if tool_mode in ["erase", "cancel_designation"] else Color(0.45, 0.92, 0.56), false, 1.4)
		speech_overlay.draw_string(ui_font, Vector2(tag_r.position.x + 7.0, tag_r.position.y + float(lsz) + 2.0), lbl, HORIZONTAL_ALIGNMENT_LEFT, -1, lsz, COL_PAPER_TEXT)

func _draw_speech_bubble_overlay(canvas: Control, speaker: String, text: String, source: String, tail_tip: Vector2, font_sz: int) -> void:
	var show_speaker := bool(settings.get("speech_show_speaker", false))
	var full := (speaker + "：" if (show_speaker and speaker != "") else "") + text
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
	var bg := Color(0.98, 0.93, 0.86, 0.96) if source == "ai" else Color(COL_WASHI, 0.95)
	var border := COL_VERMILION if source == "ai" else COL_WOOD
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
		canvas.draw_string(ui_font, pos, lines[i], HORIZONTAL_ALIGNMENT_LEFT, -1, font_sz, COL_INK)

func _is_wall_connect(x: int, y: int) -> bool:
	var v = obj_map.get(Vector2i(x, y), null)
	if v is Dictionary:
		var k := int(v.get("kind", 0))
		return k == 2 or k == 8
	return false

# Sprinkler (ObjKind 25): fields may be sprinkler_radius/active or
# radius/active; active defaults to powered and not broken.
func _sprinkler_state(obj: Dictionary) -> Dictionary:
	var radius := float(obj.get("sprinkler_radius",
		obj.get("radius", 3.0)))
	if radius <= 0.0:
		radius = 3.0
	var powered := bool(obj.get("powered", true))
	var broken := bool(obj.get("broken", false))
	var active_v = obj.get("sprinkler_active", obj.get("active", null))
	var active := bool(active_v) if active_v != null \
		else (powered and not broken)
	return {"radius": radius, "powered": powered,
		"broken": broken, "active": active and powered and not broken}

# Tree species names (Hu 2026-12-29): pine/cedar/bamboo/
# broadleaf/dead from core snapshot; footprint 2 = big tree.
func _tree_name(obj: Dictionary) -> String:
	var names := {"pine": tr_key("ui.s0691"), "cedar": tr_key("ui.s0692"), "bamboo": tr_key("ui.s0693"),
		"broadleaf": tr_key("ui.s0694"), "dead": tr_key("ui.s0695")}
	var nm := str(names.get(str(obj.get("species", "")), tr_key("ui.s0696")))
	if int(obj.get("footprint", 1)) >= 2:
		return tr_key("ui.s0697") + nm + "（2×2）"
	return nm

var _bridge_set_cache: Dictionary = {}
var _bridge_set_tick: int = -1
func _bridge_cells() -> Dictionary:  # T-WEB-112, rebuilt per tick
	var tick := int(snap.get("tick", -2))
	if tick != _bridge_set_tick:
		_bridge_set_tick = tick
		_bridge_set_cache = {}
		for o in snap.get("objects", []):
			if o is Dictionary and int(o.get("kind", 0)) == 42:
				_bridge_set_cache[Vector2i(int(o.get("x", 0)),
					int(o.get("y", 0)))] = true
	return _bridge_set_cache

func _draw_object(ox: int, oy: int, obj: Dictionary) -> void:
	_draw_object_on(self, ox, oy, obj, false)

func _draw_object_on(canvas: Node2D, ox: int, oy: int, obj: Dictionary, static_pass: bool = false) -> void:
	var kind := int(obj.get("kind", 0))
	var r := Rect2(ox * TILE, oy * TILE, TILE, TILE)
	var c := r.position + r.size * 0.5
	if kind not in [2, 5, 8, 42]:  # T-WEB-112 bridge has deck shadow
		if kind == 1 and int(obj.get("footprint", 1)) >= 2:
			_draw_ellipse_shadow_on(canvas, Vector2((ox + 1) * TILE,
				(oy + 2) * TILE - TILE * 0.12), TILE * 0.9, 0.30)
		else:
			_draw_ellipse_shadow_on(canvas, c + Vector2(0, TILE * 0.36), TILE * (0.46 if kind == 1 else 0.36), 0.30)
	if obj_textures.has(kind):
		var otex_2d: Texture2D = obj_textures[kind]
		# T-ART-06: same proportion table as web OBJ_SCALE
		var ow_sc: float = {3:1.85,4:1.45,6:1.3,9:1.25,10:0.95,
			11:1.55,12:1.0,13:1.55,14:1.35,15:1.15,16:1.45,
			18:1.35,19:1.6,20:1.35,22:1.25,23:1.0,24:1.8,
			25:0.75,26:0.9,27:1.15,28:1.05,29:1.85,30:0.95,
			31:1.15,32:0.85,33:1.1,34:1.1,35:1.2,36:0.85,
			37:1.55,38:1.5,39:2.35,40:1.9,41:1.45}.get(kind, 1.18)
		var oar := float(otex_2d.get_width()) / maxf(1.0, float(otex_2d.get_height()))
		var odw := TILE * ow_sc
		var odh := odw / oar
		canvas.draw_texture_rect(otex_2d, Rect2(c.x - odw * 0.5, r.position.y + TILE * 0.92 - odh, odw, odh), false)
		if kind == 13:
			_draw_tank_level_bar(canvas, r, obj)
		elif kind == 25:
			var st_o := _sprinkler_state(obj)
			if bool(st_o["active"]):
				var srad_o := float(st_o["radius"]) * TILE
				canvas.draw_circle(c, srad_o, Color(0.36, 0.68, 0.92, 0.10))
				canvas.draw_arc(c, srad_o, 0.0, TAU, 40, Color(0.36, 0.68, 0.92, 0.42), 1.5)
		elif kind in [12, 15, 22, 26] and (kind == 26 or _station_active(ox, oy) or float(obj.get("power_output", 0.0)) > 0.0):
			_draw_smoke_puffs(c.x, r.position.y + 2.0, _tile_hash(ox, oy), 0.65, kind == 22)
		return
	match kind:
		1: # Tree species (Hu 2026-12-29): pine 松 / cedar 杉 /
			# bamboo 竹叢 (multi-cell grove, per-cell culm cluster) /
			# broadleaf 闊葉 / dead 枯樹. Big tree footprint=2 is
			# drawn once at the anchor spanning the 2x2 block
			# (members skipped in the drawables loop).
			var th := _tile_hash(ox, oy)
			var species := str(obj.get("species", ""))
			if species == "":
				species = ["pine", "cedar", "broadleaf", "dead"][
					(ox * 31 + oy * 17) % 4]
			var big := int(obj.get("footprint", 1)) >= 2
			var sway := 0.0 if static_pass else (sin(elapsed_total / 0.95 + th * TAU) \
				* 2.2 * _wind_amt() \
				* (1.5 if species == "bamboo" \
					else 0.3 if species == "dead" else 1.0))
			var base := Vector2((ox + 1) * TILE, (oy + 2) * TILE) \
				if big else Vector2(c.x, r.position.y + TILE * 0.92)
			var ts := (0.88 + th * 0.30) * (1.8 if big else 1.0)
			var dark := Color(0.10, 0.30, 0.12)
			var mid := Color(0.16, 0.44, 0.18)
			var lite := Color(0.30, 0.60, 0.26)
			var sprite_key := ""
			if species == "pine":
				sprite_key = "pine"
			elif species == "cedar":
				sprite_key = "cedar"
			elif species == "broadleaf":
				sprite_key = "birch" if absi(ox * 13 + oy * 7) % 4 == 0 else "oak"
			elif species == "dead":
				sprite_key = "dead"
			elif species == "bamboo":
				sprite_key = "bamboo"
			if sprite_key != "" and tree_textures.has(sprite_key):
				var ttex: Texture2D = tree_textures[sprite_key]
				var sc_t := (1.8 if big else 1.0) * (0.90 + th * 0.20)
				var s_t := 2.6 * sc_t
				var ar := float(ttex.get_width()) / maxf(1.0, float(ttex.get_height()))
				var dw := TILE * s_t * minf(1.4, ar)
				var dh := dw / ar
				canvas.draw_texture_rect(ttex, Rect2(base.x - dw * 0.5 + sway, base.y - dh, dw, dh), false)
			elif species == "bamboo":
				# segmented culms + leaf sprays; neighbours merge
				for i in range(6):
					var hh := _tile_hash(ox * 7 + i, oy * 3)
					var ox2 := base.x + (hh - 0.5) * TILE * 0.85
					var top := base.y - TILE * (1.7 \
						+ _tile_hash(ox + i, oy * 11) * 0.9)
					var lean := sway * (0.5 + hh)
					canvas.draw_line(Vector2(ox2, base.y),
						Vector2(ox2 + lean, top),
						Color(0.37, 0.56, 0.24) if i % 2 == 0 \
							else Color(0.44, 0.64, 0.29),
						maxf(2.0, TILE * 0.07))
					for seg in range(1, 5):
						var sy2 := lerpf(base.y, top, float(seg) / 5.0)
						var sx2 := ox2 + lean * float(seg) / 5.0
						canvas.draw_line(Vector2(sx2 - TILE * 0.05, sy2),
							Vector2(sx2 + TILE * 0.05, sy2),
							Color(0.18, 0.29, 0.13, 0.85), 1.2)
					for lf in range(4):
						var ly := lerpf(base.y, top,
							0.62 + float(lf) * 0.1)
						var lx := ox2 + lean * (0.62 + float(lf) * 0.1)
						var dir := 1.0 if lf % 2 == 0 else -1.0
						canvas.draw_line(Vector2(lx, ly),
							Vector2(lx + dir * TILE * 0.34,
								ly + TILE * 0.03),
							Color(0.50, 0.71, 0.35), 1.6)
			elif species == "dead":
				var grey := Color(0.48, 0.45, 0.41)
				canvas.draw_line(base, base + Vector2(sway * 0.3,
					-TILE * 1.7 * ts), grey, maxf(2.5, TILE * 0.11 * ts))
				for br in [[0.0, -1.1, -0.55, -1.55],
						[0.0, -1.35, 0.5, -1.8],
						[-0.03, -1.6, -0.35, -2.05],
						[0.0, -0.8, 0.42, -1.15]]:
					canvas.draw_line(base + Vector2(br[0] * TILE * ts,
							br[1] * TILE * ts),
						base + Vector2(br[2] * TILE * ts + sway * 0.4,
							br[3] * TILE * ts),
						grey, maxf(1.6, TILE * 0.06 * ts))
			elif species == "cedar":
				# 杉木: tall narrow, drooping layered fronds
				canvas.draw_rect(Rect2(base.x - TILE * 0.05 * ts,
					base.y - TILE * 1.15 * ts, TILE * 0.1 * ts,
					TILE * 1.15 * ts), Color(0.42, 0.29, 0.20))
				for i in range(5):
					var fi := float(i)
					var fy: float = base.y - TILE * (0.55 + fi * 0.42) * ts
					var hw := TILE * (0.62 - fi * 0.1) * ts
					var cx2 := base.x + sway * (0.3 + fi * 0.18)
					canvas.draw_colored_polygon(PackedVector2Array([
						Vector2(cx2 - hw, fy),
						Vector2(cx2, fy + TILE * 0.34 * ts),
						Vector2(cx2 + hw, fy),
						Vector2(cx2, fy - TILE * 0.3 * ts)]),
						Color(0.14, 0.29, 0.18) if i % 2 == 0 \
							else Color(0.18, 0.36, 0.23))
				canvas.draw_colored_polygon(PackedVector2Array([
					base + Vector2(-TILE * 0.16 * ts + sway,
						-TILE * 2.35 * ts),
					base + Vector2(TILE * 0.16 * ts + sway,
						-TILE * 2.35 * ts),
					base + Vector2(sway, -TILE * 2.95 * ts)]),
					Color(0.21, 0.42, 0.26))
			else:
				# pine (stacked triangles) / broadleaf (round canopy)
				canvas.draw_rect(Rect2(base.x - 3.0 * ts,
					base.y - TILE * 0.55 * ts, 6.0 * ts,
					TILE * 0.55 * ts), Color(0.36, 0.24, 0.14))
				canvas.draw_line(base + Vector2(0, -TILE * 0.30 * ts),
					base + Vector2(-TILE * 0.22 * ts,
						-TILE * 0.62 * ts), Color(0.36, 0.24, 0.14), 3.0)
				canvas.draw_line(base + Vector2(0, -TILE * 0.38 * ts),
					base + Vector2(TILE * 0.20 * ts,
						-TILE * 0.70 * ts), Color(0.36, 0.24, 0.14), 3.0)
				if species == "pine":
					for i in range(3):
						var fi := float(i)
						var hw := TILE * (0.62 - fi * 0.16) * ts
						var yb := base.y - TILE * (0.42 + fi * 0.42) * ts
						var yt := yb - TILE * 0.78 * ts
						var cx3 := base.x + sway * (0.4 + fi * 0.35)
						canvas.draw_colored_polygon(PackedVector2Array([
							Vector2(cx3 - hw, yb),
							Vector2(cx3 + hw, yb),
							Vector2(cx3, yt)]),
							dark if i == 0 else mid)
						canvas.draw_line(Vector2(cx3, yt),
							Vector2(cx3 + hw * 0.55,
								yb - TILE * 0.06), lite, 2.0)
				else:  # broadleaf round canopy
					var cc := base + Vector2(sway, -TILE * 1.05 * ts)
					canvas.draw_circle(cc + Vector2(0, TILE * 0.18 * ts),
						TILE * 0.72 * ts, dark)
					canvas.draw_circle(cc, TILE * 0.66 * ts, mid)
					canvas.draw_circle(cc + Vector2(-TILE * 0.30 * ts,
						TILE * 0.10 * ts), TILE * 0.40 * ts, mid)
					canvas.draw_circle(cc + Vector2(TILE * 0.32 * ts,
						TILE * 0.08 * ts), TILE * 0.38 * ts, mid)
					canvas.draw_circle(cc + Vector2(-TILE * 0.18 * ts,
						-TILE * 0.22 * ts), TILE * 0.34 * ts, lite)
					canvas.draw_arc(cc, TILE * 0.66 * ts, PI * 0.9, PI * 1.9,
						18, dark, 2.0)
			if big:
				canvas.draw_rect(Rect2(ox * TILE + 1, oy * TILE + 1,
					TILE * 2 - 2, TILE * 2 - 2),
					Color(0.35, 0.29, 0.23, 0.35), false, 1.5)
		2: # Wall: thin runs by material + plank mitre corner
			# (T-WEB-66; was a full-tile rect with no plank at all)
			var mat := str(obj.get("material", "wood"))
			var wcol := Color(0.52, 0.38, 0.24)
			var top_col := Color(0.60, 0.48, 0.32)
			var th := 0.30
			if mat == "stone":
				wcol = Color(0.56, 0.56, 0.58); top_col = Color(0.64, 0.64, 0.67); th = 0.50
			elif mat == "metal":
				wcol = Color(0.42, 0.48, 0.54); top_col = Color(0.55, 0.62, 0.70); th = 0.40
			var a := (1.0 - th) * 0.5
			var b := (1.0 + th) * 0.5
			var n_ := _is_wall_connect(ox, oy - 1)
			var s_ := _is_wall_connect(ox, oy + 1)
			var w_ := _is_wall_connect(ox - 1, oy)
			var e_ := _is_wall_connect(ox + 1, oy)
			var o := r.position
			# continuous horizontal / vertical runs
			var runs: Array[Rect2] = []
			if e_ or w_ or (not n_ and not s_):
				runs.append(Rect2(o + Vector2((0.0 if w_ else a) * TILE, a * TILE),
					Vector2(((1.0 if e_ else b) - (0.0 if w_ else a)) * TILE, th * TILE)))
			if n_ or s_:
				runs.append(Rect2(o + Vector2(a * TILE, (0.0 if n_ else a) * TILE),
					Vector2(th * TILE, ((1.0 if s_ else b) - (0.0 if n_ else a)) * TILE)))
			for rr in runs:
				canvas.draw_rect(Rect2(rr.position + Vector2(0, TILE * 0.07), rr.size), Color(0, 0, 0, 0.30))
			for rr in runs:
				canvas.draw_rect(rr, wcol)
			# top face inset on exposed perpendicular sides only
			if e_ or w_ or (not n_ and not s_):
				canvas.draw_rect(Rect2(o + Vector2((0.0 if w_ else a) * TILE,
					(a + (0.0 if n_ else 0.04)) * TILE),
					Vector2(((1.0 if e_ else b) - (0.0 if w_ else a)) * TILE,
					(th - (0.0 if n_ else 0.04) - (0.0 if s_ else 0.04)) * TILE)), top_col)
			if n_ or s_:
				canvas.draw_rect(Rect2(o + Vector2((a + (0.0 if w_ else 0.04)) * TILE,
					(0.0 if n_ else a) * TILE),
					Vector2((th - (0.0 if w_ else 0.04) - (0.0 if e_ else 0.04)) * TILE,
					((1.0 if s_ else b) - (0.0 if n_ else a)) * TILE)), top_col)
			# plank grain per run, clipped by mitre diagonal at corners:
			# grain segments stop where the diagonal crosses their line.
			var corner := (e_ and s_ and not n_ and not w_) or (w_ and s_ and not n_ and not e_) \
				or (e_ and n_ and not s_ and not w_) or (w_ and n_ and not s_ and not e_)
			var grain := Color(0.27, 0.19, 0.09, 0.55) if mat == "wood" else wcol.darkened(0.35)
			if e_ or w_ or (not n_ and not s_):
				for f in [a + th * 0.3, b - th * 0.3]:
					var x0 := 0.0 if w_ else a
					var x1 := 1.0 if e_ else b
					if corner:
						# diagonal x at this grain y (mitre line)
						var dx_at: float = (a + (f - a)) if ((e_ and s_) or (w_ and n_)) else (b - (f - a))
						if e_ and not w_: x0 = maxf(x0, dx_at)
						if w_ and not e_: x1 = minf(x1, dx_at)
					canvas.draw_line(o + Vector2(x0, f) * TILE, o + Vector2(x1, f) * TILE, grain, 1.0)
			if n_ or s_:
				for f in [a + th * 0.3, b - th * 0.3]:
					var y0 := 0.0 if n_ else a
					var y1 := 1.0 if s_ else b
					if corner:
						var dy_at: float = (a + (f - a)) if ((e_ and s_) or (w_ and n_)) else (b - (f - a))
						if s_ and not n_: y0 = maxf(y0, dy_at)
						if n_ and not s_: y1 = minf(y1, dy_at)
					canvas.draw_line(o + Vector2(f, y0) * TILE, o + Vector2(f, y1) * TILE, grain, 1.0)
			if corner:
				var p1 := Vector2(a, a) if ((e_ and s_) or (w_ and n_)) else Vector2(b, a)
				var p2 := Vector2(b, b) if ((e_ and s_) or (w_ and n_)) else Vector2(a, b)
				canvas.draw_line(o + p1 * TILE, o + p2 * TILE, wcol.darkened(0.45), maxf(1.0, TILE * 0.045))
			var bcol := wcol.darkened(0.42)
			if not n_: canvas.draw_line(o + Vector2(a, a) * TILE, o + Vector2(b, a) * TILE, bcol, 1.5)
			if not s_: canvas.draw_line(o + Vector2(a, b) * TILE, o + Vector2(b, b) * TILE, bcol, 1.5)
			if not w_: canvas.draw_line(o + Vector2(a, a) * TILE, o + Vector2(a, b) * TILE, bcol, 1.5)
			if not e_: canvas.draw_line(o + Vector2(b, a) * TILE, o + Vector2(b, b) * TILE, bcol, 1.5)
		3: # Bed: top-down 0.85x1.5 tile, long axis north-south,
			# pillow at the north end (same geometry as web drawBed;
			# sleep sprite rotates to align with this axis).
			var bw := TILE * 0.85
			var bh := TILE * 1.5
			var bp := Vector2(c.x - bw * 0.5, r.position.y + TILE - bh)
			canvas.draw_rect(Rect2(bp + Vector2(1, 1.5), Vector2(bw, bh)), Color(0, 0, 0, 0.25))
			canvas.draw_rect(Rect2(bp, Vector2(bw, bh)), Color(0.42, 0.29, 0.18))  # frame
			canvas.draw_rect(Rect2(bp, Vector2(bw, TILE * 0.14)), Color(0.35, 0.24, 0.15))  # headboard
			var mp := bp + Vector2(TILE * 0.07, TILE * 0.06)
			var ms := Vector2(bw - TILE * 0.14, bh - TILE * 0.12)
			canvas.draw_rect(Rect2(mp, ms), Color(0.81, 0.78, 0.72))  # mattress
			canvas.draw_rect(Rect2(mp + Vector2(TILE * 0.05, TILE * 0.04),
				Vector2(ms.x - TILE * 0.1, TILE * 0.2)), Color(0.93, 0.90, 0.83))  # pillow
			canvas.draw_rect(Rect2(mp.x, mp.y + ms.y * 0.34, ms.x, ms.y * 0.66),
				Color(0.36, 0.49, 0.60))  # blanket
			canvas.draw_rect(Rect2(mp.x, mp.y + ms.y * 0.34, ms.x, TILE * 0.05),
				Color(1, 1, 1, 0.18))  # blanket fold
		4: # Workbench (tool slides + sparks while operating)
			canvas.draw_rect(r.grow(-2.5), Color(0.56, 0.36, 0.16))
			canvas.draw_rect(r.grow(-2.5), Color(0.28, 0.18, 0.08), false, 1.0)
			if _station_active(ox, oy):
				var slide := sin(elapsed_total / 0.13 + float(ox * 2 + oy)) * TILE * 0.14
				canvas.draw_rect(Rect2(c.x - TILE * 0.15 + slide, c.y - 2, TILE * 0.3, 3),
					Color(0.78, 0.80, 0.82))
				_draw_sparks(c.x + TILE * 0.12, c.y - 2, _tile_hash(ox, oy))
		5: # Legacy Stockpile
			canvas.draw_rect(r.grow(-1.0), Color(0.85, 0.72, 0.25, 0.25))
		6: # Terminal
			canvas.draw_rect(r.grow(-4.0), Color(0.22, 0.28, 0.34))
			canvas.draw_rect(Rect2(c - Vector2(6, 6), Vector2(12, 8)), Color(0.28, 0.86, 0.92))
		8: # Door (panel swings open when a pawn is near)
			var near := false
			for p in snap.get("pawns", []):
				if p is Dictionary and absi(int(p.get("x", -99)) - ox) \
						+ absi(int(p.get("y", -99)) - oy) <= 1:
					near = true
					break
			var dkey := "%d,%d" % [ox, oy]
			var open_amt := float(door_open.get(dkey, 0.0))
			open_amt = lerpf(open_amt, 1.0 if near else 0.0, 0.22)
			if absf(open_amt - (1.0 if near else 0.0)) < 0.02:
				open_amt = 1.0 if near else 0.0
			door_open[dkey] = open_amt
			canvas.draw_rect(Rect2(r.position.x, r.position.y, TILE, TILE * 0.18), Color(0.35, 0.27, 0.19))
			canvas.draw_rect(Rect2(r.position.x, r.position.y + TILE * 0.82, TILE, TILE * 0.18), Color(0.35, 0.27, 0.19))
			canvas.draw_rect(Rect2(r.position.x + TILE * 0.1, r.position.y + TILE * 0.18,
				TILE * 0.8, TILE * 0.64), Color(0, 0, 0, 0.18))
			var hinge := r.position + Vector2(TILE * 0.1, TILE * 0.18)
			canvas.draw_set_transform(hinge, -1.15 * open_amt, Vector2.ONE)
			var panel_h := TILE * 0.64 * (1.0 - open_amt * 0.78)
			canvas.draw_rect(Rect2(0, 0, TILE * 0.8, panel_h), Color(0.54, 0.41, 0.27))
			canvas.draw_rect(Rect2(0, 0, TILE * 0.8, panel_h), Color(0.25, 0.18, 0.10), false, 1.0)
			canvas.draw_circle(Vector2(TILE * 0.68, panel_h * 0.5), 1.8, Color(0.85, 0.78, 0.57))
			canvas.draw_set_transform(Vector2.ZERO, 0.0, Vector2.ONE)
		9: # Table
			canvas.draw_rect(r.grow(-3.0), Color(0.58, 0.42, 0.26))
		10: # Chair
			canvas.draw_rect(r.grow(-7.0), Color(0.50, 0.36, 0.22))
		11: # Lamp / lantern (warm glow via PointLight2D pool)
			canvas.draw_rect(Rect2(c.x - 4, c.y - 6, 8, 12), Color(0.35, 0.27, 0.20))
			canvas.draw_circle(c, 4.2, COL_WARM_LIGHT)
			canvas.draw_arc(c, 4.2, 0.0, TAU, 12, Color(0.55, 0.42, 0.24), 1.2)
		12: # Heater (flame flicker + smoke when powered)
			canvas.draw_rect(r.grow(-5.0), Color(0.76, 0.36, 0.20))
			canvas.draw_circle(c, 4.0, Color(1.0, 0.65, 0.25))
			if bool(obj.get("powered", true)):
				_draw_flames(c.x, c.y + TILE * 0.2, _tile_hash(ox, oy), 0.5)
				_draw_smoke_puffs(c.x, r.position.y + 2, _tile_hash(ox, oy), 0.7, false)
		13: # WaterTank
			canvas.draw_circle(c, TILE * 0.38, Color(0.28, 0.54, 0.72))
			canvas.draw_arc(c, TILE * 0.38, 0.0, TAU, 16, Color(0.72, 0.86, 0.96), 1.5)
			_draw_tank_level_bar(canvas, r, obj)
		14: # ResearchBench (screen flicker + scan while operating)
			canvas.draw_rect(r.grow(-2.5), Color(0.28, 0.34, 0.54))
			canvas.draw_rect(r.grow(-2.5), Color(0.18, 0.22, 0.34), false, 1.0)
			var r_active := _station_active(ox, oy)
			var flick := 0.85 + 0.15 * sin(elapsed_total * 11.0 + float(ox)) if r_active else 1.0
			canvas.draw_rect(Rect2(r.position.x + 6, r.position.y + 6, r.size.x - 12, 8),
				Color(0.42, 0.80, 0.96, flick))
			if r_active:
				var scan := fmod(elapsed_total / 1.4 + _tile_hash(ox, oy), 1.0)
				var sx: float = r.position.x + 6 + scan * (r.size.x - 12)
				canvas.draw_line(Vector2(sx, r.position.y + 6), Vector2(sx, r.position.y + 14),
					Color(0.9, 0.98, 1.0, 0.9), 1.6)
		15: # Stove (flames + smoke while operating; smoke particles
			# also pooled in _sync_smoke)
			canvas.draw_rect(r.grow(-2.5), Color(0.36, 0.38, 0.42))
			canvas.draw_rect(r.grow(-2.5), Color(0.20, 0.22, 0.25), false, 1.0)
			canvas.draw_circle(c + Vector2(0, 1), 5.0, Color(0.96, 0.46, 0.20))
			canvas.draw_circle(c + Vector2(0, 1), 2.5, Color(1.0, 0.82, 0.34))
			if _station_active(ox, oy):
				_draw_flames(c.x, c.y + TILE * 0.22, _tile_hash(ox, oy), 0.55)
				_draw_smoke_puffs(c.x + TILE * 0.35, r.position.y + 2,
					_tile_hash(ox, oy), 0.8, false)
		16: # CraftingBench (saw slides + sparks while operating)
			canvas.draw_rect(r.grow(-2.5), Color(0.58, 0.40, 0.20))
			canvas.draw_rect(r.grow(-2.5), Color(0.30, 0.20, 0.10), false, 1.0)
			var saw := sin(elapsed_total / 0.11 + float(ox * 3)) * TILE * 0.12 \
				if _station_active(ox, oy) else 0.0
			canvas.draw_rect(Rect2(r.position.x + 5 + saw, c.y - 2, r.size.x - 10, 4), Color(0.74, 0.78, 0.82))
			if saw != 0.0:
				_draw_sparks(c.x, c.y, _tile_hash(ox, oy))
		17: # BerryBush (gentle sway)
			var qty := int(obj.get("quantity", 1))
			var bsway := 0.0 if static_pass else (sin(elapsed_total / 0.95 + _tile_hash(ox, oy) * TAU) \
				* 1.1 * _wind_amt())
			if tree_textures.has("berry"):
				var btex: Texture2D = tree_textures["berry"]
				var bs := 1.25 if qty > 0 else 0.72
				var bar := float(btex.get_width()) / maxf(1.0, float(btex.get_height()))
				var bdw := TILE * bs * minf(1.4, bar)
				var bdh := bdw / bar
				var bmod := Color.WHITE if qty > 0 else Color(0.48, 0.56, 0.42, 0.85)
				canvas.draw_texture_rect(btex, Rect2(c.x - bdw * 0.5 + bsway, r.position.y + TILE - bdh, bdw, bdh), false, bmod)
			else:
				var rad := TILE * (0.46 if qty > 0 else 0.30)
				canvas.draw_circle(c + Vector2(bsway, 2), rad, Color(0.13, 0.34, 0.15) if qty > 0 else Color(0.24, 0.32, 0.18))
				canvas.draw_circle(c + Vector2(bsway - 3, -3), rad * 0.72, Color(0.20, 0.48, 0.22) if qty > 0 else Color(0.28, 0.36, 0.20))
				if qty > 0:
					for off in [Vector2(-7, -4), Vector2(6, -6), Vector2(0, 2), Vector2(-4, 6), Vector2(8, 4), Vector2(-9, 3)]:
						canvas.draw_circle(c + off + Vector2(bsway, 0), 3.0, Color(0.90, 0.22, 0.32))
		18: # Well
			canvas.draw_circle(c, TILE * 0.40, Color(0.52, 0.54, 0.58))
			canvas.draw_circle(c, TILE * 0.27, Color(0.16, 0.42, 0.68))
			canvas.draw_arc(c, TILE * 0.40, 0.0, TAU, 16, Color(0.76, 0.80, 0.84), 1.6)
		19: # SleepingBag: top-down 0.7x1.25 tile, pillow north
			# (same geometry as web drawSleepingBag).
			var gw := TILE * 1.18
			var gh := TILE * 1.85
			var gp := Vector2(c.x - gw * 0.5, r.position.y + TILE * 0.97 - gh)
			canvas.draw_rect(Rect2(gp + Vector2(1, 1), Vector2(gw, gh)), Color(0, 0, 0, 0.25))
			canvas.draw_rect(Rect2(gp, Vector2(gw, gh)), Color(0.48, 0.42, 0.29))
			canvas.draw_rect(Rect2(gp + Vector2(TILE * 0.06, TILE * 0.2),
				Vector2(gw - TILE * 0.12, gh - TILE * 0.26)), Color(0.56, 0.49, 0.35))
			canvas.draw_rect(Rect2(gp + Vector2(TILE * 0.1, TILE * 0.05),
				Vector2(gw - TILE * 0.2, TILE * 0.18)), Color(0.91, 0.88, 0.80))  # pillow
			canvas.draw_line(gp + Vector2(gw * 0.5, TILE * 0.24),
				gp + Vector2(gw * 0.5, gh - TILE * 0.08), Color(0.24, 0.18, 0.10, 0.6), 1.0)
		20: # SolarPanel
			var panel := Rect2(r.position + Vector2(2, 6), Vector2(TILE - 4, TILE - 12))
			canvas.draw_rect(panel, Color(0.16, 0.28, 0.48))
			canvas.draw_rect(panel, Color(0.55, 0.68, 0.88), false, 1.2)
			canvas.draw_line(panel.position + Vector2(panel.size.x * 0.33, 0), panel.position + Vector2(panel.size.x * 0.33, panel.size.y), Color(0.55, 0.68, 0.88, 0.7), 1.0)
			canvas.draw_line(panel.position + Vector2(panel.size.x * 0.66, 0), panel.position + Vector2(panel.size.x * 0.66, panel.size.y), Color(0.55, 0.68, 0.88, 0.7), 1.0)
		21: # WindTurbine
			canvas.draw_line(c + Vector2(0, 10), c + Vector2(0, -4), Color(0.55, 0.50, 0.44), 2.5)
			for bi in range(3):
				var ba := elapsed_total * 1.6 + float(bi) * TAU / 3.0 + _tile_hash(ox, oy) * TAU
				canvas.draw_line(c + Vector2(0, -4), c + Vector2(0, -4) + Vector2(cos(ba), sin(ba)) * 10.0, Color(0.88, 0.84, 0.76), 2.0)
			canvas.draw_circle(c + Vector2(0, -4), 2.2, COL_WOOD)
		22: # WoodGenerator (flame + dark smoke while producing)
			canvas.draw_rect(r.grow(-4.0), Color(0.42, 0.36, 0.30))
			canvas.draw_rect(Rect2(c.x + 3, r.position.y + 2, 5, 9), Color(0.30, 0.26, 0.22))
			canvas.draw_circle(c + Vector2(-3, 2), 3.2, Color(1.0, 0.65, 0.25))
			if float(obj.get("power_output", 0.0)) > 0.0:
				_draw_flames(c.x - 3, c.y + TILE * 0.2, _tile_hash(ox, oy), 0.45)
				_draw_smoke_puffs(c.x + 5, r.position.y + 2, _tile_hash(ox, oy), 0.85, true)
		23: # Battery
			canvas.draw_rect(r.grow(-5.0), Color(0.30, 0.42, 0.34))
			canvas.draw_string(ui_font, c + Vector2(-4, 5), tr_key("ui.s0698"), HORIZONTAL_ALIGNMENT_LEFT, -1, 13, COL_WARM_LIGHT)
		24: # Relay
			canvas.draw_line(c + Vector2(0, 10), c + Vector2(0, -8), Color(0.45, 0.40, 0.34), 2.0)
			canvas.draw_arc(c + Vector2(0, -8), 6.0, -2.4, -0.7, 10, COL_VERMILION, 1.6)
			canvas.draw_circle(c + Vector2(0, -8), 2.0, COL_VERMILION)
		25: # Sprinkler: pipe + rotating head; water arcs + radius when on
			var st := _sprinkler_state(obj)
			var srad := float(st["radius"]) * TILE
			if bool(st["active"]):
				canvas.draw_circle(c, srad, Color(0.36, 0.68, 0.92, 0.10))
				canvas.draw_arc(c, srad, 0.0, TAU, 40,
					Color(0.36, 0.68, 0.92, 0.45), 1.5)
				# Rotating spray arms with droplet arcs.
				for arm in range(3):
					var base_a := elapsed_total * 1.4 \
						+ float(arm) * TAU / 3.0 + _tile_hash(ox, oy) * TAU
					for step_i in range(1, 7):
						var frac := float(step_i) / 6.0
						var da := base_a - frac * 0.55
						var dp := c + Vector2(cos(da), sin(da)) \
							* srad * frac + Vector2(0, -6.0 * sin(frac * PI))
						canvas.draw_circle(dp, 2.0 - frac * 0.8,
							Color(0.55, 0.82, 0.98, 0.75 - frac * 0.35))
			canvas.draw_line(c + Vector2(0, 10), c + Vector2(0, -2),
				Color(0.45, 0.50, 0.54), 3.0)
			canvas.draw_rect(Rect2(c + Vector2(-6, 8), Vector2(12, 4)),
				Color(0.36, 0.42, 0.46))
			var head_col := Color(0.30, 0.62, 0.86) if bool(st["active"]) \
				else Color(0.55, 0.55, 0.55)
			canvas.draw_circle(c + Vector2(0, -4), 4.5, head_col)
			canvas.draw_arc(c + Vector2(0, -4), 4.5, 0.0, TAU, 14,
				head_col.darkened(0.4), 1.2)
			if bool(st["broken"]):
				canvas.draw_string(ui_font, c + Vector2(6, -8), "!",
					HORIZONTAL_ALIGNMENT_LEFT, -1, 13, COL_VERMILION)
			elif not bool(st["powered"]):
				canvas.draw_string(ui_font, c + Vector2(6, -8), tr_key("ui.s0699"),
					HORIZONTAL_ALIGNMENT_LEFT, -1, 11, Color.WHITE)
		26: # Campfire: stone ring, crossed logs, warm glowing flames + smoke
			for si in range(8):
				var sa := float(si) * TAU / 8.0
				var sp := c + Vector2(cos(sa), sin(sa)) * 9.5
				canvas.draw_circle(sp, 3.0, Color(0.46, 0.44, 0.40))
				canvas.draw_arc(sp, 3.0, 0.0, TAU, 8, Color(0.28, 0.26, 0.24), 0.9)
			canvas.draw_line(c + Vector2(-7, -4), c + Vector2(7, 4), Color(0.42, 0.27, 0.14), 3.2)
			canvas.draw_line(c + Vector2(-7, 4), c + Vector2(7, -4), Color(0.36, 0.23, 0.12), 3.2)
			canvas.draw_circle(c, 5.2, Color(0.98, 0.48, 0.16, 0.85))
			canvas.draw_circle(c, 2.8, Color(1.0, 0.84, 0.36, 0.95))
			_draw_flames(c.x, c.y + 2.0, _tile_hash(ox, oy), 0.72)
			_draw_smoke_puffs(c.x, r.position.y + 3.0, _tile_hash(ox, oy), 0.65, false)
		27: # ChessTable: wood table + 4x4 checkered board
			canvas.draw_rect(r.grow(-3.0), Color(0.56, 0.40, 0.24))
			canvas.draw_rect(r.grow(-3.0), Color(0.32, 0.22, 0.12), false, 1.2)
			var board := r.grow(-6.5)
			var cell_s := board.size / 4.0
			for bi in range(4):
				for bj in range(4):
					var sq := Rect2(board.position + Vector2(float(bi) * cell_s.x, float(bj) * cell_s.y), cell_s)
					var light := (bi + bj) % 2 == 0
					canvas.draw_rect(sq, Color(0.93, 0.89, 0.78) if light else Color(0.24, 0.21, 0.19))
		31: # Sandbag: stacked bag rows (program-drawn, PNG pending)
			for row_i in range(3):
				for bag_i in range(3 - (1 if row_i == 2 else 0)):
					var bx := r.position.x + TILE * (0.08 + float(bag_i) * 0.3 + (0.15 if row_i == 2 else 0.0))
					var by := r.position.y + TILE * (0.62 - float(row_i) * 0.2)
					canvas.draw_rect(Rect2(bx, by, TILE * 0.3, TILE * 0.2), [Color(0.63, 0.55, 0.38), Color(0.56, 0.48, 0.33), Color(0.70, 0.61, 0.43)][(row_i + bag_i) % 3])
					canvas.draw_rect(Rect2(bx, by, TILE * 0.3, TILE * 0.2), Color(0.24, 0.18, 0.10, 0.5), false, 1.0)
		32: # Trap: steel jaw ring, red when armed
			var armed := bool(obj.get("armed", true))
			var jaw := Color(0.78, 0.80, 0.82) if armed else Color(0.42, 0.44, 0.46)
			canvas.draw_arc(c + Vector2(0, 2), TILE * 0.3, 0.0, TAU, 24, jaw, 2.5)
			for ti in range(8):
				var ta := float(ti) * TAU / 8.0
				canvas.draw_line(c + Vector2(cos(ta), sin(ta)) * TILE * 0.3 + Vector2(0, 2), c + Vector2(cos(ta), sin(ta)) * TILE * 0.4 + Vector2(0, 2), jaw, 2.0)
			canvas.draw_circle(c + Vector2(0, 2), 3.0, Color(0.90, 0.28, 0.30) if armed else Color(0.33, 0.33, 0.33))
		33: # Turret: base + dome + barrel, ammo readout
			var ton: bool = obj.get("powered", true) != false
			canvas.draw_rect(Rect2(r.position + Vector2(TILE * 0.22, TILE * 0.55), Vector2(TILE * 0.56, TILE * 0.32)), Color(0.29, 0.31, 0.34))
			canvas.draw_circle(c + Vector2(0, -1), TILE * 0.26, Color(0.37, 0.41, 0.45) if ton else Color(0.24, 0.25, 0.27))
			canvas.draw_line(c + Vector2(0, -1), r.position + Vector2(TILE * 0.92, TILE * 0.3), Color(0.17, 0.18, 0.20), 4.0)
			canvas.draw_circle(c + Vector2(0, -1), 3.0, Color(1.0, 0.84, 0.36) if ton else Color(0.4, 0.4, 0.4))
			canvas.draw_string(ui_font, c + Vector2(-8, TILE * 0.48), str(int(obj.get("ammo", 0))), HORIZONTAL_ALIGNMENT_LEFT, -1, 11, Color.WHITE)
		39: # Tent: canvas triangle + door flap
			canvas.draw_colored_polygon(PackedVector2Array([
				r.position + Vector2(TILE * 0.06, TILE * 0.92),
				r.position + Vector2(TILE * 0.5, TILE * 0.1),
				r.position + Vector2(TILE * 0.94, TILE * 0.92)]),
				Color(0.54, 0.48, 0.32))
			canvas.draw_colored_polygon(PackedVector2Array([
				r.position + Vector2(TILE * 0.38, TILE * 0.92),
				r.position + Vector2(TILE * 0.5, TILE * 0.48),
				r.position + Vector2(TILE * 0.62, TILE * 0.92)]),
				Color(0.29, 0.24, 0.16))
		34, 35, 36, 37, 38, 40, 41:
			var fm_col: Color = {34: Color(0.49, 0.55, 0.59),
				35: Color(0.60, 0.54, 0.41), 36: Color(0.42, 0.45, 0.49),
				37: Color(0.69, 0.42, 0.29), 38: Color(0.36, 0.42, 0.48),
				40: Color(0.42, 0.50, 0.58),
				41: Color(0.38, 0.42, 0.46)}[kind]
			canvas.draw_rect(r.grow(-TILE * 0.14), fm_col)
			canvas.draw_rect(r.grow(-TILE * 0.14),
				Color(0.16, 0.14, 0.12, 0.6), false, 1.5)
		42:  # T-WEB-112 bridge: plank deck + rails, axis from
			# neighbouring bridge/land connectivity; deck narrower
			# than the tile so water shows underneath at the sides
			var bset := _bridge_cells()
			var terr: Array = snap.get("terrain", []) \
				if snap.get("terrain") is Array else []
			var mw := int(snap.get("w", 0))
			var mh := int(snap.get("h", 0))
			var ew := 0
			var ns := 0
			if bset.has(Vector2i(ox - 1, oy)): ew += 2
			if bset.has(Vector2i(ox + 1, oy)): ew += 2
			if bset.has(Vector2i(ox, oy - 1)): ns += 2
			if bset.has(Vector2i(ox, oy + 1)): ns += 2
			for d in [Vector2i(-1, 0), Vector2i(1, 0),
					Vector2i(0, -1), Vector2i(0, 1)]:
				if not _is_water(_terrain_at(terr, mw, mh,
						ox + d.x, oy + d.y, 0)):
					if d.x != 0: ew += 1
					else: ns += 1
			var axis := Vector2.RIGHT if ew >= ns else Vector2.DOWN
			var perp := Vector2(-axis.y, axis.x)
			var pt := func(u: float, v: float) -> Vector2:
				return c + (axis * u + perp * v) * TILE
			canvas.draw_colored_polygon(PackedVector2Array([
				pt.call(-0.52, -0.23), pt.call(0.52, -0.23),
				pt.call(0.52, 0.43), pt.call(-0.52, 0.43)]),
				Color(0.08, 0.12, 0.15, 0.35))
			canvas.draw_colored_polygon(PackedVector2Array([
				pt.call(-0.52, -0.36), pt.call(0.52, -0.36),
				pt.call(0.52, 0.36), pt.call(-0.52, 0.36)]),
				Color(0.60, 0.46, 0.28))
			for i in range(-2, 3):
				var u := float(i) * 0.21
				canvas.draw_line(pt.call(u, -0.36), pt.call(u, 0.36),
					Color(0.35, 0.25, 0.14, 0.75),
					maxf(1.0, TILE * 0.035))
			for v in [-0.365, 0.365]:
				canvas.draw_line(pt.call(-0.52, v), pt.call(0.52, v),
					Color(0.49, 0.36, 0.20), maxf(1.5, TILE * 0.07))
			for v in [-0.44, 0.44]:
				canvas.draw_line(pt.call(-0.52, v), pt.call(0.52, v),
					Color(0.42, 0.31, 0.16), maxf(1.4, TILE * 0.06), true)
				for u in [-0.46, -0.16, 0.16, 0.46]:
					canvas.draw_circle(pt.call(u, v),
						maxf(1.4, TILE * 0.055), Color(0.36, 0.26, 0.15))
		_:
			canvas.draw_rect(r.grow(-4.0), Color(0.62, 0.56, 0.48))

# ---- Right-Click Context Menu ----
func _hide_ctx_menu() -> void:
	if ctx_menu_panel:
		ctx_menu_panel.visible = false

func _show_ctx_menu(title: String, items: Array, screen_pos: Vector2) -> void:
	if not ctx_menu_panel or not ctx_menu_box or items.is_empty():
		return
	for ch in ctx_menu_box.get_children():
		ch.queue_free()
	var hdr := Label.new()
	hdr.text = title
	hdr.add_theme_font_size_override("font_size", maxi(11, ui_font_size - 2))
	hdr.add_theme_color_override("font_color", COL_MUTED)
	ctx_menu_box.add_child(hdr)
	ctx_menu_box.add_child(HSeparator.new())
	for entry in items:
		if not (entry is Dictionary):
			continue
		var b := Button.new()
		b.text = str(entry.get("label", ""))
		b.alignment = HORIZONTAL_ALIGNMENT_LEFT
		b.focus_mode = Control.FOCUS_NONE
		b.disabled = bool(entry.get("disabled", false))
		b.custom_minimum_size = Vector2(180, 0)
		var cb = entry.get("fn", Callable())
		b.pressed.connect(func() -> void:
			_hide_ctx_menu()
			if cb is Callable and cb.is_valid():
				cb.call())
		ctx_menu_box.add_child(b)
	ctx_menu_panel.visible = true
	ctx_menu_panel.reset_size()
	ctx_menu_panel.move_to_front()
	var vp := get_viewport_rect().size
	var est_w := maxf(210.0, ctx_menu_panel.size.x)
	var est_h := maxf(48.0 + float(items.size()) * 36.0, ctx_menu_panel.size.y)
	ctx_menu_panel.position = Vector2(
		clampf(screen_pos.x, 4.0, maxf(4.0, vp.x - est_w - 4.0)),
		clampf(screen_pos.y, 4.0, maxf(4.0, vp.y - est_h - 4.0)))
	call_deferred("_clamp_ctx_menu_pos")

func _clamp_ctx_menu_pos() -> void:
	if not ctx_menu_panel or not ctx_menu_panel.visible:
		return
	var vp := get_viewport_rect().size
	var sz := ctx_menu_panel.size
	ctx_menu_panel.position = Vector2(
		clampf(ctx_menu_panel.position.x, 4.0, maxf(4.0, vp.x - sz.x - 4.0)),
		clampf(ctx_menu_panel.position.y, 4.0, maxf(4.0, vp.y - sz.y - 4.0)))

func _on_world_right_click(screen_pos: Vector2, wpos: Vector2, queue: bool) -> void:
	var w := int(snap.get("w", 0))
	var h := int(snap.get("h", 0))
	var ground_gx := int(floor(wpos.x / TILE))
	var ground_gy := int(floor(wpos.y / TILE))
	if w <= 0 or h <= 0 or ground_gx < 0 or ground_gy < 0 or ground_gx >= w or ground_gy >= h:
		return
	var cell := _pick_visual_cell(screen_pos, wpos)
	var gx := cell.x
	var gy := cell.y
	var sel_p := _find_pawn(selected)
	var has_active_pawn := (not sel_p.is_empty()) and bool(sel_p.get("alive", true)) and (not bool(sel_p.get("away", false)))
	var who := "（%s%s）" % [str(sel_p.get("name", "")).get_slice("（", 0), tr_key("ui.s0700") if queue else ""] if has_active_pawn else ""
	var send_goto := func() -> void:
		if not has_active_pawn:
			return
		if queue:
			_send_json_line({"type": "prioritize", "pawn_id": selected, "kind": "goto", "x": ground_gx, "y": ground_gy, "queue": true})
			_show_toast(tr_key("ui.s0701") % [ground_gx, ground_gy])
		else:
			_send_json_line({"type": "goto", "pawn_id": selected, "x": ground_gx, "y": ground_gy})
			_show_toast(tr_key("ui.s0702") % [ground_gx, ground_gy])
	var send_prio := func(kind: String, action_id: String = "") -> void:
		_send_json_line({"type": "prioritize", "pawn_id": selected, "kind": kind, "action_id": action_id, "x": gx, "y": gy, "queue": queue})
	var send_desig := func(kind: String) -> void:
		_send_json_line({"type": "designate", "kind": kind, "x": gx, "y": gy})

	# 1. Hostile hit
	var best_hostile: Dictionary = {}
	var best_hdist := TILE * 0.9
	for hv in snap.get("hostiles", []):
		if not (hv is Dictionary) or not bool(hv.get("alive", true)):
			continue
		var hc := Vector2(float(hv.get("x", 0)) + 0.5, float(hv.get("y", 0)) + 0.55) * TILE
		var hd := wpos.distance_to(hc)
		if hd < best_hdist:
			best_hdist = hd
			best_hostile = hv
	if not best_hostile.is_empty():
		var hid := int(best_hostile.get("id", -1))
		if hid >= 0 and has_active_pawn:
			targeted_hostile_id = hid
			_send_json_line({"type": "combat", "op": "attack", "pawn_id": selected, "hostile_id": hid, "target_id": hid, "x": int(best_hostile.get("x", gx)), "y": int(best_hostile.get("y", gy))})
			_show_toast(tr_key("ui.s0703") % [str(sel_p.get("name", "?")), _hostile_name_text(best_hostile)])
		else:
			_show_ctx_menu("%s (%d,%d)" % [_hostile_name_text(best_hostile), gx, gy], [
				{"label": tr_key("ui.s0704"), "disabled": true},
				{"label": tr_key("ui.s0705"), "fn": func() -> void: inspect_cell = cell; hud_dirty = true; queue_redraw()},
			], screen_pos)
		return

	# 2. Pawn hit
	var best_pid := -1
	var best_pdist := TILE * 0.85
	var hit_pawn: Dictionary = {}
	for p in snap.get("pawns", []):
		if not (p is Dictionary): continue
		var d := wpos.distance_to(_pawn_world_pos(p))
		if d < best_pdist:
			best_pdist = d
			best_pid = int(p.get("id", -1))
			hit_pawn = p
	if best_pid >= 0:
		var has_job := hit_pawn.get("job", null) != null and str(hit_pawn.get("job", "")) != ""
		var has_dir := hit_pawn.get("direction", null) is Dictionary
		var pawn_items: Array = [
			{"label": tr_key("ui.s0706"), "fn": func() -> void: selected = best_pid; selected_animal_id = -1; inspect_cell = Vector2i(-1, -1); hud_dirty = true; queue_redraw()},
			{"label": tr_key("ui.s0707"), "fn": func() -> void: selected = best_pid; selected_animal_id = -1; inspect_cell = Vector2i(-1, -1); follow_selected = true; hud_dirty = true; queue_redraw()},
			{"label": tr_key("ui.s0708"), "disabled": not has_job, "fn": func() -> void: _send_json_line({"type": "cancel_job", "pawn_id": best_pid})},
		]
		if _l3_enabled():
			pawn_items.append({"label": tr_key("ui.s0709"), "disabled": not has_dir, "fn": func() -> void: _send_json_line({"type": "clear_direction", "pawn_id": best_pid})})
		_show_ctx_menu(str(hit_pawn.get("name", "?")), pawn_items, screen_pos)
		return

	# 2b. Animal hit
	var hit_animal := _hit_test_animal(wpos)
	if not hit_animal.is_empty():
		var aid := int(hit_animal.get("id", -1))
		var asp := str(hit_animal.get("species", ""))
		var anm := "%s #%d" % [I18n.animal_name(asp), aid]
		var tamed := bool(hit_animal.get("tamed", false))
		var hunt_des := bool(hit_animal.get("hunt_designated", false))
		var tame_des := bool(hit_animal.get("tame_designated", false))
		var slaughter_des := bool(hit_animal.get("slaughter_designated", false))
		var aitems: Array = [
			{"label": tr_key("ui.s0710"), "fn": func() -> void: selected_animal_id = aid; selected = -1; follow_selected = false; inspect_cell = Vector2i(-1, -1); hud_dirty = true; queue_redraw()},
		]
		if tamed:
			if has_active_pawn and not slaughter_des:
				aitems.append({"label": tr_key("ui.s0711") % str(sel_p.get("name", "")).get_slice("（", 0), "fn": func() -> void: _cmd_animal(aid, "designate_slaughter", tr_key("ui.s0712") % [str(sel_p.get("name", "")).get_slice("（", 0), anm], "core:slaughter")})
			if slaughter_des:
				aitems.append({"label": tr_key("ui.s0174"), "fn": func() -> void: _cmd_animal(aid, "cancel_slaughter", tr_key("ui.s0629"))})
			else:
				aitems.append({"label": tr_key("ui.s0175"), "fn": func() -> void: _cmd_animal(aid, "designate_slaughter", tr_key("ui.s0713") + anm)})
			aitems.append({"label": tr_key("ui.s0176"), "fn": func() -> void: _cmd_animal(aid, "release", tr_key("ui.s0714") + anm)})
		else:
			if has_active_pawn and not hunt_des:
				aitems.append({"label": tr_key("ui.s0715") % str(sel_p.get("name", "")).get_slice("（", 0), "fn": func() -> void: _cmd_animal(aid, "designate_hunt", tr_key("ui.s0716") % [str(sel_p.get("name", "")).get_slice("（", 0), anm], "core:hunt")})
			if hunt_des:
				aitems.append({"label": tr_key("ui.s0632"), "fn": func() -> void: _cmd_animal(aid, "cancel_hunt", tr_key("ui.s0633"))})
			else:
				aitems.append({"label": tr_key("ui.s0717"), "fn": func() -> void: _cmd_animal(aid, "designate_hunt", tr_key("ui.s0718") + anm)})
			if has_active_pawn and not tame_des:
				aitems.append({"label": tr_key("ui.s0719") % str(sel_p.get("name", "")).get_slice("（", 0), "fn": func() -> void: _cmd_animal(aid, "designate_tame", tr_key("ui.s0720") % [str(sel_p.get("name", "")).get_slice("（", 0), anm], "core:tame")})
			if tame_des:
				aitems.append({"label": tr_key("ui.s0182"), "fn": func() -> void: _cmd_animal(aid, "cancel_tame", tr_key("ui.s0636"))})
			else:
				aitems.append({"label": tr_key("ui.s0183"), "fn": func() -> void: _cmd_animal(aid, "designate_tame", tr_key("ui.s0721") + anm)})
		if has_active_pawn:
			aitems.append({"label": tr_key("ui.s0722") + who, "fn": send_goto})
		_show_ctx_menu("%s（%s）" % [anm, tr_key("ui.s0548") if tamed else tr_key("ui.s0058")], aitems, screen_pos)
		return

	# 3. Pending blueprint
	if bp_map.has(cell):
		var bp: Dictionary = bp_map[cell]
		var bitems: Array = [
			{"label": tr_key("ui.s0723"), "fn": func() -> void: inspect_cell = cell; hud_dirty = true; queue_redraw()},
		]
		if has_active_pawn:
			bitems.append({"label": tr_key("ui.s0724") + who, "fn": func() -> void: send_prio.call("build")})
		bitems.append({"label": tr_key("ui.s0645"), "fn": func() -> void: _send_json_line({"type": "cancel_blueprint", "x": gx, "y": gy})})
		if has_active_pawn:
			bitems.append({"label": tr_key("ui.s0722") + who, "fn": send_goto})
		_show_ctx_menu(tr_key("ui.s0725") % [I18n.structure_name(str(bp.get("structure", ""))), gx, gy], bitems, screen_pos)
		return

	# 4. Resource node
	var res_hit: Dictionary = {}
	var res_arr = snap.get("resources", [])
	if res_arr is Array:
		for rv in res_arr:
			if rv is Dictionary and int(floor(float(rv.get("x", -999)))) == gx and int(floor(float(rv.get("y", -999)))) == gy:
				res_hit = rv
				break
	if not res_hit.is_empty():
		var rkind := str(res_hit.get("kind", "scrap"))
		var ritems: Array = [
			{"label": tr_key("ui.s0726"), "fn": func() -> void: inspect_cell = cell; hud_dirty = true; queue_redraw()},
		]
		if has_active_pawn:
			ritems.append({"label": tr_key("ui.s0727") + who, "fn": func() -> void: send_prio.call("mine")})
		else:
			ritems.append({"label": tr_key("ui.s0728"), "fn": func() -> void: send_desig.call("mine")})
		if has_active_pawn:
			ritems.append({"label": tr_key("ui.s0722") + who, "fn": send_goto})
		_show_ctx_menu("%s (%d,%d)" % [I18n.item_name(rkind), gx, gy], ritems, screen_pos)
		return

	# 5. Object at cell
	if obj_map.has(cell):
		var o: Dictionary = obj_map[cell]
		var ok := int(o.get("kind", 0))
		var oitems: Array = [
			{"label": tr_key("ui.s0729"), "fn": func() -> void: inspect_cell = cell; hud_dirty = true; queue_redraw()},
		]
		if bool(o.get("burning", false)) and has_active_pawn:
			oitems.append({"label": tr_key("ui.s0730") + who, "fn": func() -> void: send_prio.call("", "core:extinguish")})
		if bool(o.get("broken", false)) and has_active_pawn:
			oitems.append({"label": tr_key("ui.s0731") + who, "fn": func() -> void: send_prio.call("", "core:repair_object")})
		if ok == 1:
			oitems.append({"label": (tr_key("ui.s0732") + who) if has_active_pawn else tr_key("ui.s0733"), "fn": func() -> void: if has_active_pawn: send_prio.call("chop") else: send_desig.call("chop")})
		elif ok == 17:
			if int(o.get("quantity", 0)) > 0:
				oitems.append({"label": (tr_key("ui.s0734") + who) if has_active_pawn else tr_key("ui.s0735"), "fn": func() -> void: if has_active_pawn: send_prio.call("gather") else: send_desig.call("gather")})
		elif ok == 18:
			oitems.append({"label": (tr_key("ui.s0736") + who) if has_active_pawn else tr_key("ui.s0737"), "fn": func() -> void: if has_active_pawn: send_prio.call("fetch_water") else: send_desig.call("fetch_water")})
		elif ok == 3 or ok == 19:
			if has_active_pawn:
				oitems.append({"label": tr_key("ui.s0738") + who, "fn": func() -> void: send_prio.call("", "core:sleep")})
		elif ok == 26 or ok == 27 or ok == 9:
			if has_active_pawn:
				oitems.append({"label": tr_key("ui.s0739") + who, "fn": func() -> void: send_prio.call("", "core:relax")})
		elif ok == 20 or ok == 21 or ok == 22 or ok == 23:
			var sel_sp := str(sel_p.get("species", "")) if sel_p is Dictionary else ""
			if has_active_pawn and (sel_sp == "Robot" or sel_sp == "Android" or sel_sp == "Uploaded"):
				oitems.append({"label": tr_key("ui.s0740") + who, "fn": func() -> void: send_prio.call("", "core:charge")})
		elif ok == 14:
			if has_active_pawn:
				oitems.append({"label": tr_key("ui.s0741") + who, "fn": func() -> void: send_prio.call("", "core:research")})
			oitems.append({"label": tr_key("ui.s0742"), "fn": func() -> void: _toggle_modal(research_win)})
		elif ok == 6:
			oitems.append({"label": tr_key("ui.s0742"), "fn": func() -> void: _toggle_modal(research_win)})
		elif ok == 4 or ok == 15 or ok == 16:
			oitems.append({"label": tr_key("ui.s0743"), "fn": func() -> void: _open_systems("production")})
		if MOVABLE_OBJ_KINDS.has(ok):
			if _has_pending_move_for(cell):
				oitems.append({"label": tr_key("ui.s0644"), "fn": func() -> void:
					_send_json_line({"type": "cancel_move_object", "x": gx, "y": gy})
					_show_toast(tr_key("ui.s0668") % I18n.object_name(ok))})
			else:
				oitems.append({"label": tr_key("ui.s0744"), "fn": func() -> void:
					tool_move_from = cell
					tool_move_name = I18n.object_name(ok)
					_enter_tool_mode("move", "", "", "")})
		if ok == 19:
			oitems.append({"label": (tr_key("ui.s0745") + who) if has_active_pawn else tr_key("ui.s0746"), "fn": func() -> void:
				if has_active_pawn:
					send_prio.call("pack")
				else:
					_send_json_line({"type": "pack_sleeping_bag", "x": gx, "y": gy})
					_show_toast(tr_key("ui.s0671"))})
		if ok != 1 and ok != 17:
			oitems.append({"label": (tr_key("ui.s0747") + who) if has_active_pawn else tr_key("ui.s0748"), "fn": func() -> void: if has_active_pawn: send_prio.call("demolish") else: send_desig.call("demolish")})
		if has_active_pawn:
			oitems.append({"label": tr_key("ui.s0722") + who, "fn": send_goto})
		var otitle := _tree_name(o) if ok == 1 else I18n.object_name(ok)
		_show_ctx_menu("%s (%d,%d)" % [otitle, gx, gy], oitems, screen_pos)
		return

	# 6. Ground / Water / Loose items / Zone
	var terrain_arr = snap.get("terrain", [])
	var idx := gy * w + gx
	var tcode := int(terrain_arr[idx]) if (terrain_arr is Array and idx < terrain_arr.size()) else 0
	var is_water := tcode == 5 or tcode == 6
	var has_zone := zone_map.has(cell)
	var has_loose := false
	var has_packed_bag_ctx := false
	var items_arr = snap.get("items", [])
	if items_arr is Array:
		for itv in items_arr:
			if itv is Dictionary and int(itv.get("x", -999)) == gx and int(itv.get("y", -999)) == gy:
				if str(itv.get("item", "")) == "sleeping_bag":
					has_packed_bag_ctx = true
				if not (has_zone and int(zone_map[cell]) == 5):
					has_loose = true
	if has_active_pawn and not is_water and not has_zone and not has_loose and not has_packed_bag_ctx:
		send_goto.call()
		return
	var gitems: Array = []
	if has_active_pawn:
		gitems.append({"label": tr_key("ui.s0722") + who, "fn": send_goto})
	if is_water:
		gitems.append({"label": (tr_key("ui.s0736") + who) if has_active_pawn else tr_key("ui.s0737"), "fn": func() -> void: if has_active_pawn: send_prio.call("fetch_water") else: send_desig.call("fetch_water")})
	if has_packed_bag_ctx:
		gitems.append({"label": tr_key("ui.s0749"), "fn": func() -> void: _enter_tool_mode("deploy_sleeping_bag", "", "", "")})
	if has_loose:
		gitems.append({"label": (tr_key("ui.s0750") + who) if has_active_pawn else tr_key("ui.s0751"), "fn": func() -> void: if has_active_pawn: send_prio.call("haul") else: send_desig.call("haul")})
	gitems.append({"label": tr_key("ui.s0705"), "fn": func() -> void: inspect_cell = cell; hud_dirty = true; queue_redraw()})
	if has_zone:
		gitems.append({"label": tr_key("ui.s0752"), "fn": func() -> void: _send_json_line({"type": "delete_zone", "x": gx, "y": gy})})
	var gtitle := ("%s／" % I18n.zone_name(int(zone_map[cell])) if has_zone else "") + I18n.terrain_name(tcode)
	_show_ctx_menu("%s (%d,%d)" % [gtitle, gx, gy], gitems, screen_pos)

# ---- Input ----
func _input(event: InputEvent) -> void:
	if not tool_drag_active:
		return
	if event is InputEventMouseMotion:
		var dwpos := _screen_to_world_2d(event.position)
		var dc := _clamp_cell(Vector2i(int(floor(dwpos.x / TILE)), int(floor(dwpos.y / TILE))))
		if dc != tool_drag_end:
			tool_drag_end = dc
			queue_redraw()
	elif event is InputEventMouseButton:
		if event.button_index == MOUSE_BUTTON_LEFT and not event.pressed:
			_finish_tool_drag()
			get_viewport().set_input_as_handled()
		elif event.button_index == MOUSE_BUTTON_RIGHT and event.pressed:
			tool_drag_active = false
			queue_redraw()
			get_viewport().set_input_as_handled()
	elif event is InputEventKey and event.pressed and not event.echo and event.keycode == KEY_ESCAPE:
		tool_drag_active = false
		queue_redraw()
		get_viewport().set_input_as_handled()

func _unhandled_input(event: InputEvent) -> void:
	if event is InputEventKey and event.pressed and not event.echo:
		if event.keycode == KEY_ESCAPE:
			# Spec 7.2: ctx menu -> quit confirm -> topmost window -> tool/inspect -> pause.
			if ctx_menu_panel and ctx_menu_panel.visible:
				_hide_ctx_menu()
				return
			if quit_confirm_overlay and quit_confirm_overlay.visible:
				_cancel_quit_prompt()
				return
			if _close_top_modal(): return
			if build_bar_panel and build_bar_panel.visible:
				_set_build_bar_visible(false)
				return
			if tool_mode != "":
				_clear_tool_mode()
				return
			if inspect_cell.x >= 0 or selected >= 0 or selected_animal_id >= 0:
				_clear_selection()
				return
			if char_select_overlay and char_select_overlay.visible:
				_close_char_select()
				return
			if main_menu_overlay and main_menu_overlay.visible:
				return
			_set_pause_visible(not (pause_overlay and pause_overlay.visible))
			return
		if event.keycode == KEY_TAB and not _is_typing_focus():
			_set_build_bar_visible(not (build_bar_panel and build_bar_panel.visible))
			get_viewport().set_input_as_handled()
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
				elif tool_mode == "" \
						and not _find_pawn(selected).is_empty():
					_toggle_draft(selected)
			KEY_Q, KEY_MINUS:
				cam.zoom = Vector2.ONE * clampf(cam.zoom.x / 1.12, MIN_ZOOM, MAX_ZOOM)
				queue_redraw()
			KEY_E, KEY_EQUAL:
				cam.zoom = Vector2.ONE * clampf(cam.zoom.x * 1.12, MIN_ZOOM, MAX_ZOOM)
				queue_redraw()

	elif event is InputEventMouseButton:
		if event.button_index == MOUSE_BUTTON_WHEEL_UP and event.pressed:
			var before := _screen_to_world_2d(event.position)
			cam.zoom = Vector2.ONE * clampf(cam.zoom.x * 1.12, MIN_ZOOM, MAX_ZOOM)
			if _is_25d():
				world_25d.sync_camera(cam.position, cam.zoom.x, get_viewport_rect().size)
			cam.position += (before - _screen_to_world_2d(event.position))
			queue_redraw()
		elif event.button_index == MOUSE_BUTTON_WHEEL_DOWN and event.pressed:
			var before := _screen_to_world_2d(event.position)
			cam.zoom = Vector2.ONE * clampf(cam.zoom.x / 1.12, MIN_ZOOM, MAX_ZOOM)
			if _is_25d():
				world_25d.sync_camera(cam.position, cam.zoom.x, get_viewport_rect().size)
			cam.position += (before - _screen_to_world_2d(event.position))
			queue_redraw()
		elif event.button_index == MOUSE_BUTTON_MIDDLE:
			dragging = event.pressed
			drag_last = event.position
		elif event.button_index == MOUSE_BUTTON_RIGHT and event.pressed:
			_hide_ctx_menu()
			if tool_drag_active:
				tool_drag_active = false
				queue_redraw()
			elif tool_mode != "":
				_clear_tool_mode()
			else:
				rmb_down = true
				rmb_start = event.position
				rmb_dragged = false
				drag_last = event.position
		elif event.button_index == MOUSE_BUTTON_RIGHT and not event.pressed:
			var was_click := rmb_down and not rmb_dragged
			rmb_down = false
			rmb_dragged = false
			dragging = false
			if was_click:
				_on_world_right_click(event.position, _screen_to_world_2d(event.position), Input.is_key_pressed(KEY_SHIFT))
		elif event.button_index == MOUSE_BUTTON_LEFT and not event.pressed:
			if tool_drag_active:
				_finish_tool_drag()
				return
		elif event.button_index == MOUSE_BUTTON_LEFT and event.pressed:
			_hide_ctx_menu()
			var wpos := _screen_to_world_2d(event.position)
			var gx := int(floor(wpos.x / TILE))
			var gy := int(floor(wpos.y / TILE))
			if tool_mode != "":
				if _tool_supports_drag():
					var cc := _clamp_cell(Vector2i(gx, gy))
					tool_drag_active = true
					tool_drag_start = cc
					tool_drag_end = cc
					queue_redraw()
					return
				match tool_mode:
					"blueprint":
						_send_json_line({"type": "blueprint", "structure": tool_structure, "x": gx, "y": gy})
					"prefab":
						var pf := _find_prefab(tool_prefab)
						var origin := _prefab_origin(Vector2i(gx, gy), pf, tool_prefab_rot) if not pf.is_empty() else Vector2i(gx, gy)
						_send_json_line({"type": "blueprint", "prefab": tool_prefab, "x": origin.x, "y": origin.y, "rotation": tool_prefab_rot})
					"move":
						_send_json_line({"type": "move_object", "fx": tool_move_from.x, "fy": tool_move_from.y, "tx": gx, "ty": gy})
						_show_toast(tr_key("ui.s0753") % [tool_move_name, gx, gy])
						_clear_tool_mode()
						hud_dirty = true
					"deploy_sleeping_bag":
						_send_json_line({"type": "deploy_sleeping_bag", "x": gx, "y": gy})
						_show_toast(tr_key("ui.s0754") % [gx, gy])
						_clear_tool_mode()
						hud_dirty = true
				return
			# Priority: hostile (attack) > pawn > cell/object (with 2.5D sprite torso screen hit-test)
			var screen_hit_r := maxf(20.0, TILE * 0.65 * cam.zoom.x)
			var best_hostile: Dictionary = {}
			var best_hdist := TILE * 0.9
			for hv in snap.get("hostiles", []):
				if not (hv is Dictionary) \
						or not bool(hv.get("alive", true)):
					continue
				var hc := Vector2(float(hv.get("x", 0)) + 0.5,
					float(hv.get("y", 0)) + 0.55) * TILE
				var hd := wpos.distance_to(hc)
				var h_hit := hd < best_hdist
				if not h_hit and _is_25d():
					var hs := _world_2d_to_screen(hc, 0.65)
					if event.position.distance_to(hs) < screen_hit_r:
						h_hit = true
						hd = event.position.distance_to(hs)
				if h_hit:
					best_hdist = hd
					best_hostile = hv
			if not best_hostile.is_empty():
				var atk_pawn := _find_pawn(selected)
				if atk_pawn.is_empty() \
						or not bool(atk_pawn.get("alive", true)) \
						or bool(atk_pawn.get("away", false)):
					_show_toast(tr_key("ui.s0755"), true)
				else:
					var hid := int(best_hostile.get("id", -1))
					if hid < 0:
						_show_toast(tr_key("ui.s0756"), true)
						return
					targeted_hostile_id = hid
					inspect_cell = Vector2i(-1, -1)
					if not _send_json_line({"type": "combat",
							"op": "attack", "pawn_id": selected,
							"hostile_id": hid, "target_id": hid,
							"x": int(best_hostile.get("x", gx)),
							"y": int(best_hostile.get("y", gy))}):
						_show_toast(tr_key("ui.s0757"), true)
					else:
						_show_toast(tr_key("ui.s0703") % [
							str(atk_pawn.get("name", "?")),
							_hostile_name_text(best_hostile)])
				hud_dirty = true
				queue_redraw()
				return
			var best_id := -1
			var best_dist := TILE * 0.85
			for p in snap.get("pawns", []):
				if not (p is Dictionary): continue
				var pc := _pawn_world_pos(p)
				var d := wpos.distance_to(pc)
				var p_hit := d < best_dist
				if not p_hit and _is_25d():
					var ps := _world_2d_to_screen(pc, 0.65)
					if event.position.distance_to(ps) < screen_hit_r:
						p_hit = true
						d = event.position.distance_to(ps)
				if p_hit:
					best_dist = d
					best_id = int(p.get("id", -1))
			if best_id >= 0:
				selected = best_id
				selected_animal_id = -1
				inspect_cell = Vector2i(-1, -1)
			else:
				var hit_animal := _hit_test_animal(wpos)
				selected = -1
				follow_selected = false
				targeted_hostile_id = null
				if not hit_animal.is_empty():
					var haid := int(hit_animal.get("id", -1))
					if selected_animal_id == haid:
						selected_animal_id = -1
					else:
						selected_animal_id = haid
					inspect_cell = Vector2i(-1, -1)
				else:
					selected_animal_id = -1
					var clicked_cell := _pick_visual_cell(event.position, wpos)
					if _cell_has_inspectable(clicked_cell):
						inspect_cell = Vector2i(-1, -1) if inspect_cell == clicked_cell else clicked_cell
					else:
						inspect_cell = Vector2i(-1, -1)
			hud_dirty = true
			queue_redraw()

	elif event is InputEventMouseMotion:
		if tool_drag_active:
			var dwpos := _screen_to_world_2d(event.position)
			var dc := _clamp_cell(Vector2i(int(floor(dwpos.x / TILE)), int(floor(dwpos.y / TILE))))
			if dc != tool_drag_end:
				tool_drag_end = dc
				queue_redraw()
		if rmb_down and not rmb_dragged and (event.position - rmb_start).length() > 6.0:
			rmb_dragged = true
			dragging = true
		if dragging:
			var delta_px: Vector2 = event.position - drag_last
			drag_last = event.position
			follow_selected = false
			if _is_25d():
				var sin_p := maxf(0.25, sin(deg_to_rad(world_25d.pitch_deg)))
				cam.position -= Vector2(delta_px.x, delta_px.y / sin_p) / cam.zoom.x
			else:
				cam.position -= delta_px / cam.zoom.x
			queue_redraw()
			hud_dirty = true
