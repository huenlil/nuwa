class_name NuwaWorld25D
extends Node3D
## Godot 2.5D Orthographic Diorama renderer (ADR-28 / docs/Godot_spec.md).
## - High-angle orthographic camera (55°–65°, default 60°), single locked azimuth.
## - 32×32 terrain chunk grid (64 chunks @ 250×250) with single shader material.
## - Shelf-packed Texture Atlases + MultiMeshInstance3D static batching (1 draw/layer).
## - Viewport-culled Sprite3D dynamic entity pool (pawns, animals, hostiles, caravan).
## - Shared blob shadows & additive warm-light quads (zero real-time Shadow Map).

const AtlasBuilder := preload("res://atlas_builder.gd")

const CHUNK_SIZE := 32
const CAM_DIST := 120.0
const MACRO_LOD_ZOOM := 0.65

const COL_VERMILION := Color(0.784, 0.353, 0.267, 1.0)
const COL_MOSS := Color(0.420, 0.557, 0.388, 1.0)
const COL_WARM_GOLD := Color(0.96, 0.80, 0.36, 1.0)
const COL_WOOD := Color(0.353, 0.290, 0.227, 1.0)
const COL_WARM_LIGHT := Color(1.0, 0.878, 0.659, 1.0) # #FFE0A8 amber warm white

const LIGHT_KINDS := {11: 3.6, 12: 2.6, 15: 2.8, 6: 2.0, 22: 2.2, 24: 1.8}
const ANIMAL_SCALE := {
	"rabbit": 0.78, "chicken": 0.76, "fox": 1.04,
	"deer": 1.24, "goat": 1.04, "wolf": 1.12,
}

var host: Node2D
var active := false
var pitch_deg := 60.0
var inv_cos_pitch := 2.0
var macro_lod := false
var cur_zoom := 1.0
var cur_day_tint := Color(1.0, 0.965, 0.910)
var cur_darkness := 0.0
var cur_wind := 0.35
var cur_elapsed := 0.0

var map_w := 0
var map_h := 0
var last_snow_bucket := -1.0

var cam3d: Camera3D
var world_env: WorldEnvironment
var env_res: Environment

# Atlases
var static_atlas: Dictionary = {}
var entity_atlas: Dictionary = {}
var blob_shadow_tex: ImageTexture
var warm_light_tex: ImageTexture

# Shared materials
var terrain_mat: ShaderMaterial
var terrain_mode_val := "dual" # T-WEB-113
var billboard_mat: ShaderMaterial
var prop_mat: ShaderMaterial
var shadow_mat: StandardMaterial3D
var light_mat: StandardMaterial3D
var bp_mat: StandardMaterial3D
var overlay_mat: StandardMaterial3D
var flame_mat: StandardMaterial3D

# Terrain data & chunks
var terrain_root: Node3D
var terrain_chunks: Array[MeshInstance3D] = []
var terrain_img: Image
var terrain_tex: ImageTexture
var water_field_img: Image
var water_field_tex: ImageTexture
var zone_img: Image
var zone_tex: ImageTexture
var terrain_dirty := true
var zones_dirty := true
var static_dirty := true
var dynamic_dirty := true

# Static & semi-static MultiMesh layers
var mm_world_sprites: MultiMeshInstance3D
var mm_walls: MultiMeshInstance3D
var mm_box_props: MultiMeshInstance3D
var mm_cyl_props: MultiMeshInstance3D
var mm_static_shadows: MultiMeshInstance3D
var mm_crops: MultiMeshInstance3D
var mm_crop_sprites: MultiMeshInstance3D
var mm_items: MultiMeshInstance3D
var mm_item_sprites: MultiMeshInstance3D
var mm_item_shadows: MultiMeshInstance3D
var mm_blueprints: MultiMeshInstance3D
var mm_warm_lights: MultiMeshInstance3D
var mm_dyn_shadows: MultiMeshInstance3D

# Dynamic pools
var dyn_sprites_root: Node3D
var pawn_sprites: Dictionary = {}     # int pid -> Sprite3D
var app_tex_cache: Dictionary = {}    # T-ART-10 composite appearance textures
var pawn_carry_sprites: Dictionary = {} # int pid -> Sprite3D (static_atlas)
var animal_sprites: Dictionary = {}   # String key -> Sprite3D
var hostile_sprites: Dictionary = {}  # String key -> Sprite3D
var caravan_sprite: Sprite3D
var pawn_prev_pos: Dictionary = {}    # int pid -> Vector2
var pawn_last_move: Dictionary = {}   # int pid -> float elapsed
var dyn_props_root: Node3D
var door_nodes: Dictionary = {}     # Vector2i -> MeshInstance3D
var turbine_nodes: Dictionary = {}  # Vector2i -> Node3D
var light_sources: Array[Dictionary] = []  # [{pos: Vector3, radius: float, phase: float}]
var overlay_mesh_inst: MeshInstance3D
var overlay_mesh: ImmediateMesh

# Cached stats
var stat_world_sprites := 0
var stat_walls := 0
var stat_props := 0
var stat_shadows := 0
var stat_lights := 0
var stat_dyn_sprites := 0
var stat_dyn_shadows := 0
var cached_snap: Dictionary = {}


func setup(p_host: Node2D) -> void:
	host = p_host
	name = "World25D"

	# Orthographic diorama camera
	cam3d = Camera3D.new()
	cam3d.name = "Camera3D_25D"
	cam3d.projection = Camera3D.PROJECTION_ORTHOGONAL
	cam3d.keep_aspect = Camera3D.KEEP_HEIGHT
	cam3d.near = 0.5
	cam3d.far = 500.0
	add_child(cam3d)

	# Clean lightweight WorldEnvironment (no SSAO/SSIL/SSR/Glow for 4 Xe3 iGPU)
	world_env = WorldEnvironment.new()
	env_res = Environment.new()
	env_res.background_mode = Environment.BG_COLOR
	env_res.background_color = Color(0.11, 0.14, 0.12)
	env_res.ambient_light_source = Environment.AMBIENT_SOURCE_COLOR
	env_res.ambient_light_color = Color.WHITE
	env_res.ambient_light_energy = 1.0
	env_res.tonemap_mode = Environment.TONE_MAPPER_LINEAR
	world_env.environment = env_res
	add_child(world_env)

	# Shared utility textures
	blob_shadow_tex = ImageTexture.create_from_image(AtlasBuilder.make_blob_shadow_image())
	warm_light_tex = ImageTexture.create_from_image(AtlasBuilder.make_warm_light_image())

	_build_atlases()
	_build_materials()
	_build_multimeshes()

	terrain_root = Node3D.new()
	terrain_root.name = "TerrainChunks"
	add_child(terrain_root)

	dyn_sprites_root = Node3D.new()
	dyn_sprites_root.name = "DynamicSprites"
	add_child(dyn_sprites_root)

	dyn_props_root = Node3D.new()
	dyn_props_root.name = "DynamicProps"
	add_child(dyn_props_root)

	overlay_mesh = ImmediateMesh.new()
	overlay_mesh_inst = MeshInstance3D.new()
	overlay_mesh_inst.name = "GroundOverlays"
	overlay_mesh_inst.mesh = overlay_mesh
	overlay_mesh_inst.material_override = overlay_mat
	overlay_mesh_inst.cast_shadow = GeometryInstance3D.SHADOW_CASTING_SETTING_OFF
	add_child(overlay_mesh_inst)

	set_pitch_deg(pitch_deg)
	set_active(false)


func _build_atlases() -> void:
	var static_entries: Dictionary = {}
	if host:
		for k in host.tree_textures.keys():
			static_entries["tree_" + str(k)] = host.tree_textures[k]
		for k in host.res_textures.keys():
			static_entries["res_" + str(k)] = host.res_textures[k]
		for k in host.item_textures.keys():
			static_entries["item_" + str(k)] = host.item_textures[k]
		for k in host.obj_textures_by_name.keys():
			static_entries["obj_" + str(k)] = host.obj_textures_by_name[k]
		for k in host.crop_textures.keys():
			static_entries["crop_" + str(k)] = host.crop_textures[k]
	if not static_entries.has("tree_cedar"):
		static_entries["tree_cedar"] = AtlasBuilder.make_cedar_image()
	if not static_entries.has("tree_bamboo"):
		static_entries["tree_bamboo"] = AtlasBuilder.make_bamboo_image()
	if not static_entries.has("res_stone"):
		static_entries["res_stone"] = AtlasBuilder.make_stone_image()
	for sp in ["potato", "rice", "herb"]:
		for st in range(4):
			var ckey := "crop_%s_%d" % [sp, st]
			if not static_entries.has(ckey):
				static_entries[ckey] = AtlasBuilder.make_crop_image(sp, st)
	static_atlas = AtlasBuilder.pack_textures(static_entries, 4096, 4)

	var ent_entries: Dictionary = {}
	if host:
		for pid in host.pawn_frames.keys():
			var frames: Dictionary = host.pawn_frames[pid]
			for fn in frames.keys():
				ent_entries["p%d_%s" % [int(pid), str(fn)]] = frames[fn]
		for sp in host.animal_frames.keys():
			var afr: Dictionary = host.animal_frames[sp]
			for fn in afr.keys():
				ent_entries["a_%s_%s" % [str(sp), str(fn)]] = afr[fn]
		if host.hostile_raider_tex != null:
			ent_entries["raider"] = host.hostile_raider_tex
		if host.caravan_tex != null:
			ent_entries["caravan"] = host.caravan_tex
	if not ent_entries.has("raider"):
		ent_entries["raider"] = AtlasBuilder.make_raider_image()
	if not ent_entries.has("caravan"):
		ent_entries["caravan"] = AtlasBuilder.make_caravan_image()
	entity_atlas = AtlasBuilder.pack_textures(ent_entries, 2048, 4)


func _build_materials() -> void:
	var sh_terrain := load("res://shaders/terrain_25d.gdshader") as Shader
	terrain_mat = ShaderMaterial.new()
	terrain_mat.shader = sh_terrain

	var sh_bb := load("res://shaders/billboard_atlas_25d.gdshader") as Shader
	billboard_mat = ShaderMaterial.new()
	billboard_mat.shader = sh_bb
	if static_atlas.has("texture"):
		billboard_mat.set_shader_parameter("atlas_tex", static_atlas["texture"])

	var sh_prop := load("res://shaders/prop_3d.gdshader") as Shader
	prop_mat = ShaderMaterial.new()
	prop_mat.shader = sh_prop

	shadow_mat = StandardMaterial3D.new()
	shadow_mat.shading_mode = BaseMaterial3D.SHADING_MODE_UNSHADED
	shadow_mat.transparency = BaseMaterial3D.TRANSPARENCY_ALPHA
	shadow_mat.blend_mode = BaseMaterial3D.BLEND_MODE_MIX
	shadow_mat.depth_draw_mode = BaseMaterial3D.DEPTH_DRAW_DISABLED
	shadow_mat.cull_mode = BaseMaterial3D.CULL_DISABLED
	shadow_mat.vertex_color_use_as_albedo = true
	shadow_mat.albedo_texture = blob_shadow_tex

	light_mat = StandardMaterial3D.new()
	light_mat.shading_mode = BaseMaterial3D.SHADING_MODE_UNSHADED
	light_mat.transparency = BaseMaterial3D.TRANSPARENCY_ALPHA
	light_mat.blend_mode = BaseMaterial3D.BLEND_MODE_ADD
	light_mat.depth_draw_mode = BaseMaterial3D.DEPTH_DRAW_DISABLED
	light_mat.cull_mode = BaseMaterial3D.CULL_DISABLED
	light_mat.vertex_color_use_as_albedo = true
	light_mat.albedo_texture = warm_light_tex

	bp_mat = StandardMaterial3D.new()
	bp_mat.shading_mode = BaseMaterial3D.SHADING_MODE_UNSHADED
	bp_mat.transparency = BaseMaterial3D.TRANSPARENCY_ALPHA
	bp_mat.depth_draw_mode = BaseMaterial3D.DEPTH_DRAW_DISABLED
	bp_mat.cull_mode = BaseMaterial3D.CULL_BACK
	bp_mat.vertex_color_use_as_albedo = true

	overlay_mat = StandardMaterial3D.new()
	overlay_mat.shading_mode = BaseMaterial3D.SHADING_MODE_UNSHADED
	overlay_mat.transparency = BaseMaterial3D.TRANSPARENCY_ALPHA
	overlay_mat.depth_draw_mode = BaseMaterial3D.DEPTH_DRAW_DISABLED
	overlay_mat.cull_mode = BaseMaterial3D.CULL_DISABLED
	overlay_mat.vertex_color_use_as_albedo = true

	flame_mat = StandardMaterial3D.new()
	flame_mat.shading_mode = BaseMaterial3D.SHADING_MODE_UNSHADED
	flame_mat.transparency = BaseMaterial3D.TRANSPARENCY_ALPHA
	flame_mat.blend_mode = BaseMaterial3D.BLEND_MODE_ADD
	flame_mat.depth_draw_mode = BaseMaterial3D.DEPTH_DRAW_DISABLED
	flame_mat.cull_mode = BaseMaterial3D.CULL_DISABLED
	flame_mat.albedo_texture = warm_light_tex
	flame_mat.albedo_color = Color(1.0, 0.56, 0.22, 0.9)


func _make_mm(p_name: String, mesh: Mesh, mat: Material, use_custom: bool = false) -> MultiMeshInstance3D:
	var mm := MultiMesh.new()
	mm.transform_format = MultiMesh.TRANSFORM_3D
	mm.use_colors = true
	mm.use_custom_data = use_custom
	mm.mesh = mesh
	mm.instance_count = 0
	mm.visible_instance_count = 0

	var mmi := MultiMeshInstance3D.new()
	mmi.name = p_name
	mmi.multimesh = mm
	mmi.material_override = mat
	mmi.cast_shadow = GeometryInstance3D.SHADOW_CASTING_SETTING_OFF
	mmi.custom_aabb = AABB(Vector3(-16.0, -8.0, -16.0), Vector3(560.0, 48.0, 560.0))
	add_child(mmi)
	return mmi


func _build_multimeshes() -> void:
	var unit_quad := QuadMesh.new()
	unit_quad.size = Vector2(1.0, 1.0)
	unit_quad.center_offset = Vector3(0.0, 0.5, 0.0)
	mm_world_sprites = _make_mm("MM_WorldSprites", unit_quad, billboard_mat, true)

	var wall_box := BoxMesh.new()
	wall_box.size = Vector3(1.0, 0.85, 1.0)
	mm_walls = _make_mm("MM_Walls", wall_box, prop_mat, false)

	var unit_box := BoxMesh.new()
	unit_box.size = Vector3(1.0, 1.0, 1.0)
	mm_box_props = _make_mm("MM_BoxProps", unit_box, prop_mat, false)

	var unit_cyl := CylinderMesh.new()
	unit_cyl.top_radius = 0.5
	unit_cyl.bottom_radius = 0.5
	unit_cyl.height = 1.0
	unit_cyl.radial_segments = 12
	mm_cyl_props = _make_mm("MM_CylProps", unit_cyl, prop_mat, false)

	var plane_q := PlaneMesh.new()
	plane_q.size = Vector2(1.0, 1.0)
	mm_static_shadows = _make_mm("MM_StaticShadows", plane_q, shadow_mat, false)
	mm_dyn_shadows = _make_mm("MM_DynShadows", plane_q, shadow_mat, false)
	mm_warm_lights = _make_mm("MM_WarmLights", plane_q, light_mat, false)

	var crop_box := BoxMesh.new()
	crop_box.size = Vector3(0.55, 0.35, 0.55)
	mm_crops = _make_mm("MM_Crops", crop_box, prop_mat, false)
	mm_crop_sprites = _make_mm("MM_CropSprites", unit_quad, billboard_mat, true)

	var item_box := BoxMesh.new()
	item_box.size = Vector3(0.40, 0.28, 0.40)
	mm_items = _make_mm("MM_Items", item_box, prop_mat, false)
	mm_item_sprites = _make_mm("MM_ItemSprites", unit_quad, billboard_mat, true)
	mm_item_shadows = _make_mm("MM_ItemShadows", plane_q, shadow_mat, false)

	var bp_box := BoxMesh.new()
	bp_box.size = Vector3(0.92, 0.55, 0.92)
	mm_blueprints = _make_mm("MM_Blueprints", bp_box, bp_mat, false)


func _ensure_mm_capacity(mmi: MultiMeshInstance3D, needed: int) -> MultiMesh:
	var mm := mmi.multimesh
	if mm.instance_count < needed:
		mm.instance_count = maxi(needed, maxi(32, int(mm.instance_count * 1.5)))
	mm.visible_instance_count = needed
	return mm


func set_active(on: bool) -> void:
	active = on
	visible = on
	if cam3d:
		cam3d.current = on


func set_pitch_deg(deg: float) -> void:
	pitch_deg = clampf(deg, 45.0, 75.0)
	inv_cos_pitch = 1.0 / maxf(0.25, cos(deg_to_rad(pitch_deg)))
	if billboard_mat:
		billboard_mat.set_shader_parameter("inv_cos_pitch", inv_cos_pitch)


func set_terrain_mode(m: String) -> void: # T-WEB-113
	terrain_mode_val = m if m in ["dual", "edge"] else "dual"
	if terrain_mat:
		terrain_mat.set_shader_parameter("terrain_mode",
			1.0 if terrain_mode_val == "edge" else 0.0)
func mark_terrain_dirty() -> void:
	terrain_dirty = true


func mark_zones_dirty() -> void:
	zones_dirty = true


func mark_static_dirty() -> void:
	static_dirty = true


func mark_dynamic_dirty() -> void:
	dynamic_dirty = true


func sync_camera(cam_pos_2d: Vector2, zoom_val: float, vp_size: Vector2) -> void:
	if not cam3d or not host:
		return
	cur_zoom = maxf(zoom_val, 0.05)
	var tile_px: float = host.TILE
	var tx := cam_pos_2d.x / tile_px
	var tz := cam_pos_2d.y / tile_px
	var pitch_rad := deg_to_rad(pitch_deg)
	cam3d.size = vp_size.y / maxf(tile_px * cur_zoom, 0.01)
	cam3d.position = Vector3(tx, sin(pitch_rad) * CAM_DIST, tz + cos(pitch_rad) * CAM_DIST)
	cam3d.rotation_degrees = Vector3(-pitch_deg, 0.0, 0.0)


func screen_to_tile_pos(screen_pos: Vector2) -> Vector2:
	if not cam3d:
		return Vector2.ZERO
	var orig := cam3d.project_ray_origin(screen_pos)
	var dir := cam3d.project_ray_normal(screen_pos)
	if absf(dir.y) < 0.0001:
		return Vector2(orig.x, orig.z)
	var t := -orig.y / dir.y
	var hit := orig + dir * t
	return Vector2(hit.x, hit.z)


func tile_to_screen_pos(tx: float, ty_height: float, tz: float) -> Vector2:
	if not cam3d:
		return Vector2.ZERO
	return cam3d.unproject_position(Vector3(tx, ty_height, tz))


func sync_from_snapshot(snap: Dictionary, force_all: bool = false) -> void:
	cached_snap = snap
	if snap.is_empty():
		return
	if force_all:
		terrain_dirty = true
		zones_dirty = true
		static_dirty = true
		dynamic_dirty = true
	if not active:
		return
	var w := int(snap.get("w", 0))
	var h := int(snap.get("h", 0))
	if w <= 0 or h <= 0:
		return
	if w != map_w or h != map_h:
		_rebuild_terrain_chunks(w, h)
		terrain_dirty = true
		zones_dirty = true
		static_dirty = true
		dynamic_dirty = true
	if terrain_dirty:
		_upload_terrain(snap, w, h)
		terrain_dirty = false
	if zones_dirty:
		_upload_zones(snap, w, h)
		zones_dirty = false
	if static_dirty:
		_rebuild_static_layers(snap)
		static_dirty = false
	if dynamic_dirty:
		_rebuild_semi_dynamic_layers(snap)
		dynamic_dirty = false


func _rebuild_terrain_chunks(w: int, h: int) -> void:
	for ch in terrain_chunks:
		if is_instance_valid(ch):
			ch.queue_free()
	terrain_chunks.clear()
	map_w = w
	map_h = h

	terrain_img = Image.create(w, h, false, Image.FORMAT_R8)
	terrain_img.fill(Color(0, 0, 0, 1))
	terrain_tex = ImageTexture.create_from_image(terrain_img)

	water_field_img = Image.create(w, h, false, Image.FORMAT_RGBA8)
	water_field_img.fill(Color(0, 0, 0, 0))
	water_field_tex = ImageTexture.create_from_image(water_field_img)

	zone_img = Image.create(w, h, false, Image.FORMAT_RGBA8)
	zone_img.fill(Color(0, 0, 0, 0))
	zone_tex = ImageTexture.create_from_image(zone_img)

	terrain_mat.set_shader_parameter("terrain_map", terrain_tex)
	terrain_mat.set_shader_parameter("water_field_map", water_field_tex)
	terrain_mat.set_shader_parameter("zone_map", zone_tex)
	terrain_mat.set_shader_parameter("map_size", Vector2(float(w), float(h)))
	terrain_mat.set_shader_parameter("desert_map", 1.0 if str(cached_snap.get("map_type", "")) == "desert" else 0.0) # T-WEB-111 dual-grid priority
	terrain_mat.set_shader_parameter("terrain_mode", 1.0 if terrain_mode_val == "edge" else 0.0) # T-WEB-113

	var cy := 0
	while cy < h:
		var ch := mini(CHUNK_SIZE, h - cy)
		var cx := 0
		while cx < w:
			var cw := mini(CHUNK_SIZE, w - cx)
			var pm := PlaneMesh.new()
			pm.size = Vector2(float(cw), float(ch))
			var mi := MeshInstance3D.new()
			mi.mesh = pm
			mi.material_override = terrain_mat
			mi.position = Vector3(float(cx) + float(cw) * 0.5, 0.0, float(cy) + float(ch) * 0.5)
			mi.cast_shadow = GeometryInstance3D.SHADOW_CASTING_SETTING_OFF
			terrain_root.add_child(mi)
			terrain_chunks.append(mi)
			cx += CHUNK_SIZE
		cy += CHUNK_SIZE


func _upload_terrain(snap: Dictionary, w: int, h: int) -> void:
	if not terrain_img or not terrain_tex:
		return
	var has_terrain := snap.has("terrain") and (snap.get("terrain") is Array)
	var terrain: Array = snap.get("terrain", []) if has_terrain else []
	var data := PackedByteArray()
	data.resize(w * h)
	if has_terrain:
		var lim := mini(w * h, terrain.size())
		for i in range(lim):
			data[i] = clampi(int(terrain[i]), 0, 255)
	terrain_img.set_data(w, h, false, Image.FORMAT_R8, data)
	terrain_tex.update(terrain_img)
	_upload_water_field(data, w, h)


func _blur_field_3tap(src: PackedFloat32Array, w: int, h: int, a: float, b: float) -> PackedFloat32Array:
	var tmp := PackedFloat32Array()
	tmp.resize(w * h)
	for y in range(h):
		var row := y * w
		for x in range(w):
			var xm := maxi(0, x - 1)
			var xp := mini(w - 1, x + 1)
			tmp[row + x] = a * src[row + xm] + b * src[row + x] + a * src[row + xp]
	var out := PackedFloat32Array()
	out.resize(w * h)
	for y in range(h):
		var ym := maxi(0, y - 1) * w
		var yc := y * w
		var yp := mini(h - 1, y + 1) * w
		for x in range(w):
			out[yc + x] = a * tmp[ym + x] + b * tmp[yc + x] + a * tmp[yp + x]
	return out


func _upload_water_field(data: PackedByteArray, w: int, h: int) -> void:
	if not water_field_img or not water_field_tex:
		return
	var n := w * h
	var water_f := PackedFloat32Array()
	var deep_f := PackedFloat32Array()
	var ford_f := PackedFloat32Array()
	var sand_f := PackedFloat32Array()
	water_f.resize(n)
	deep_f.resize(n)
	ford_f.resize(n)
	sand_f.resize(n)

	for i in range(n):
		var c := int(data[i])
		if c in [5, 6]:
			water_f[i] = 1.0
		if c == 6:
			deep_f[i] = 1.0
		if c == 4:
			sand_f[i] = 1.0

	# Diagonal creek bridge pre-pass: prevents 1-tile diagonal streams from pinching into teardrops.
	for y in range(1, h - 1):
		var row := y * w
		for x in range(1, w - 1):
			var i := row + x
			var c := int(data[i])
			if c in [5, 6] or c == 2:
				continue
			var wn := int(data[i - w]) in [5, 6]
			var ws := int(data[i + w]) in [5, 6]
			var ww := int(data[i - 1]) in [5, 6]
			var we := int(data[i + 1]) in [5, 6]
			var wne := int(data[i - w + 1]) in [5, 6]
			var wse := int(data[i + w + 1]) in [5, 6]
			var wsw := int(data[i + w - 1]) in [5, 6]
			var wnw := int(data[i - w - 1]) in [5, 6]
			if (wn and we and not wne) or (we and ws and not wse) or (ws and ww and not wsw) or (ww and wn and not wnw):
				water_f[i] = 0.55

	# Detect river ford cells (ShallowWater bridging water on opposite sides near DeepWater).
	for y in range(1, h - 1):
		var row := y * w
		for x in range(1, w - 1):
			var i := row + x
			if int(data[i]) != 5:
				continue
			var opp_ew := int(data[i - 1]) in [5, 6] and int(data[i + 1]) in [5, 6]
			var opp_ns := int(data[i - w]) in [5, 6] and int(data[i + w]) in [5, 6]
			if not (opp_ew or opp_ns):
				continue
			var near_deep := false
			for dy in range(-2, 3):
				var ny := y + dy
				if ny < 0 or ny >= h:
					continue
				var lim_dx := 2 - absi(dy)
				for dx in range(-lim_dx, lim_dx + 1):
					var nx := x + dx
					if nx < 0 or nx >= w:
						continue
					if int(data[ny * w + nx]) == 6:
						near_deep = true
						break
				if near_deep:
					break
			if near_deep:
				ford_f[i] = 1.0

	water_f = _blur_field_3tap(water_f, w, h, 0.22, 0.56)
	water_f = _blur_field_3tap(water_f, w, h, 0.22, 0.56)
	deep_f = _blur_field_3tap(deep_f, w, h, 0.22, 0.56)
	deep_f = _blur_field_3tap(deep_f, w, h, 0.22, 0.56)
	ford_f = _blur_field_3tap(ford_f, w, h, 0.22, 0.56)
	sand_f = _blur_field_3tap(sand_f, w, h, 0.22, 0.56)
	sand_f = _blur_field_3tap(sand_f, w, h, 0.22, 0.56)

	var rgba := PackedByteArray()
	rgba.resize(n * 4)
	for i in range(n):
		var o := i * 4
		rgba[o] = clampi(int(round(water_f[i] * 255.0)), 0, 255)
		rgba[o + 1] = clampi(int(round(deep_f[i] * 255.0)), 0, 255)
		rgba[o + 2] = clampi(int(round(ford_f[i] * 255.0)), 0, 255)
		rgba[o + 3] = clampi(int(round(sand_f[i] * 255.0)), 0, 255)
	water_field_img.set_data(w, h, false, Image.FORMAT_RGBA8, rgba)
	water_field_tex.update(water_field_img)


func _upload_zones(snap: Dictionary, w: int, h: int) -> void:
	if not zone_img or not zone_tex:
		return
	zone_img.fill(Color(0, 0, 0, 0))
	var zones = snap.get("zones", [])
	if zones is Array:
		for z in zones:
			if not (z is Dictionary):
				continue
			var zx := clampi(int(z.get("x", 0)), 0, w - 1)
			var zy := clampi(int(z.get("y", 0)), 0, h - 1)
			var zk := int(z.get("kind", 5))
			if zk >= 10:
				# overlay areas ride alpha channel (kind/16),
				# preserving ground-zone channels (T-WEB-67)
				var cur := zone_img.get_pixel(zx, zy)
				cur.a = float(zk) / 16.0
				zone_img.set_pixel(zx, zy, cur)
			elif zk == 9:
				zone_img.set_pixel(zx, zy, Color(0.5, 0.0, 0.0, zone_img.get_pixel(zx, zy).a))
			elif zk == 5:
				zone_img.set_pixel(zx, zy, Color(1.0, 0.0, 0.0, zone_img.get_pixel(zx, zy).a))
			elif zk == 7:
				var moist := 0.0
				var mv = z.get("moisture", null)
				if mv != null:
					var mf := float(mv)
					moist = clampf(mf if mf <= 1.0 else mf / 100.0, 0.0, 1.0)
				zone_img.set_pixel(zx, zy, Color(0.0, 1.0, moist, zone_img.get_pixel(zx, zy).a))
	zone_tex.update(zone_img)


func _tile_hash(x: int, y: int) -> float:
	var n := (x * 374761393 + y * 668265263) ^ 0x5bd1e995
	n = ((n ^ (n >> 13)) * 1274126177) & 0x7fffffff
	return float(n % 10000) / 10000.0


func _pick_tree_atlas_key(ox: int, oy: int, obj: Dictionary) -> String:
	var species := str(obj.get("species", ""))
	if species == "":
		species = ["pine", "cedar", "broadleaf", "dead"][(ox * 31 + oy * 17) % 4]
	if species == "pine":
		return "tree_pine"
	elif species == "cedar":
		return "tree_cedar"
	elif species == "bamboo":
		return "tree_bamboo"
	elif species == "dead":
		return "tree_dead"
	return "tree_birch" if absi(ox * 13 + oy * 7) % 4 == 0 else "tree_oak"


func _rebuild_static_layers(snap: Dictionary) -> void:
	var uvs: Dictionary = static_atlas.get("uvs", {})
	var sizes: Dictionary = static_atlas.get("sizes", {})

	var ws_items: Array[Dictionary] = []

	var wall_xforms: Array[Transform3D] = []
	var wall_cols: Array[Color] = []

	var box_xforms: Array[Transform3D] = []
	var box_cols: Array[Color] = []

	var cyl_xforms: Array[Transform3D] = []
	var cyl_cols: Array[Color] = []

	var sh_xforms: Array[Transform3D] = []
	var sh_cols: Array[Color] = []

	light_sources.clear()
	var wanted_doors: Dictionary = {}
	var wanted_turbines: Dictionary = {}

	var objs = snap.get("objects", [])
	var wall_cells: Dictionary = {}
	var bridge_cells: Dictionary = {}  # T-WEB-112 bridge axis
	if objs is Array:
		for wo in objs:
			if wo is Dictionary and int(wo.get("kind", 0)) in [2, 8]:
				wall_cells[Vector2i(int(wo.get("x", 0)), int(wo.get("y", 0)))] = true
			if wo is Dictionary and int(wo.get("kind", 0)) == 42:
				bridge_cells[Vector2i(int(wo.get("x", 0)), int(wo.get("y", 0)))] = true
	if objs is Array:
		for o in objs:
			if not (o is Dictionary):
				continue
			var ox := int(o.get("x", 0))
			var oy := int(o.get("y", 0))
			var kind := int(o.get("kind", 0))
			var cx := float(ox) + 0.5
			var cz := float(oy) + 0.5
			var th := _tile_hash(ox, oy)

			if LIGHT_KINDS.has(kind):
				var rad := float(LIGHT_KINDS[kind])
				light_sources.append({
					"pos": Vector3(cx, 0.04, cz),
					"radius": rad,
					"phase": th * TAU,
					"burning": false,
				})
			if bool(o.get("burning", false)):
				light_sources.append({
					"pos": Vector3(cx, 0.04, cz),
					"radius": 2.4,
					"phase": th * TAU + 1.3,
					"burning": true,
				})

			match kind:
				1: # Tree
					if o.get("anchor", null) is Array:
						continue
					var big := int(o.get("footprint", 1)) >= 2
					var akey := _pick_tree_atlas_key(ox, oy, o)
					if not uvs.has(akey):
						akey = "tree_pine" if uvs.has("tree_pine") else ""
					if akey != "":
						var uv_r: Rect2 = uvs[akey]
						var sz: Vector2i = sizes[akey]
						var ar := float(sz.x) / maxf(1.0, float(sz.y))
						var sc_t := (1.85 if big else 1.0) * (0.90 + th * 0.20)
						var dw := 2.35 * sc_t * minf(1.35, ar)
						var dh := dw / ar
						var bx := float(ox + 1) if big else cx
						var z_eps := float(posmod(ox, 32)) * 0.0045 + th * 0.025 + (0.002 if big else 0.0)
						var bz := (float(oy + 1) if big else float(oy)) + 0.80 + z_eps
						var sway_w := 1.0
						if str(o.get("species", "")) == "dead":
							sway_w = 0.25
						elif str(o.get("species", "")) == "bamboo":
							sway_w = 1.35
						ws_items.append({
							"xform": Transform3D(Basis.from_scale(Vector3(dw, dh, 1.0)), Vector3(bx, 0.0, bz)),
							"col": Color(1.0, 1.0, 1.0, sway_w),
							"custom": Color(uv_r.position.x, uv_r.position.y, uv_r.size.x, uv_r.size.y),
							"z": bz,
						})
						sh_xforms.append(Transform3D(Basis.from_scale(Vector3(dw * 0.72, 1.0, dw * 0.42)), Vector3(bx, 0.015, bz)))
						sh_cols.append(Color(1, 1, 1, 0.42))
				2: # Wall: thin runs by material, corner post joins
					# the two runs (T-WEB-66; was a full 1x1 cube)
					var mat_name := str(o.get("material", "wood"))
					var wcol := Color(0.54, 0.39, 0.25)
					var wth := 0.30
					if mat_name == "stone":
						wcol = Color(0.57, 0.57, 0.59); wth = 0.50
					elif mat_name == "metal":
						wcol = Color(0.43, 0.49, 0.55); wth = 0.40
					var wn := wall_cells.has(Vector2i(ox, oy - 1))
					var ws_ := wall_cells.has(Vector2i(ox, oy + 1))
					var ww := wall_cells.has(Vector2i(ox - 1, oy))
					var we := wall_cells.has(Vector2i(ox + 1, oy))
					var wa := (1.0 - wth) * 0.5
					var wb := (1.0 + wth) * 0.5
					if we or ww or (not wn and not ws_):
						var hx0 := 0.0 if ww else wa
						var hx1 := 1.0 if we else wb
						wall_xforms.append(Transform3D(
							Basis.from_scale(Vector3(hx1 - hx0, 1.0, wth)),
							Vector3(float(ox) + (hx0 + hx1) * 0.5, 0.425, cz)))
						wall_cols.append(wcol)
					if wn or ws_:
						var vz0 := 0.0 if wn else wa
						var vz1 := 1.0 if ws_ else wb
						wall_xforms.append(Transform3D(
							Basis.from_scale(Vector3(wth, 1.0, vz1 - vz0)),
							Vector3(cx, 0.425, float(oy) + (vz0 + vz1) * 0.5)))
						wall_cols.append(wcol.darkened(0.06))
				3: # Bed
					if _try_add_obj_sprite(ws_items, sh_xforms, sh_cols, uvs, sizes, "obj_bed", cx, float(oy), ox, th, 1.32, 0.72, 1.15, 0.75, 0.30):
						pass
					else:
						_add_box(box_xforms, box_cols, Vector3(cx, 0.12, cz - 0.25), Vector3(0.84, 0.24, 1.48), Color(0.42, 0.29, 0.18))
						_add_box(box_xforms, box_cols, Vector3(cx, 0.24, cz - 0.94), Vector3(0.84, 0.48, 0.12), Color(0.34, 0.23, 0.14))
						_add_box(box_xforms, box_cols, Vector3(cx, 0.28, cz - 0.24), Vector3(0.72, 0.12, 1.32), Color(0.82, 0.79, 0.73))
						_add_box(box_xforms, box_cols, Vector3(cx, 0.36, cz - 0.72), Vector3(0.58, 0.09, 0.24), Color(0.94, 0.91, 0.85))
						_add_box(box_xforms, box_cols, Vector3(cx, 0.36, cz + 0.06), Vector3(0.74, 0.08, 0.78), Color(0.36, 0.49, 0.62))
						_add_shadow(sh_xforms, sh_cols, cx, cz - 0.22, 1.15, 1.65, 0.30)
				4: # Workbench
					if not _try_add_obj_sprite(ws_items, sh_xforms, sh_cols, uvs, sizes, "obj_workbench", cx, float(oy), ox, th, 1.18, 0.74, 1.12, 0.68, 0.30):
						_add_box(box_xforms, box_cols, Vector3(cx, 0.26, cz), Vector3(0.86, 0.52, 0.76), Color(0.56, 0.36, 0.16))
						_add_box(box_xforms, box_cols, Vector3(cx, 0.55, cz), Vector3(0.90, 0.08, 0.80), Color(0.66, 0.46, 0.24))
						_add_shadow(sh_xforms, sh_cols, cx, cz, 1.15, 0.95, 0.30)
				6: # Terminal
					if not _try_add_obj_sprite(ws_items, sh_xforms, sh_cols, uvs, sizes, "obj_terminal", cx, float(oy), ox, th, 1.12, 0.76, 1.00, 0.60, 0.30):
						_add_box(box_xforms, box_cols, Vector3(cx, 0.38, cz), Vector3(0.72, 0.76, 0.62), Color(0.22, 0.28, 0.34))
						_add_box(box_xforms, box_cols, Vector3(cx, 0.58, cz + 0.32), Vector3(0.52, 0.32, 0.05), Color(0.28, 0.86, 0.94))
						_add_shadow(sh_xforms, sh_cols, cx, cz, 1.0, 0.85, 0.32)
				8: # Door (dynamic node)
					wanted_doors[Vector2i(ox, oy)] = o
				9: # Table
					if not _try_add_obj_sprite(ws_items, sh_xforms, sh_cols, uvs, sizes, "obj_table", cx, float(oy), ox, th, 1.14, 0.74, 1.05, 0.65, 0.28):
						_add_box(box_xforms, box_cols, Vector3(cx, 0.22, cz), Vector3(0.18, 0.44, 0.18), Color(0.42, 0.30, 0.18))
						_add_box(box_xforms, box_cols, Vector3(cx, 0.48, cz), Vector3(0.86, 0.08, 0.86), Color(0.60, 0.44, 0.26))
						_add_shadow(sh_xforms, sh_cols, cx, cz, 1.1, 1.05, 0.28)
				10: # Chair
					if not _try_add_obj_sprite(ws_items, sh_xforms, sh_cols, uvs, sizes, "obj_chair", cx, float(oy), ox, th, 0.86, 0.76, 0.72, 0.48, 0.24):
						_add_box(box_xforms, box_cols, Vector3(cx, 0.18, cz), Vector3(0.46, 0.36, 0.46), Color(0.50, 0.36, 0.22))
						_add_box(box_xforms, box_cols, Vector3(cx, 0.44, cz - 0.18), Vector3(0.46, 0.28, 0.10), Color(0.42, 0.30, 0.18))
						_add_shadow(sh_xforms, sh_cols, cx, cz, 0.72, 0.62, 0.24)
				11: # Lamp / Lantern
					if not _try_add_obj_sprite(ws_items, sh_xforms, sh_cols, uvs, sizes, "obj_lamp", cx, float(oy), ox, th, 0.96, 0.78, 0.56, 0.38, 0.26):
						_add_cyl(cyl_xforms, cyl_cols, Vector3(cx, 0.35, cz), Vector3(0.10, 0.70, 0.10), Color(0.32, 0.25, 0.19))
						_add_cyl(cyl_xforms, cyl_cols, Vector3(cx, 0.76, cz), Vector3(0.28, 0.24, 0.28), Color(1.0, 0.84, 0.52))
						_add_shadow(sh_xforms, sh_cols, cx, cz, 0.55, 0.42, 0.26)
				12: # Heater
					if not _try_add_obj_sprite(ws_items, sh_xforms, sh_cols, uvs, sizes, "obj_heater", cx, float(oy), ox, th, 1.06, 0.76, 0.88, 0.56, 0.30):
						_add_box(box_xforms, box_cols, Vector3(cx, 0.30, cz), Vector3(0.60, 0.60, 0.60), Color(0.74, 0.36, 0.20))
						_add_cyl(cyl_xforms, cyl_cols, Vector3(cx, 0.64, cz), Vector3(0.28, 0.12, 0.28), Color(1.0, 0.65, 0.25))
						_add_shadow(sh_xforms, sh_cols, cx, cz, 0.90, 0.75, 0.30)
				13: # WaterTank
					if not _try_add_obj_sprite(ws_items, sh_xforms, sh_cols, uvs, sizes, "obj_water_tank", cx, float(oy), ox, th, 1.16, 0.76, 1.02, 0.62, 0.32):
						_add_cyl(cyl_xforms, cyl_cols, Vector3(cx, 0.45, cz), Vector3(0.76, 0.90, 0.76), Color(0.28, 0.54, 0.72))
						_add_cyl(cyl_xforms, cyl_cols, Vector3(cx, 0.92, cz), Vector3(0.80, 0.08, 0.80), Color(0.68, 0.82, 0.92))
						_add_shadow(sh_xforms, sh_cols, cx, cz, 1.05, 0.85, 0.32)
					# Level strip at the tank's front foot: thin
					# track + fill, below the sprite body so it
					# never covers the tank itself.
					var tl_frac := _tank_level_frac(o)
					if tl_frac >= 0.0:
						_add_box(box_xforms, box_cols,
							Vector3(cx, 0.05, cz + 0.44),
							Vector3(0.72, 0.10, 0.05),
							Color(0.10, 0.09, 0.07))
						if tl_frac > 0.005:
							var fill_w := 0.68 * tl_frac
							_add_box(box_xforms, box_cols,
								Vector3(cx - 0.34 + fill_w * 0.5,
									0.05, cz + 0.475),
								Vector3(fill_w, 0.07, 0.02),
								_tank_color(str(o.get("stored_item", ""))))
				14: # ResearchBench
					if not _try_add_obj_sprite(ws_items, sh_xforms, sh_cols, uvs, sizes, "obj_research_bench", cx, float(oy), ox, th, 1.22, 0.76, 1.12, 0.66, 0.30):
						_add_box(box_xforms, box_cols, Vector3(cx, 0.28, cz), Vector3(0.86, 0.56, 0.76), Color(0.28, 0.34, 0.54))
						_add_box(box_xforms, box_cols, Vector3(cx, 0.62, cz), Vector3(0.64, 0.12, 0.34), Color(0.42, 0.82, 0.96))
						_add_shadow(sh_xforms, sh_cols, cx, cz, 1.15, 0.95, 0.30)
				15: # Stove
					if not _try_add_obj_sprite(ws_items, sh_xforms, sh_cols, uvs, sizes, "obj_stove", cx, float(oy), ox, th, 1.18, 0.76, 1.06, 0.64, 0.32):
						_add_box(box_xforms, box_cols, Vector3(cx, 0.30, cz), Vector3(0.82, 0.60, 0.78), Color(0.36, 0.38, 0.42))
						_add_cyl(cyl_xforms, cyl_cols, Vector3(cx, 0.63, cz), Vector3(0.34, 0.08, 0.34), Color(0.96, 0.46, 0.20))
						_add_shadow(sh_xforms, sh_cols, cx, cz, 1.10, 0.90, 0.32)
				16: # CraftingBench
					if not _try_add_obj_sprite(ws_items, sh_xforms, sh_cols, uvs, sizes, "obj_crafting_bench", cx, float(oy), ox, th, 1.22, 0.75, 1.12, 0.66, 0.30):
						_add_box(box_xforms, box_cols, Vector3(cx, 0.28, cz), Vector3(0.88, 0.56, 0.74), Color(0.58, 0.40, 0.20))
						_add_box(box_xforms, box_cols, Vector3(cx, 0.59, cz), Vector3(0.76, 0.08, 0.22), Color(0.76, 0.80, 0.84))
						_add_shadow(sh_xforms, sh_cols, cx, cz, 1.15, 0.92, 0.30)
				17: # BerryBush
					var qty := int(o.get("quantity", 1))
					if uvs.has("tree_berry"):
						var buv: Rect2 = uvs["tree_berry"]
						var bsz: Vector2i = sizes["tree_berry"]
						var bar := float(bsz.x) / maxf(1.0, float(bsz.y))
						var bscale := 1.18 if qty > 0 else 0.72
						var bdw := bscale * minf(1.35, bar)
						var bdh := bdw / bar
						var bz_b := float(oy) + 0.76 + float(posmod(ox, 32)) * 0.0045 + th * 0.020
						var bmod := Color(1.0, 1.0, 1.0, 0.45) if qty > 0 else Color(0.48, 0.56, 0.42, 0.35)
						ws_items.append({
							"xform": Transform3D(Basis.from_scale(Vector3(bdw, bdh, 1.0)), Vector3(cx, 0.0, bz_b)),
							"col": bmod,
							"custom": Color(buv.position.x, buv.position.y, buv.size.x, buv.size.y),
							"z": bz_b,
						})
						sh_xforms.append(Transform3D(Basis.from_scale(Vector3(bdw * 0.78, 1.0, bdw * 0.48)), Vector3(cx, 0.015, bz_b)))
						sh_cols.append(Color(1, 1, 1, 0.34))
				18: # Well
					if not _try_add_obj_sprite(ws_items, sh_xforms, sh_cols, uvs, sizes, "obj_well", cx, float(oy), ox, th, 1.24, 0.78, 1.06, 0.66, 0.32):
						_add_cyl(cyl_xforms, cyl_cols, Vector3(cx, 0.26, cz), Vector3(0.84, 0.52, 0.84), Color(0.54, 0.56, 0.60))
						_add_cyl(cyl_xforms, cyl_cols, Vector3(cx, 0.48, cz), Vector3(0.58, 0.14, 0.58), Color(0.16, 0.42, 0.68))
						_add_shadow(sh_xforms, sh_cols, cx, cz, 1.12, 0.90, 0.32)
				19: # SleepingBag: flat vertical bag the sleeper lies
					# in (T-WEB-65; billboard sprite was landscape and
					# never matched the north-south sleep pose)
					_add_box(box_xforms, box_cols, Vector3(cx, 0.05, cz - 0.455), Vector3(1.10, 0.10, 1.85), Color(0.50, 0.45, 0.30))
					_add_box(box_xforms, box_cols, Vector3(cx, 0.09, cz - 0.30), Vector3(0.94, 0.06, 1.45), Color(0.56, 0.50, 0.35))
					_add_box(box_xforms, box_cols, Vector3(cx, 0.12, cz - 1.22), Vector3(0.80, 0.09, 0.30), Color(0.92, 0.89, 0.82))
					_add_shadow(sh_xforms, sh_cols, cx, cz - 0.45, 1.25, 1.95, 0.25)
				20: # SolarPanel
					if not _try_add_obj_sprite(ws_items, sh_xforms, sh_cols, uvs, sizes, "obj_solar_panel", cx, float(oy), ox, th, 1.22, 0.76, 1.06, 0.64, 0.28):
						_add_box(box_xforms, box_cols, Vector3(cx, 0.14, cz), Vector3(0.24, 0.28, 0.24), Color(0.38, 0.40, 0.44))
						var tilt := Basis(Vector3.RIGHT, -0.35).scaled(Vector3(0.88, 0.08, 0.68))
						box_xforms.append(Transform3D(tilt, Vector3(cx, 0.34, cz)))
						box_cols.append(Color(0.18, 0.32, 0.54))
						_add_shadow(sh_xforms, sh_cols, cx, cz, 1.05, 0.85, 0.28)
				21: # WindTurbine (dynamic blades + static pole)
					_add_cyl(cyl_xforms, cyl_cols, Vector3(cx, 0.85, cz), Vector3(0.14, 1.70, 0.14), Color(0.62, 0.58, 0.52))
					_add_shadow(sh_xforms, sh_cols, cx, cz, 0.75, 0.52, 0.28)
					wanted_turbines[Vector2i(ox, oy)] = o
				22: # WoodGenerator
					if not _try_add_obj_sprite(ws_items, sh_xforms, sh_cols, uvs, sizes, "obj_wood_generator", cx, float(oy), ox, th, 1.20, 0.76, 1.04, 0.64, 0.32):
						_add_box(box_xforms, box_cols, Vector3(cx, 0.34, cz), Vector3(0.76, 0.68, 0.72), Color(0.42, 0.36, 0.30))
						_add_cyl(cyl_xforms, cyl_cols, Vector3(cx + 0.18, 0.82, cz - 0.12), Vector3(0.18, 0.46, 0.18), Color(0.28, 0.24, 0.20))
						_add_box(box_xforms, box_cols, Vector3(cx - 0.12, 0.36, cz + 0.37), Vector3(0.26, 0.24, 0.05), Color(1.0, 0.62, 0.22))
						_add_shadow(sh_xforms, sh_cols, cx, cz, 1.05, 0.85, 0.32)
				23: # Battery
					if not _try_add_obj_sprite(ws_items, sh_xforms, sh_cols, uvs, sizes, "obj_battery", cx, float(oy), ox, th, 1.08, 0.76, 0.92, 0.56, 0.28):
						_add_box(box_xforms, box_cols, Vector3(cx, 0.32, cz), Vector3(0.66, 0.64, 0.58), Color(0.30, 0.44, 0.34))
						_add_box(box_xforms, box_cols, Vector3(cx, 0.66, cz), Vector3(0.44, 0.08, 0.34), Color(0.96, 0.82, 0.36))
						_add_shadow(sh_xforms, sh_cols, cx, cz, 0.90, 0.72, 0.28)
				24: # Relay
					if not _try_add_obj_sprite(ws_items, sh_xforms, sh_cols, uvs, sizes, "obj_relay", cx, float(oy), ox, th, 1.38, 0.80, 0.80, 0.48, 0.26):
						_add_cyl(cyl_xforms, cyl_cols, Vector3(cx, 0.72, cz), Vector3(0.12, 1.44, 0.12), Color(0.46, 0.40, 0.35))
						_add_cyl(cyl_xforms, cyl_cols, Vector3(cx, 1.46, cz), Vector3(0.30, 0.18, 0.30), COL_VERMILION)
						_add_shadow(sh_xforms, sh_cols, cx, cz, 0.62, 0.45, 0.26)
				25: # Sprinkler
					if not _try_add_obj_sprite(ws_items, sh_xforms, sh_cols, uvs, sizes, "obj_sprinkler", cx, float(oy), ox, th, 0.88, 0.74, 0.64, 0.42, 0.24):
						_add_cyl(cyl_xforms, cyl_cols, Vector3(cx, 0.18, cz), Vector3(0.14, 0.36, 0.14), Color(0.45, 0.50, 0.54))
						_add_cyl(cyl_xforms, cyl_cols, Vector3(cx, 0.40, cz), Vector3(0.32, 0.10, 0.32), Color(0.30, 0.62, 0.86))
				26: # Campfire
					if not _try_add_obj_sprite(ws_items, sh_xforms, sh_cols, uvs, sizes, "obj_campfire", cx, float(oy), ox, th, 1.12, 0.74, 1.00, 0.66, 0.28):
						_add_cyl(cyl_xforms, cyl_cols, Vector3(cx, 0.08, cz), Vector3(0.84, 0.16, 0.84), Color(0.46, 0.44, 0.40))
						_add_box(box_xforms, box_cols, Vector3(cx, 0.18, cz), Vector3(0.56, 0.12, 0.16), Color(0.40, 0.25, 0.12))
						_add_box(box_xforms, box_cols, Vector3(cx, 0.20, cz), Vector3(0.16, 0.12, 0.56), Color(0.36, 0.22, 0.11))
						_add_cyl(cyl_xforms, cyl_cols, Vector3(cx, 0.34, cz), Vector3(0.28, 0.26, 0.28), Color(0.98, 0.52, 0.16))
						_add_cyl(cyl_xforms, cyl_cols, Vector3(cx, 0.46, cz), Vector3(0.16, 0.18, 0.16), Color(1.0, 0.86, 0.36))
						_add_shadow(sh_xforms, sh_cols, cx, cz, 1.05, 0.88, 0.28)
				27: # ChessTable
					if not _try_add_obj_sprite(ws_items, sh_xforms, sh_cols, uvs, sizes, "obj_chess_table", cx, float(oy), ox, th, 1.14, 0.75, 1.02, 0.64, 0.28):
						_add_box(box_xforms, box_cols, Vector3(cx, 0.22, cz), Vector3(0.20, 0.44, 0.20), Color(0.42, 0.30, 0.18))
						_add_box(box_xforms, box_cols, Vector3(cx, 0.48, cz), Vector3(0.86, 0.08, 0.86), Color(0.58, 0.42, 0.25))
						for bi in range(4):
							for bj in range(4):
								var sq_col := Color(0.92, 0.88, 0.76) if (bi + bj) % 2 == 0 else Color(0.22, 0.20, 0.18)
								var bx := cx + (float(bi) - 1.5) * 0.15
								var bz := cz + (float(bj) - 1.5) * 0.15
								_add_box(box_xforms, box_cols, Vector3(bx, 0.535, bz), Vector3(0.15, 0.02, 0.15), sq_col)
						_add_shadow(sh_xforms, sh_cols, cx, cz, 1.1, 1.05, 0.28)
				31: # Sandbag (program-drawn, PNG pending)
					_add_box(box_xforms, box_cols, Vector3(cx, 0.16, cz), Vector3(0.9, 0.32, 0.5), Color(0.63, 0.55, 0.38))
					_add_box(box_xforms, box_cols, Vector3(cx, 0.42, cz), Vector3(0.7, 0.24, 0.44), Color(0.56, 0.48, 0.33))
					_add_shadow(sh_xforms, sh_cols, cx, cz, 1.0, 0.7, 0.28)
				32: # Trap: flat jaw disc, red centre when armed
					_add_cyl(cyl_xforms, cyl_cols, Vector3(cx, 0.05, cz), Vector3(0.7, 0.1, 0.7), Color(0.55, 0.57, 0.60) if bool(o.get("armed", true)) else Color(0.35, 0.36, 0.38))
					_add_cyl(cyl_xforms, cyl_cols, Vector3(cx, 0.12, cz), Vector3(0.2, 0.08, 0.2), Color(0.90, 0.28, 0.30) if bool(o.get("armed", true)) else Color(0.33, 0.33, 0.33))
				33: # Turret: base + dome + barrel
					_add_box(box_xforms, box_cols, Vector3(cx, 0.25, cz), Vector3(0.62, 0.5, 0.62), Color(0.29, 0.31, 0.34))
					_add_cyl(cyl_xforms, cyl_cols, Vector3(cx, 0.62, cz), Vector3(0.52, 0.3, 0.52), Color(0.37, 0.41, 0.45))
					_add_box(box_xforms, box_cols, Vector3(cx + 0.3, 0.72, cz), Vector3(0.55, 0.1, 0.12), Color(0.17, 0.18, 0.20))
					_add_shadow(sh_xforms, sh_cols, cx, cz, 0.95, 0.8, 0.3)
				34, 35: # Cooler / passive cooler
					_add_box(box_xforms, box_cols, Vector3(cx, 0.34, cz), Vector3(0.72, 0.68, 0.72), Color(0.49, 0.55, 0.59) if kind == 34 else Color(0.60, 0.54, 0.41))
					_add_cyl(cyl_xforms, cyl_cols, Vector3(cx, 0.72, cz), Vector3(0.44, 0.08, 0.44), Color(0.24, 0.27, 0.31))
					_add_shadow(sh_xforms, sh_cols, cx, cz, 0.95, 0.8, 0.3)
				36: # Vent
					_add_box(box_xforms, box_cols, Vector3(cx, 0.3, cz), Vector3(0.64, 0.6, 0.3), Color(0.42, 0.45, 0.49))
				37: # Drying rack
					_add_box(box_xforms, box_cols, Vector3(cx, 0.45, cz), Vector3(0.8, 0.08, 0.12), Color(0.48, 0.36, 0.24))
					_add_box(box_xforms, box_cols, Vector3(cx, 0.28, cz), Vector3(0.6, 0.36, 0.08), Color(0.69, 0.42, 0.29))
				38: # Hydroponics basin
					_add_box(box_xforms, box_cols, Vector3(cx, 0.24, cz), Vector3(0.84, 0.48, 0.84), Color(0.36, 0.42, 0.48))
					_add_box(box_xforms, box_cols, Vector3(cx, 0.52, cz), Vector3(0.72, 0.08, 0.72), Color(0.50, 0.72, 0.79))
				39: # Tent: canvas prism approximated by stacked boxes
					_add_box(box_xforms, box_cols, Vector3(cx, 0.3, cz), Vector3(2.1, 0.6, 1.9), Color(0.54, 0.48, 0.32))
					_add_box(box_xforms, box_cols, Vector3(cx, 0.85, cz), Vector3(1.2, 0.55, 1.9), Color(0.66, 0.58, 0.37))
					_add_shadow(sh_xforms, sh_cols, cx, cz, 2.2, 2.0, 0.3)
				40: # Auto door
					_add_box(box_xforms, box_cols, Vector3(cx, 0.5, cz), Vector3(0.9, 1.0, 0.18), Color(0.42, 0.50, 0.58))
				42: # T-WEB-112 bridge: plank deck + rails over water
					var ew := 0
					var ns := 0
					if bridge_cells.has(Vector2i(ox - 1, oy)): ew += 2
					if bridge_cells.has(Vector2i(ox + 1, oy)): ew += 2
					if bridge_cells.has(Vector2i(ox, oy - 1)): ns += 2
					if bridge_cells.has(Vector2i(ox, oy + 1)): ns += 2
					var terr_b: Array = snap.get("terrain", []) \
						if snap.get("terrain") is Array else []
					var bw := int(snap.get("w", 0))
					for d in [Vector2i(-1, 0), Vector2i(1, 0),
							Vector2i(0, -1), Vector2i(0, 1)]:
						var nx: int = ox + d.x
						var ny: int = oy + d.y
						var nc := 0
						if bw > 0 and nx >= 0 and ny >= 0 \
								and ny * bw + nx < terr_b.size():
							nc = int(terr_b[ny * bw + nx])
						if nc not in [5, 6]:
							if d.x != 0: ew += 1
							else: ns += 1
					var horiz := ew >= ns
					var deck_sz := Vector3(1.04, 0.08, 0.72) if horiz \
						else Vector3(0.72, 0.08, 1.04)
					_add_box(box_xforms, box_cols,
						Vector3(cx, 0.10, cz), deck_sz,
						Color(0.60, 0.46, 0.28))
					for sgn in [-1.0, 1.0]:
						var rail_pos := Vector3(cx, 0.24,
							cz + sgn * 0.44) if horiz else \
							Vector3(cx + sgn * 0.44, 0.24, cz)
						var rail_sz := Vector3(1.04, 0.06, 0.06) \
							if horiz else Vector3(0.06, 0.06, 1.04)
						_add_box(box_xforms, box_cols, rail_pos,
							rail_sz, Color(0.42, 0.31, 0.16))
						for u in [-0.46, 0.0, 0.46]:
							var post_pos := Vector3(cx + u, 0.17,
								cz + sgn * 0.44) if horiz else \
								Vector3(cx + sgn * 0.44, 0.17, cz + u)
							_add_box(box_xforms, box_cols, post_pos,
								Vector3(0.07, 0.20, 0.07),
								Color(0.36, 0.26, 0.15))
				41: # Machining bench
					_add_box(box_xforms, box_cols, Vector3(cx, 0.3, cz), Vector3(0.9, 0.6, 0.7), Color(0.38, 0.42, 0.46))
					_add_box(box_xforms, box_cols, Vector3(cx, 0.66, cz), Vector3(0.5, 0.12, 0.3), Color(0.65, 0.68, 0.70))
				5:
					pass
				_:
					_add_box(box_xforms, box_cols, Vector3(cx, 0.24, cz), Vector3(0.66, 0.48, 0.66), Color(0.62, 0.56, 0.48))

	# Mineral / resource nodes (batched in same mm_world_sprites!)
	# T-WEB-94 ore IS the rock (RimWorld: ore tile = natural wall
	# tile): flat ore flecks flush with the rock surface, global
	# coords so clusters read as one vein; no band slab, no nugget
	# boxes, no billboard, no shadow. Flat resources keep both.
	var vein_cols := {
		"stone": Color(0.54, 0.52, 0.47), "iron": Color(0.36, 0.38, 0.40),
		"copper": Color(0.61, 0.35, 0.21), "gold": Color(0.69, 0.54, 0.20),
		"coal": Color(0.20, 0.20, 0.18)}
	var terr25: Array = snap.get("terrain", [])
	var tw25 := int(snap.get("w", 0))
	var resources = snap.get("resources", [])
	if resources is Array:
		for res_node in resources:
			if not (res_node is Dictionary):
				continue
			var rkind := str(res_node.get("kind", "stone"))
			var vxi := int(floor(float(res_node.get("x", 0.0))))
			var vyi := int(floor(float(res_node.get("y", 0.0))))
			if vein_cols.has(rkind) and tw25 > 0 \
					and vyi * tw25 + vxi >= 0 \
					and vyi * tw25 + vxi < terr25.size() \
					and int(terr25[vyi * tw25 + vxi]) == 8:
				var vcol: Color = vein_cols[rkind]
				for gy in range(4):
					for gx in range(4):
						var vh := _tile_hash(vxi * 4 + gx, vyi * 4 + gy)
						if vh > 0.92:
							continue
						var vsz := 0.13 + _tile_hash(vxi * 4 + gx + 107, vyi * 4 + gy) * 0.18
						_add_box(box_xforms, box_cols,
							Vector3(float(vxi) + (float(gx) + 0.12 + _tile_hash(vxi * 4 + gx + 101, vyi * 4 + gy) * 0.76) / 4.0,
								0.012,
								float(vyi) + (float(gy) + 0.12 + _tile_hash(vxi * 4 + gx, vyi * 4 + gy + 103) * 0.76) / 4.0),
							Vector3(vsz, 0.024, vsz * 0.8),
							vcol.lightened(0.22) if vh < 0.16 else vcol)
				continue
			var rkey := "res_" + rkind
			if not uvs.has(rkey):
				rkey = "res_stone" if uvs.has("res_stone") else ""
			if rkey == "":
				continue
			var rxi := int(floor(float(res_node.get("x", 0.0))))
			var ryi := int(floor(float(res_node.get("y", 0.0))))
			var rth := _tile_hash(rxi, ryi)
			var rx := float(rxi) + 0.5
			var rz := float(ryi) + 0.68 + float(posmod(rxi, 32)) * 0.0045 + rth * 0.020
			var ruv: Rect2 = uvs[rkey]
			var rsz: Vector2i = sizes[rkey]
			var rar := float(rsz.x) / maxf(1.0, float(rsz.y))
			var rw := 0.96 * clampf(rar, 0.85, 1.35)
			var rh := rw / rar
			ws_items.append({
				"xform": Transform3D(Basis.from_scale(Vector3(rw, rh, 1.0)), Vector3(rx, 0.0, rz)),
				"col": Color(1.0, 1.0, 1.0, 0.0), # sway weight = 0 for rocks
				"custom": Color(ruv.position.x, ruv.position.y, ruv.size.x, ruv.size.y),
				"z": rz,
			})
			sh_xforms.append(Transform3D(Basis.from_scale(Vector3(rw * 0.92, 1.0, rw * 0.55)), Vector3(rx, 0.015, rz)))
			sh_cols.append(Color(1, 1, 1, 0.36))

	# Sort world sprites back-to-front by world Z to keep alpha-prepass blending clean.
	ws_items.sort_custom(func(a: Dictionary, b: Dictionary) -> bool:
		return float(a["z"]) < float(b["z"]))

	# Upload MultiMeshes
	var mm_ws := _ensure_mm_capacity(mm_world_sprites, ws_items.size())
	for i in range(ws_items.size()):
		var it: Dictionary = ws_items[i]
		mm_ws.set_instance_transform(i, it["xform"])
		mm_ws.set_instance_color(i, it["col"])
		mm_ws.set_instance_custom_data(i, it["custom"])

	var mm_w := _ensure_mm_capacity(mm_walls, wall_xforms.size())
	for i in range(wall_xforms.size()):
		mm_w.set_instance_transform(i, wall_xforms[i])
		mm_w.set_instance_color(i, wall_cols[i])

	var mm_b := _ensure_mm_capacity(mm_box_props, box_xforms.size())
	for i in range(box_xforms.size()):
		mm_b.set_instance_transform(i, box_xforms[i])
		mm_b.set_instance_color(i, box_cols[i])

	var mm_c := _ensure_mm_capacity(mm_cyl_props, cyl_xforms.size())
	for i in range(cyl_xforms.size()):
		mm_c.set_instance_transform(i, cyl_xforms[i])
		mm_c.set_instance_color(i, cyl_cols[i])

	var mm_sh := _ensure_mm_capacity(mm_static_shadows, sh_xforms.size())
	for i in range(sh_xforms.size()):
		mm_sh.set_instance_transform(i, sh_xforms[i])
		mm_sh.set_instance_color(i, sh_cols[i])

	_sync_dynamic_props(wanted_doors, wanted_turbines)

	stat_world_sprites = ws_items.size()
	stat_walls = wall_xforms.size()
	stat_props = box_xforms.size() + cyl_xforms.size()
	stat_shadows = sh_xforms.size()


# WaterTank level fraction 0..1, or -1 when the snapshot has
# no capacity/level fields (older core: stored_count only).
# Mirrors main.gd _tank_level; empty tank reads 0.
func _tank_level_frac(obj: Dictionary) -> float:
	if obj.get("tank_level_pct", null) != null:
		return clampf(float(obj["tank_level_pct"]) / 100.0, 0.0, 1.0)
	var capacity := float(obj.get("tank_capacity", 0.0))
	if capacity <= 0.0:
		return -1.0
	var amount := 0.0
	if obj.get("stored_amount", null) != null:
		amount = maxf(0.0, float(obj["stored_amount"]))
	elif obj.get("stored_count", null) != null:
		amount = maxf(0.0, float(obj["stored_count"]))
	return clampf(amount / capacity, 0.0, 1.0)


func _tank_color(item: String) -> Color:
	match item:
		"clean_water":
			return Color(0.22, 0.52, 0.84)
		"raw_water":
			return Color(0.42, 0.58, 0.44)
		_:
			return Color(0.80, 0.58, 0.24)


func _add_box(xforms: Array[Transform3D], cols: Array[Color], pos: Vector3, scale_v: Vector3, col: Color) -> void:
	xforms.append(Transform3D(Basis.from_scale(scale_v), pos))
	cols.append(col)


func _add_cyl(xforms: Array[Transform3D], cols: Array[Color], pos: Vector3, scale_v: Vector3, col: Color) -> void:
	xforms.append(Transform3D(Basis.from_scale(scale_v), pos))
	cols.append(col)


func _add_shadow(xforms: Array[Transform3D], cols: Array[Color], cx: float, cz: float, sx: float, sz: float, alpha: float) -> void:
	xforms.append(Transform3D(Basis.from_scale(Vector3(sx, 1.0, sz)), Vector3(cx, 0.015, cz)))
	cols.append(Color(1.0, 1.0, 1.0, alpha))


func _sync_dynamic_props(wanted_doors: Dictionary, wanted_turbines: Dictionary) -> void:
	for k in door_nodes.keys():
		if not wanted_doors.has(k):
			(door_nodes[k] as Node).queue_free()
			door_nodes.erase(k)
	for k in wanted_doors.keys():
		if door_nodes.has(k):
			continue
		var cell: Vector2i = k
		var mi := MeshInstance3D.new()
		var bm := BoxMesh.new()
		bm.size = Vector3(0.84, 0.72, 0.14)
		mi.mesh = bm
		var sm := StandardMaterial3D.new()
		sm.shading_mode = BaseMaterial3D.SHADING_MODE_UNSHADED
		sm.albedo_color = Color(0.54, 0.41, 0.27)
		mi.material_override = sm
		mi.cast_shadow = GeometryInstance3D.SHADOW_CASTING_SETTING_OFF
		mi.position = Vector3(float(cell.x) + 0.5, 0.36, float(cell.y) + 0.5)
		dyn_props_root.add_child(mi)
		door_nodes[k] = mi

	for k in turbine_nodes.keys():
		if not wanted_turbines.has(k):
			(turbine_nodes[k] as Node).queue_free()
			turbine_nodes.erase(k)
	for k in wanted_turbines.keys():
		if turbine_nodes.has(k):
			continue
		var cell: Vector2i = k
		var hub := Node3D.new()
		hub.position = Vector3(float(cell.x) + 0.5, 1.72, float(cell.y) + 0.5)
		var bmat := StandardMaterial3D.new()
		bmat.shading_mode = BaseMaterial3D.SHADING_MODE_UNSHADED
		bmat.albedo_color = Color(0.90, 0.86, 0.78)
		for bi in range(3):
			var bm := BoxMesh.new()
			bm.size = Vector3(0.11, 0.68, 0.04)
			var blade := MeshInstance3D.new()
			blade.mesh = bm
			blade.material_override = bmat
			blade.cast_shadow = GeometryInstance3D.SHADOW_CASTING_SETTING_OFF
			var pivot := Node3D.new()
			pivot.rotation = Vector3(0.0, 0.0, float(bi) * TAU / 3.0)
			blade.position = Vector3(0.0, 0.34, 0.06)
			pivot.add_child(blade)
			hub.add_child(pivot)
		dyn_props_root.add_child(hub)
		turbine_nodes[k] = hub


func _rebuild_semi_dynamic_layers(snap: Dictionary) -> void:
	# Crops (4-stage painterly billboard sprites, cleanly behind ground items)
	var s_uvs: Dictionary = static_atlas.get("uvs", {})
	var s_sizes: Dictionary = static_atlas.get("sizes", {})
	var crop_xforms: Array[Transform3D] = []
	var crop_cols: Array[Color] = []
	var crop_sprite_entries: Array[Dictionary] = []
	var crops = snap.get("crops", [])
	if crops is Array:
		for cr in crops:
			if not (cr is Dictionary):
				continue
			var cx_i := int(cr.get("x", 0))
			var cx := float(cx_i) + 0.5
			var cz := float(cr.get("y", 0)) + 0.44 + float(posmod(cx_i, 16)) * 0.001
			var csp := str(cr.get("crop", "potato"))
			var prog := clampf(float(cr.get("growth", cr.get("progress", 0.5))), 0.0, 1.0)
			var stage: int = host._crop_stage(prog)
			var ckey := "crop_%s_%d" % [csp, stage]
			if not s_uvs.has(ckey):
				ckey = "crop_potato_%d" % stage
			if s_uvs.has(ckey):
				var cuv: Rect2 = s_uvs[ckey]
				var csc := 0.70 if stage == 0 else (0.80 if stage == 1 else (0.88 if stage == 2 else 0.94))
				crop_sprite_entries.append({
					"xform": Transform3D(Basis.from_scale(Vector3(csc, csc, 1.0)), Vector3(cx, 0.0, cz)),
					"col": Color(1.0, 1.0, 1.0, 0.05 if stage == 0 else 0.28),
					"custom": Color(cuv.position.x, cuv.position.y, cuv.size.x, cuv.size.y),
					"z": cz,
				})
			else:
				var h_sc := lerpf(0.18, 1.15, prog)
				var w_sc := lerpf(0.35, 1.05, prog)
				crop_xforms.append(Transform3D(Basis.from_scale(Vector3(w_sc, h_sc, w_sc)), Vector3(cx, 0.175 * h_sc, float(cr.get("y", 0)) + 0.5)))
				crop_cols.append(Color(0.88, 0.74, 0.28) if prog >= 0.90 else Color(0.34, 0.66, 0.28))
	crop_sprite_entries.sort_custom(func(a: Dictionary, b: Dictionary) -> bool:
		return float(a["z"]) < float(b["z"]))
	var mm_crs := _ensure_mm_capacity(mm_crop_sprites, crop_sprite_entries.size())
	for i in range(crop_sprite_entries.size()):
		var cse: Dictionary = crop_sprite_entries[i]
		mm_crs.set_instance_transform(i, cse["xform"])
		mm_crs.set_instance_color(i, cse["col"])
		mm_crs.set_instance_custom_data(i, cse["custom"])
	var mm_cr := _ensure_mm_capacity(mm_crops, crop_xforms.size())
	for i in range(crop_xforms.size()):
		mm_cr.set_instance_transform(i, crop_xforms[i])
		mm_cr.set_instance_color(i, crop_cols[i])

	# Ground items (deterministic sub-tile fan-out cleanly IN FRONT of crops)
	var item_xforms: Array[Transform3D] = []
	var item_cols: Array[Color] = []
	var item_sprite_entries: Array[Dictionary] = []
	var ish_xforms: Array[Transform3D] = []
	var ish_cols: Array[Color] = []
	var items = snap.get("items", [])
	if items is Array:
		var grouped_items: Dictionary = host._group_items_by_cell(items)
		for cell_v in grouped_items.keys():
			var cell: Vector2i = cell_v
			var cell_list: Array = grouped_items[cell_v]
			var cnt_in_cell := cell_list.size()
			for si in range(cnt_in_cell):
				var it: Dictionary = cell_list[si]
				var lay: Dictionary = host._item_slot_layout(si, cnt_in_cell)
				var off: Vector2 = lay["off"]
				var sc: float = lay["scale"]
				var ix := float(cell.x) + 0.5 + off.x
				var iz := float(cell.y) + 0.72 + off.y + float(si) * 0.004 + float(posmod(cell.x, 16)) * 0.001
				var iname := str(it.get("item", ""))
				var ikey := "item_" + iname
				if s_uvs.has(ikey):
					var iuv: Rect2 = s_uvs[ikey]
					var isz: Vector2i = s_sizes.get(ikey, Vector2i(128, 128))
					var iar := float(isz.x) / maxf(1.0, float(isz.y))
					var max_d := 0.72 * sc
					var iw := max_d
					var ih := iw / iar
					if ih > max_d:
						ih = max_d
						iw = ih * iar
					item_sprite_entries.append({
						"xform": Transform3D(Basis.from_scale(Vector3(iw, ih, 1.0)), Vector3(ix, 0.02, iz)),
						"col": Color(1.06, 1.06, 1.06, 0.0), # sway weight = 0, slight clarity pop
						"custom": Color(iuv.position.x, iuv.position.y, iuv.size.x, iuv.size.y),
						"z": iz,
					})
					ish_xforms.append(Transform3D(Basis.from_scale(Vector3(0.58 * sc, 1.0, 0.36 * sc)), Vector3(ix, 0.015, iz)))
					ish_cols.append(Color(1, 1, 1, 0.30))
				else:
					var icol := Color(0.86, 0.66, 0.36)
					if iname == "food" or iname == "preserved_food":
						icol = Color(0.86, 0.42, 0.36)
					elif iname == "wood":
						icol = Color(0.60, 0.40, 0.22)
					elif iname == "plank":
						icol = Color(0.76, 0.56, 0.32)
					elif iname.contains("water"):
						icol = Color(0.36, 0.68, 0.92)
					item_xforms.append(Transform3D(Basis.from_scale(Vector3(sc, sc, sc)), Vector3(ix, 0.14 * sc, iz)))
					item_cols.append(icol)
	item_sprite_entries.sort_custom(func(a: Dictionary, b: Dictionary) -> bool:
		return float(a["z"]) < float(b["z"]))
	var mm_is := _ensure_mm_capacity(mm_item_sprites, item_sprite_entries.size())
	for i in range(item_sprite_entries.size()):
		var ise: Dictionary = item_sprite_entries[i]
		mm_is.set_instance_transform(i, ise["xform"])
		mm_is.set_instance_color(i, ise["col"])
		mm_is.set_instance_custom_data(i, ise["custom"])
	var mm_ish := _ensure_mm_capacity(mm_item_shadows, ish_xforms.size())
	for i in range(ish_xforms.size()):
		mm_ish.set_instance_transform(i, ish_xforms[i])
		mm_ish.set_instance_color(i, ish_cols[i])
	var mm_it := _ensure_mm_capacity(mm_items, item_xforms.size())
	for i in range(item_xforms.size()):
		mm_it.set_instance_transform(i, item_xforms[i])
		mm_it.set_instance_color(i, item_cols[i])

	# Blueprints (translucent washi ghosts)
	var bp_xforms: Array[Transform3D] = []
	var bp_cols: Array[Color] = []
	var bps = snap.get("blueprints", [])
	if bps is Array:
		for bp in bps:
			if not (bp is Dictionary):
				continue
			if bool(bp.get("done", false)) or bool(bp.get("cancelled", false)):
				continue
			var bx := float(bp.get("x", 0)) + 0.5
			var bz := float(bp.get("y", 0)) + 0.5
			var total := float(bp.get("work_total", 0.0))
			var left := float(bp.get("work_left", 0.0))
			var prog := clampf(1.0 - left / total, 0.0, 1.0) if total > 0.0 else 0.0
			var h_sc := lerpf(0.35, 1.0, prog)
			bp_xforms.append(Transform3D(Basis.from_scale(Vector3(1.0, h_sc, 1.0)), Vector3(bx, 0.275 * h_sc, bz)))
			bp_cols.append(Color(0.95, 0.90, 0.80, 0.42).lerp(Color(0.55, 0.86, 0.58, 0.55), prog))
	var mm_bp := _ensure_mm_capacity(mm_blueprints, bp_xforms.size())
	for i in range(bp_xforms.size()):
		mm_bp.set_instance_transform(i, bp_xforms[i])
		mm_bp.set_instance_color(i, bp_cols[i])


func update_frame(delta: float, elapsed: float, day_tint: Color, darkness: float, wind_amt: float, zoom_val: float) -> void:
	if not active or not host or cached_snap.is_empty():
		return
	cur_elapsed = elapsed
	cur_day_tint = day_tint
	cur_darkness = darkness
	cur_wind = wind_amt
	cur_zoom = maxf(zoom_val, 0.05)
	macro_lod = cur_zoom < MACRO_LOD_ZOOM

	if dynamic_dirty:
		_rebuild_semi_dynamic_layers(cached_snap)
		dynamic_dirty = false

	# Update shared shader uniforms (once per frame, O(1))
	var tint_v := Vector3(day_tint.r, day_tint.g, day_tint.b)
	terrain_mat.set_shader_parameter("day_tint", tint_v)
	var wth: Dictionary = host._weather()
	var snow := float(wth["precipitation"]) if str(wth["kind"]) == "snow" else 0.0
	var sb := snappedf(snow, 0.1)
	if sb != last_snow_bucket:
		last_snow_bucket = sb
		terrain_mat.set_shader_parameter("snow_cover", sb)
	billboard_mat.set_shader_parameter("day_tint", tint_v)
	billboard_mat.set_shader_parameter("wind_strength", 0.042 * maxf(0.2, wind_amt))
	prop_mat.set_shader_parameter("day_tint", tint_v)
	bp_mat.albedo_color = Color(day_tint.r * 0.92, day_tint.g * 0.94, day_tint.b * 0.98, lerpf(1.0, 0.56, clampf(darkness, 0.0, 1.0)))
	env_res.background_color = Color(0.11, 0.14, 0.12) * day_tint

	# Dynamic LOD: hide shadows in macro overview
	mm_static_shadows.visible = not macro_lod
	mm_dyn_shadows.visible = not macro_lod

	# Compute visible ground tile bounds (viewport culling)
	var vp_size := get_viewport().get_visible_rect().size
	var tl := screen_to_tile_pos(Vector2.ZERO)
	var br := screen_to_tile_pos(vp_size)
	var vx0 := minf(tl.x, br.x) - 2.5
	var vx1 := maxf(tl.x, br.x) + 2.5
	var vz0 := minf(tl.y, br.y) - 2.5
	var vz1 := maxf(tl.y, br.y) + 2.5

	# Rotate wind turbines & swing doors
	for k in turbine_nodes.keys():
		var hub: Node3D = turbine_nodes[k]
		hub.rotation.z = -elapsed * 1.6 - _tile_hash(k.x, k.y) * TAU
	var pawns: Array = cached_snap.get("pawns", []) if cached_snap.get("pawns") is Array else []
	for k in door_nodes.keys():
		var cell: Vector2i = k
		var near := false
		for p in pawns:
			if p is Dictionary and absi(int(p.get("x", -99)) - cell.x) + absi(int(p.get("y", -99)) - cell.y) <= 1:
				near = true
				break
		var dkey := "%d,%d" % [cell.x, cell.y]
		var amt := float(host.door_open.get(dkey, 0.0))
		amt = lerpf(amt, 1.0 if near else 0.0, clampf(delta * 10.0, 0.0, 1.0))
		host.door_open[dkey] = amt
		var mi: MeshInstance3D = door_nodes[k]
		mi.position = Vector3(float(cell.x) + 0.5 - amt * 0.42, 0.36, float(cell.y) + 0.5)
		mi.scale = Vector3(1.0 - amt * 0.65, 1.0, 1.0)

	# Warm lights (soft Gaussian additive quads with overlap attenuation so lamps never blow out)
	var vis_lights: Array[Dictionary] = []
	for ls in light_sources:
		var lpos: Vector3 = ls["pos"]
		var rad: float = ls["radius"]
		if lpos.x + rad < vx0 or lpos.x - rad > vx1 or lpos.z + rad < vz0 or lpos.z - rad > vz1:
			continue
		vis_lights.append(ls)
	var l_xforms: Array[Transform3D] = []
	var l_cols: Array[Color] = []
	var base_e := lerpf(0.05, 0.44, clampf(darkness, 0.0, 1.0))
	for i in range(vis_lights.size()):
		var ls: Dictionary = vis_lights[i]
		var lpos: Vector3 = ls["pos"]
		var rad: float = ls["radius"]
		var overlap_cnt := 0.0
		var thresh_sq := (rad * 1.4) * (rad * 1.4)
		for j in range(vis_lights.size()):
			if i == j:
				continue
			var opos: Vector3 = vis_lights[j]["pos"]
			if lpos.distance_squared_to(opos) < thresh_sq:
				overlap_cnt += 1.0
		var damp := 1.0 / sqrt(1.0 + overlap_cnt * 0.85)
		var flick := 1.0 + 0.06 * sin(elapsed * 7.0 + float(ls["phase"]))
		var e := clampf(base_e * flick * damp, 0.0, 0.52)
		var col := Color(1.0, 0.72, 0.42, e) if bool(ls["burning"]) else Color(COL_WARM_LIGHT.r, COL_WARM_LIGHT.g, COL_WARM_LIGHT.b, e * 0.88)
		l_xforms.append(Transform3D(Basis.from_scale(Vector3(rad * 2.15, 1.0, rad * 2.15)), lpos))
		l_cols.append(col)
	var mm_li := _ensure_mm_capacity(mm_warm_lights, l_xforms.size())
	for i in range(l_xforms.size()):
		mm_li.set_instance_transform(i, l_xforms[i])
		mm_li.set_instance_color(i, l_cols[i])
	stat_lights = l_xforms.size()

	# Dynamic Sprite3D entity pool + dynamic shadows
	_update_dynamic_entities(vx0, vz0, vx1, vz1)
	# 3D ground overlays (wires, selection rings, job target, tool preview)
	_update_ground_overlays(vx0, vz0, vx1, vz1)


func _create_entity_sprite() -> Sprite3D:
	var sp := Sprite3D.new()
	sp.texture = entity_atlas.get("texture", null)
	sp.region_enabled = true
	sp.billboard = BaseMaterial3D.BILLBOARD_DISABLED
	sp.alpha_cut = SpriteBase3D.ALPHA_CUT_OPAQUE_PREPASS
	sp.texture_filter = BaseMaterial3D.TEXTURE_FILTER_LINEAR_WITH_MIPMAPS
	sp.shaded = false
	sp.double_sided = true
	sp.cast_shadow = GeometryInstance3D.SHADOW_CASTING_SETTING_OFF
	dyn_sprites_root.add_child(sp)
	return sp


func _create_static_item_sprite() -> Sprite3D:
	var sp := Sprite3D.new()
	sp.texture = static_atlas.get("texture", null)
	sp.region_enabled = true
	sp.billboard = BaseMaterial3D.BILLBOARD_DISABLED
	sp.alpha_cut = SpriteBase3D.ALPHA_CUT_OPAQUE_PREPASS
	sp.texture_filter = BaseMaterial3D.TEXTURE_FILTER_LINEAR_WITH_MIPMAPS
	sp.shaded = false
	sp.double_sided = true
	sp.cast_shadow = GeometryInstance3D.SHADOW_CASTING_SETTING_OFF
	dyn_sprites_root.add_child(sp)
	return sp


func _get_or_create_sprite(dict: Dictionary, key: Variant) -> Sprite3D:
	var sp: Sprite3D = dict.get(key, null)
	if not is_instance_valid(sp):
		sp = _create_entity_sprite()
		dict[key] = sp
	sp.visible = true
	return sp


func _apply_sprite_frame(sp: Sprite3D, frame_key: String, r: Rect2i, sz: Vector2i, target_h: float, flip_h: bool, is_sleep: bool, sleep_len_t: float) -> void:
	var prev_key: String = str(sp.get_meta("_frame_key", ""))
	var prev_sleep: bool = bool(sp.get_meta("_is_sleep", false))
	var prev_flip: bool = bool(sp.get_meta("_flip_h", false))
	var prev_pitch: float = float(sp.get_meta("_inv_cos", -1.0))

	if prev_key != frame_key or prev_sleep != is_sleep:
		if prev_key.begins_with("app_"):
			sp.texture = entity_atlas.get("texture", null)
			sp.region_enabled = true
		sp.region_rect = Rect2(r.position, r.size)
		if is_sleep:
			sp.centered = true
			sp.offset = Vector2.ZERO
			sp.pixel_size = sleep_len_t / maxf(1.0, float(sz.y))  # vertical sprite: height = body length
			sp.rotation = Vector3(-PI * 0.5, 0.0, 0.0)  # lay flat, head north; no yaw (sprite already vertical)
			sp.scale = Vector3.ONE
		else:
			sp.centered = false
			sp.offset = Vector2(-float(sz.x) * 0.5, 0.0)
			sp.pixel_size = target_h / maxf(1.0, float(sz.y))
			sp.rotation = Vector3.ZERO
			sp.scale = Vector3(1.0, inv_cos_pitch, 1.0)
		sp.set_meta("_frame_key", frame_key)
		sp.set_meta("_is_sleep", is_sleep)
		sp.set_meta("_inv_cos", inv_cos_pitch)
	elif not is_sleep and not is_equal_approx(prev_pitch, inv_cos_pitch):
		sp.scale = Vector3(1.0, inv_cos_pitch, 1.0)
		sp.set_meta("_inv_cos", inv_cos_pitch)

	if prev_flip != flip_h:
		sp.flip_h = flip_h
		sp.set_meta("_flip_h", flip_h)



func _appearance_texture(p: Dictionary, frame_name: String) -> Texture2D:
	# T-ART-10: composite base+hair+clothing+hat+held with tint,
	# cached per appearance+frame (2.5D atlas bypass for custom).
	var a = p.get("appearance", null)
	if not (a is Dictionary) or not bool(a.get("custom", false)):
		return null
	var d := "front"
	var pose := frame_name
	if frame_name.ends_with("_side"):
		d = "side"
		pose = frame_name.trim_suffix("_side")
	elif frame_name == "work_back":
		d = "back"
		pose = "work"
	if pose not in ["idle", "walk1", "walk2", "work", "carry", "talk"]:
		return null
	var ckey := "%s|%s|%s|%s|%s|%s|%s|%s|%s|%s" % [str(a.get("body","")), str(a.get("skin_hex","")), str(a.get("hair","")), str(a.get("hair_hex","")), str(a.get("clothing_style","")), str(a.get("clothing_hex","")), str(a.get("hat","")), str(p.get("weapon","")), d, pose]
	if app_tex_cache.has(ckey):
		return app_tex_cache[ckey]
	var layers: Array = []
	var body: Texture2D = host.app_textures.get("body_base_%s_%s" % [d, pose], null)
	if body == null:
		body = host.app_textures.get("body_base_%s_idle" % d, null)
	if body == null:
		return null
	layers.append([body, str(a.get("skin_hex", ""))])
	var cloth: Texture2D = host.app_textures.get("clothing_%s_%s_%s" % [host._app_style(str(a.get("clothing_style", "tunic"))), d, pose], null)
	if cloth == null:
		cloth = host.app_textures.get("clothing_%s_%s_idle" % [host._app_style(str(a.get("clothing_style", "tunic"))), d], null)
	if cloth != null and str(p.get("clothing", "")) != "":
		layers.append([cloth, str(a.get("clothing_hex", ""))])
	var hair: Texture2D = host.app_textures.get("hair_%s_%s_%s" % [host._app_style(str(a.get("hair", "short"))), d, pose], null)
	if hair == null:
		hair = host.app_textures.get("hair_%s_%s_idle" % [host._app_style(str(a.get("hair", "short"))), d], null)
	if hair != null:
		layers.append([hair, str(a.get("hair_hex", ""))])
	var hat_id: String = host._app_style(str(a.get("hat", "none")))
	if hat_id != "none" and hat_id != "":
		var hat: Texture2D = host.app_textures.get("hat_%s_%s_%s" % [hat_id, d, pose], null)
		if hat == null:
			hat = host.app_textures.get("hat_%s_%s_idle" % [hat_id, d], null)
		if hat != null:
			layers.append([hat, ""])
	var weapon := str(p.get("weapon", ""))
	if weapon != "" and weapon != "<null>":
		var hd := "side" if d == "back" else d
		var held: Texture2D = host.app_textures.get("held_%s_%s_%s" % [weapon, hd, pose], null)
		if held == null:
			held = host.app_textures.get("held_%s_%s_idle" % [weapon, hd], null)
		if held != null:
			layers.append([held, ""])
	var img := Image.create(120, 160, false, Image.FORMAT_RGBA8)
	for layer in layers:
		var limg: Image = (layer[0] as Texture2D).get_image()
		if limg == null:
			continue
		if limg.get_format() != Image.FORMAT_RGBA8:
			limg.convert(Image.FORMAT_RGBA8)
		var hex := str(layer[1])
		if hex != "":
			var tint := Color.html(hex)
			for yy in range(limg.get_height()):
				for xx in range(limg.get_width()):
					var px := limg.get_pixel(xx, yy)
					if px.a > 0.0:
						limg.set_pixel(xx, yy, Color(px.r * tint.r, px.g * tint.g, px.b * tint.b, px.a))
		img.blend_rect(limg, Rect2i(0, 0, limg.get_width(), limg.get_height()), Vector2i.ZERO)
	var tex := ImageTexture.create_from_image(img)
	if app_tex_cache.size() > 256:
		app_tex_cache.clear()
	app_tex_cache[ckey] = tex
	return tex

func _update_dynamic_entities(vx0: float, vz0: float, vx1: float, vz1: float) -> void:
	var rects: Dictionary = entity_atlas.get("rects", {})
	var sizes: Dictionary = entity_atlas.get("sizes", {})
	var tile_px: float = host.TILE
	var vis_count := 0
	var dsh_xforms: Array[Transform3D] = []
	var dsh_cols: Array[Color] = []

	var seen_pawns: Dictionary = {}
	var seen_carry: Dictionary = {}
	var seen_animals: Dictionary = {}
	var seen_hostiles: Dictionary = {}
	var seen_caravan := false
	var s_rects: Dictionary = static_atlas.get("rects", {})
	var s_sizes: Dictionary = static_atlas.get("sizes", {})

	# 1. Pawns (stable Sprite3D per pid + debounced moving state + Z micro-bias)
	var pawns: Array = cached_snap.get("pawns", []) if cached_snap.get("pawns") is Array else []
	for p in pawns:
		if not (p is Dictionary):
			continue
		var pid := int(p.get("id", -1))
		var wp: Vector2 = host._pawn_world_pos(p)
		if pawn_prev_pos.has(pid):
			var prev_wp: Vector2 = pawn_prev_pos[pid]
			if wp.distance_squared_to(prev_wp) > 0.04 or float(host.pawn_vis_t.get(pid, 1.0)) < 0.99:
				pawn_last_move[pid] = cur_elapsed
		pawn_prev_pos[pid] = wp
		var tx := wp.x / tile_px
		var tz := wp.y / tile_px
		if tx < vx0 or tx > vx1 or tz < vz0 or tz > vz1:
			continue
		var alive := bool(p.get("alive", true))
		var away := bool(p.get("away", false))
		var sp_name := str(p.get("species", "Human"))
		var jv = p.get("job", null)
		var job_raw := "" if (jv == null or str(jv) == "") else str(jv)
		var moving := (cur_elapsed - float(pawn_last_move.get(pid, -99.0))) < 0.32
		var frame_name: String = host._pawn_frame_name(p, job_raw, moving) if alive else "downed"
		var sp_pid: int = host._pawn_sprite_id(pid, sp_name, int(p.get("char_index", -1)) if p.get("char_index", null) != null else -1)
		# T-ART-07: work_back rides host._pawn_frame_name + pawn_frames
		# atlas keys; missing PNG falls back work_back->work below.
		var key := "p%d_%s" % [sp_pid, frame_name]
		if not rects.has(key) and host.FRAME_FALLBACK.has(frame_name):
			key = "p%d_%s" % [sp_pid, str(host.FRAME_FALLBACK[frame_name])]
		if not rects.has(key):
			key = "p%d_idle" % sp_pid
		if not rects.has(key):
			continue
		seen_pawns[pid] = true
		var r: Rect2i = rects[key]
		var sz: Vector2i = sizes[key]
		var sp := _get_or_create_sprite(pawn_sprites, pid)
		vis_count += 1
		var flip := float(host.pawn_facing.get(pid, 1.0)) < 0.0
		var z_slot := absi(pid) % 32
		var z_bias := float(z_slot) * 0.0025
		sp.sorting_offset = float(z_slot) * 0.01
		var mod := Color(1, 1, 1, 0.35) if away else (Color.WHITE if alive else Color(0.55, 0.55, 0.55, 0.9))
		var entity_tint := cur_day_tint.lerp(Color.WHITE, clampf(cur_darkness * 0.22, 0.0, 0.16))
		sp.modulate = mod * entity_tint
		if frame_name in ["sleep", "downed"]:
			var cell := Vector2i(int(p.get("x", 0)), int(p.get("y", 0)))
			var obj_v = host.obj_map.get(cell, null)
			var bag: bool = obj_v is Dictionary and int(obj_v.get("kind", 0)) == 19
			var ar := float(sz.x) / maxf(1.0, float(sz.y))
			var max_len := 1.68 if bag else 1.40
			var max_wid := 0.85 if bag else 1.10
			var len_t := minf(max_len, max_wid / ar)
			_apply_sprite_frame(sp, key, r, sz, 1.50, flip, true, len_t)
			if frame_name == "downed":
				sp.position = Vector3(tx, 0.06, tz + 0.22 + z_bias)
			else:
				sp.position = Vector3(float(cell.x) + 0.5, 0.38 if not bag else 0.16, float(cell.y) + (0.06 if bag else 0.25) + z_bias)
		else:
			var bob := absf(sin(cur_elapsed * 7.5 + float(pid))) * 0.045 if (moving and alive) else 0.0
			_apply_sprite_frame(sp, key, r, sz, 1.50, flip, false, 0.0)
			var app_tex := _appearance_texture(p, frame_name)
			if app_tex != null:
				sp.texture = app_tex
				sp.region_enabled = false
				sp.centered = false
				sp.offset = Vector2(-60.0, 0.0)
				sp.pixel_size = 1.50 / 160.0
				sp.scale = Vector3(1.0, inv_cos_pitch, 1.0)
				sp.set_meta("_frame_key", "app_" + frame_name)
			sp.position = Vector3(tx, 0.02 + bob, tz + 0.22 + z_bias)
			dsh_xforms.append(Transform3D(Basis.from_scale(Vector3(0.82, 1.0, 0.44)), Vector3(tx, 0.02, tz + 0.22)))
			dsh_cols.append(Color(1, 1, 1, 0.12 if away else 0.40))
			if alive and not away:
				var carry_id: String = host._pawn_carrying_item(p)
				var ckey := "item_" + carry_id
				if carry_id != "" and s_rects.has(ckey):
					seen_carry[pid] = true
					var csp: Sprite3D = pawn_carry_sprites.get(pid, null)
					if not is_instance_valid(csp):
						csp = _create_static_item_sprite()
						pawn_carry_sprites[pid] = csp
					csp.visible = true
					var cr_rect: Rect2i = s_rects[ckey]
					var csz_v: Vector2i = s_sizes.get(ckey, Vector2i(128, 128))
					_apply_sprite_frame(csp, ckey, cr_rect, csz_v, 0.56, false, false, 0.0)
					csp.modulate = cur_day_tint.lerp(Color.WHITE, clampf(cur_darkness * 0.20, 0.0, 0.14))
					var face_dir := -1.0 if flip else 1.0
					csp.position = Vector3(tx + face_dir * 0.28, 0.34 + bob, tz + 0.27 + z_bias)
					csp.sorting_offset = sp.sorting_offset + 0.02

	# 2. Animals
	var animals: Array = cached_snap.get("animals", []) if cached_snap.get("animals") is Array else []
	for a in animals:
		if not (a is Dictionary):
			continue
		var asp := str(a.get("species", ""))
		var aid_key := "a" + str(a.get("id", asp))
		var vs: Dictionary = host._animal_visual_state(aid_key, float(a.get("x", 0)), float(a.get("y", 0)))
		var pos: Vector2 = vs["pos"]
		var tx := pos.x + 0.5
		var tz := pos.y + 0.85
		if tx < vx0 or tx > vx1 or tz < vz0 or tz > vz1:
			continue
		var moving := cur_elapsed - float(vs["last_move"]) < 0.7
		var afn: String = host._animal_frame_name(a, moving)
		var akey := "a_%s_%s" % [asp, afn]
		if not rects.has(akey):
			akey = "a_%s_idle" % asp
		if not rects.has(akey):
			continue
		seen_animals[aid_key] = true
		var ar_rect: Rect2i = rects[akey]
		var asz: Vector2i = sizes[akey]
		var sp := _get_or_create_sprite(animal_sprites, aid_key)
		vis_count += 1
		var target_w := float(ANIMAL_SCALE.get(asp, 0.90))
		var target_h := target_w * float(asz.y) / maxf(1.0, float(asz.x))
		if target_h > 1.15:
			target_h = 1.15
		var a_slot := absi(hash(aid_key)) % 32
		var a_bias := float(a_slot) * 0.0025 + 0.0012
		sp.sorting_offset = float(a_slot) * 0.01 + 0.005
		_apply_sprite_frame(sp, akey, ar_rect, asz, target_h, float(vs["face"]) < 0.0, false, 0.0)
		sp.position = Vector3(tx, 0.02, tz + a_bias)
		sp.modulate = cur_day_tint.lerp(Color.WHITE, clampf(cur_darkness * 0.20, 0.0, 0.14))
		dsh_xforms.append(Transform3D(Basis.from_scale(Vector3(0.75 * target_w, 1.0, 0.40 * target_w)), Vector3(tx, 0.02, tz)))
		dsh_cols.append(Color(1, 1, 1, 0.30))

	# 3. Hostiles (wolf frames or procedural raider)
	var hostiles: Array = cached_snap.get("hostiles", []) if cached_snap.get("hostiles") is Array else []
	for hv in hostiles:
		if not (hv is Dictionary):
			continue
		var hx := float(hv.get("x", 0)) + 0.5
		var hz := float(hv.get("y", 0)) + 0.55
		if hx < vx0 or hx > vx1 or hz < vz0 or hz > vz1:
			continue
		var alive := bool(hv.get("alive", true))
		var hid_key := "h" + str(hv.get("id", "0"))
		var hkey := "raider"
		if alive and str(hv.get("kind", "")) == "wolf":
			var wf := "walk1" if fmod(cur_elapsed / 0.24 + float(int(hv.get("id", 0))), 2.0) < 1.0 else "walk2"
			if rects.has("a_wolf_" + wf):
				hkey = "a_wolf_" + wf
			elif rects.has("a_wolf_idle"):
				hkey = "a_wolf_idle"
		if not rects.has(hkey):
			continue
		seen_hostiles[hid_key] = true
		var hr: Rect2i = rects[hkey]
		var hsz: Vector2i = sizes[hkey]
		var sp := _get_or_create_sprite(hostile_sprites, hid_key)
		vis_count += 1
		var target_hh := 1.10 if hkey.begins_with("a_wolf") else 1.42
		var h_slot := absi(hash(hid_key)) % 32
		var h_bias := float(h_slot) * 0.0025 + 0.0006
		sp.sorting_offset = float(h_slot) * 0.01 + 0.002
		_apply_sprite_frame(sp, hkey, hr, hsz, target_hh, false, false, 0.0)
		sp.position = Vector3(hx, 0.02, hz + h_bias)
		sp.modulate = (Color.WHITE if alive else Color(0.50, 0.45, 0.45, 0.55)) * cur_day_tint.lerp(Color.WHITE, clampf(cur_darkness * 0.20, 0.0, 0.14))
		dsh_xforms.append(Transform3D(Basis.from_scale(Vector3(0.78, 1.0, 0.42)), Vector3(hx, 0.02, hz)))
		dsh_cols.append(Color(1, 1, 1, 0.36 if alive else 0.16))

	# 4. Caravan
	var trade_v = cached_snap.get("trade", {})
	if trade_v is Dictionary and trade_v.get("caravan", null) is Dictionary and rects.has("caravan"):
		var cv: Dictionary = trade_v["caravan"]
		var cx := float(cv.get("x", 0)) + 0.5
		var cz := float(cv.get("y", 0)) + 0.65
		if cx >= vx0 and cx <= vx1 and cz >= vz0 and cz <= vz1:
			seen_caravan = true
			var cr: Rect2i = rects["caravan"]
			var csz: Vector2i = sizes["caravan"]
			if not is_instance_valid(caravan_sprite):
				caravan_sprite = _create_entity_sprite()
			caravan_sprite.visible = true
			vis_count += 1
			_apply_sprite_frame(caravan_sprite, "caravan", cr, csz, 1.65, false, false, 0.0) # T-WEB-102
			caravan_sprite.position = Vector3(cx, 0.02, cz)
			caravan_sprite.modulate = cur_day_tint.lerp(Color.WHITE, clampf(cur_darkness * 0.18, 0.0, 0.12))
			dsh_xforms.append(Transform3D(Basis.from_scale(Vector3(1.35, 1.0, 0.52)), Vector3(cx, 0.02, cz)))
			dsh_cols.append(Color(1, 1, 1, 0.38))

	# Hide culled sprites (and keep stable node per active entity)
	for pk in pawn_sprites.keys():
		if not seen_pawns.has(pk):
			var sp_p: Sprite3D = pawn_sprites[pk]
			if is_instance_valid(sp_p): sp_p.visible = false
	for ck in pawn_carry_sprites.keys():
		if not seen_carry.has(ck):
			var sp_c: Sprite3D = pawn_carry_sprites[ck]
			if is_instance_valid(sp_c): sp_c.visible = false
	for ak in animal_sprites.keys():
		if not seen_animals.has(ak):
			var sp_a: Sprite3D = animal_sprites[ak]
			if is_instance_valid(sp_a): sp_a.visible = false
	for hk in hostile_sprites.keys():
		if not seen_hostiles.has(hk):
			var sp_h: Sprite3D = hostile_sprites[hk]
			if is_instance_valid(sp_h): sp_h.visible = false
	if is_instance_valid(caravan_sprite) and not seen_caravan:
		caravan_sprite.visible = false

	# Periodically prune sprites whose entities no longer exist in snapshot
	if pawn_sprites.size() > pawns.size() + 8:
		var live_pids: Dictionary = {}
		for p in pawns:
			if p is Dictionary: live_pids[int(p.get("id", -1))] = true
		for pk in pawn_sprites.keys():
			if not live_pids.has(pk):
				if is_instance_valid(pawn_sprites[pk]): (pawn_sprites[pk] as Node).queue_free()
				pawn_sprites.erase(pk)
				if pawn_carry_sprites.has(pk):
					if is_instance_valid(pawn_carry_sprites[pk]): (pawn_carry_sprites[pk] as Node).queue_free()
					pawn_carry_sprites.erase(pk)
				pawn_prev_pos.erase(pk)
				pawn_last_move.erase(pk)
	if animal_sprites.size() > animals.size() + 24:
		var live_aids: Dictionary = {}
		for a in animals:
			if a is Dictionary: live_aids["a" + str(a.get("id", str(a.get("species", ""))))] = true
		for ak in animal_sprites.keys():
			if not live_aids.has(ak):
				if is_instance_valid(animal_sprites[ak]): (animal_sprites[ak] as Node).queue_free()
				animal_sprites.erase(ak)
	if hostile_sprites.size() > hostiles.size() + 16:
		var live_hids: Dictionary = {}
		for hv in hostiles:
			if hv is Dictionary: live_hids["h" + str(hv.get("id", "0"))] = true
		for hk in hostile_sprites.keys():
			if not live_hids.has(hk):
				if is_instance_valid(hostile_sprites[hk]): (hostile_sprites[hk] as Node).queue_free()
				hostile_sprites.erase(hk)

	var mm_dsh := _ensure_mm_capacity(mm_dyn_shadows, dsh_xforms.size())
	for i in range(dsh_xforms.size()):
		mm_dsh.set_instance_transform(i, dsh_xforms[i])
		mm_dsh.set_instance_color(i, dsh_cols[i])

	stat_dyn_sprites = vis_count
	stat_dyn_shadows = dsh_xforms.size()


var _ov_verts: Array[Vector3] = []
var _ov_cols: Array[Color] = []

func _ov_line(a: Vector3, b: Vector3, col: Color) -> void:
	_ov_verts.append(a)
	_ov_cols.append(col)
	_ov_verts.append(b)
	_ov_cols.append(col)

func _draw_ring(cx: float, cz: float, rx: float, rz: float, y: float, col: Color, segs: int = 24) -> void:
	for i in range(segs):
		var a0 := TAU * float(i) / float(segs)
		var a1 := TAU * float(i + 1) / float(segs)
		_ov_line(Vector3(cx + cos(a0) * rx, y, cz + sin(a0) * rz), Vector3(cx + cos(a1) * rx, y, cz + sin(a1) * rz), col)

func _draw_rect_outline(x0: float, z0: float, x1: float, z1: float, y: float, col: Color) -> void:
	_ov_line(Vector3(x0, y, z0), Vector3(x1, y, z0), col)
	_ov_line(Vector3(x1, y, z0), Vector3(x1, y, z1), col)
	_ov_line(Vector3(x1, y, z1), Vector3(x0, y, z1), col)
	_ov_line(Vector3(x0, y, z1), Vector3(x0, y, z0), col)

func _draw_dashed_line_3d(a: Vector3, b: Vector3, col: Color, dash: float = 0.25, gap: float = 0.18) -> void:
	var d := a.distance_to(b)
	if d < 0.01:
		return
	var dir := (b - a) / d
	var t := 0.0
	while t < d:
		var t1 := minf(d, t + dash)
		_ov_line(a + dir * t, a + dir * t1, col)
		t += dash + gap


func _update_ground_overlays(vx0: float, vz0: float, vx1: float, vz1: float) -> void:
	overlay_mesh.clear_surfaces()
	_ov_verts.clear()
	_ov_cols.clear()
	var tile_px: float = host.TILE

	# 1. Power wires (exact match to 2D _draw_wires: powered amber / unpowered grey)
	var net_objs: Dictionary = host.net_objs
	var wires = cached_snap.get("wires", [])
	if wires is Array and not (wires as Array).is_empty():
		var wire_map: Dictionary = {}
		for w in wires:
			if w is Dictionary:
				wire_map[Vector2i(int(w.get("x", 0)), int(w.get("y", 0)))] = w
		for w in wires:
			if not (w is Dictionary):
				continue
			var wx := int(w.get("x", 0))
			var wy := int(w.get("y", 0))
			if wx < vx0 - 2 or wx > vx1 + 2 or wy < vz0 - 2 or wy > vz1 + 2:
				continue
			var on := bool(w.get("powered", true))
			var wcol := Color(1.0, 0.72, 0.28, 0.95) if on else Color(0.32, 0.28, 0.22, 0.88)
			var p0 := Vector3(float(wx) + 0.5, 0.05, float(wy) + 0.5)
			for off in [Vector2i(1, 0), Vector2i(-1, 0), Vector2i(0, 1), Vector2i(0, -1)]:
				var nk: Vector2i = Vector2i(wx, wy) + off
				var to_wire := wire_map.has(nk)
				var to_obj := net_objs.has(nk) and w.get("network_id", null) != null and str(net_objs[nk]) == str(w.get("network_id"))
				if to_wire or to_obj:
					_ov_line(p0, p0 + Vector3(float(off.x) * 0.5, 0.0, float(off.y) * 0.5), wcol)
	else:
		var wire_col := Color(0.95, 0.78, 0.34, 0.68)
		for cell_v in net_objs.keys():
			var c: Vector2i = cell_v
			if c.x < vx0 - 2 or c.x > vx1 + 2 or c.y < vz0 - 2 or c.y > vz1 + 2:
				continue
			var nid = net_objs[cell_v]
			for off in [Vector2i(1, 0), Vector2i(0, 1)]:
				var nb: Vector2i = c + off
				if net_objs.has(nb) and net_objs[nb] == nid:
					_ov_line(Vector3(float(c.x) + 0.5, 0.05, float(c.y) + 0.5), Vector3(float(nb.x) + 0.5, 0.05, float(nb.y) + 0.5), wire_col)

	# 2. Active sprinkler radius rings
	for cell_v in host.dynamic_objs.keys():
		var o: Dictionary = host.dynamic_objs[cell_v]
		if int(o.get("kind", 0)) == 25:
			var st: Dictionary = host._sprinkler_state(o)
			if bool(st["active"]):
				var c: Vector2i = cell_v
				_draw_ring(float(c.x) + 0.5, float(c.y) + 0.5, float(st["radius"]), float(st["radius"]), 0.05, Color(0.36, 0.72, 0.96, 0.52), 36)

	# 3. Selected pawn ring + drafted ring + job target path
	var sel_p: Dictionary = host._find_pawn(host.selected)
	if not sel_p.is_empty():
		var wp: Vector2 = host._pawn_world_pos(sel_p)
		var sx := wp.x / tile_px
		var sz := wp.y / tile_px
		_draw_ring(sx, sz + 0.22, 0.58, 0.58, 0.06, COL_VERMILION, 24)
		var jt = sel_p.get("job_target", null) if bool(sel_p.get("alive", true)) else null
		if jt is Dictionary and jt.has("x") and jt.has("y"):
			var via_dir := bool(jt.get("via_direction", false))
			var lcol := Color(0.76, 0.50, 1.0, 0.92) if via_dir else Color(1.0, 0.88, 0.30, 0.90)
			var p0 := Vector3(sx, 0.08, sz + 0.22)
			var p1 := Vector3(float(jt.get("x", 0)) + 0.5, 0.08, float(jt.get("y", 0)) + 0.5)
			_draw_dashed_line_3d(p0, p1, lcol)
			_draw_ring(p1.x, p1.z, 0.28, 0.28, 0.08, lcol, 14)
			var nxt = jt.get("then", null)
			if nxt is Dictionary and nxt.has("x") and nxt.has("y"):
				var p2 := Vector3(float(nxt.get("x", 0)) + 0.5, 0.08, float(nxt.get("y", 0)) + 0.5)
				_draw_dashed_line_3d(p1, p2, Color(0.48, 0.92, 1.0, 0.85))
				_draw_ring(p2.x, p2.z, 0.24, 0.24, 0.08, Color(0.48, 0.92, 1.0, 0.85), 12)

	# 4. Drafted rings for all drafted alive pawns (+ subtle night readability ring)
	var pulse := 0.72 + 0.28 * sin(cur_elapsed * 3.2)
	for p in (cached_snap.get("pawns", []) if cached_snap.get("pawns") is Array else []):
		if not (p is Dictionary) or not bool(p.get("alive", true)):
			continue
		var wp: Vector2 = host._pawn_world_pos(p)
		var ptx := wp.x / tile_px
		var ptz := wp.y / tile_px
		if host._is_drafted(p):
			_draw_ring(ptx, ptz + 0.22, 0.68, 0.68, 0.06, Color(COL_VERMILION, 0.92 * pulse), 28)
			_draw_ring(ptx, ptz + 0.22, 0.52, 0.52, 0.06, Color(COL_WARM_GOLD, 0.86 * pulse), 24)
		elif cur_darkness > 0.20 and not bool(p.get("away", false)) and str(p.get("job", "")) != "core:sleep":
			if ptx >= vx0 and ptx <= vx1 and ptz >= vz0 and ptz <= vz1:
				_draw_ring(ptx, ptz + 0.22, 0.46, 0.46, 0.055, Color(0.84, 0.90, 0.98, clampf(cur_darkness * 0.38, 0.0, 0.26)), 20)

	# 5. Targeted hostile ring
	if host.targeted_hostile_id != null:
		for hv in (cached_snap.get("hostiles", []) if cached_snap.get("hostiles") is Array else []):
			if hv is Dictionary and bool(hv.get("alive", true)) and str(hv.get("id", "")) == str(host.targeted_hostile_id):
				_draw_ring(float(hv.get("x", 0)) + 0.5, float(hv.get("y", 0)) + 0.55, 0.62, 0.62, 0.06, COL_VERMILION, 24)
				break

	# 5b. Selected animal ring (+ red outer ring if designated for hunt/slaughter)
	if host.selected_animal_id >= 0:
		var sel_a: Dictionary = host._find_animal(host.selected_animal_id)
		if not sel_a.is_empty():
			var asp := str(sel_a.get("species", ""))
			var av: Dictionary = host._animal_visual_state("a" + str(sel_a.get("id", asp)), float(sel_a.get("x", 0)), float(sel_a.get("y", 0)))
			var apos: Vector2 = av["pos"]
			_draw_ring(apos.x + 0.5, apos.y + 0.85, 0.55, 0.55, 0.06, COL_WARM_GOLD, 24)
			if bool(sel_a.get("hunt_designated", false)) or bool(sel_a.get("slaughter_designated", false)):
				_draw_ring(apos.x + 0.5, apos.y + 0.85, 0.68, 0.68, 0.06, COL_VERMILION, 24)

	# 6. Inspected cell highlight (respect 2x2 big-tree / multi-tile footprint)
	var ic: Vector2i = host.inspect_cell
	if ic.x >= 0 and ic.y >= 0:
		var span := 1.0
		if host.obj_map.has(ic):
			var io: Dictionary = host.obj_map[ic]
			if int(io.get("footprint", 1)) >= 2:
				span = 2.0
		_draw_rect_outline(float(ic.x) + 0.03, float(ic.y) + 0.03, float(ic.x) + span - 0.03, float(ic.y) + span - 0.03, 0.06, Color(1.0, 0.88, 0.30, 0.94))

	# 7. Tool placement preview
	var tm: String = host.tool_mode
	var hc: Vector2i = host.hover_cell
	if host.tool_drag_active:
		var drect: Rect2i = host._tool_drag_rect()
		var pcol := Color(0.96, 0.36, 0.36, 0.95) if tm in ["erase", "cancel_designation"] else Color(0.45, 0.98, 0.56, 0.95)
		_draw_rect_outline(float(drect.position.x) + 0.03, float(drect.position.y) + 0.03,
			float(drect.position.x + drect.size.x) - 0.03, float(drect.position.y + drect.size.y) - 0.03, 0.08, pcol)
		if tm == "designate":
			var dkind: String = host.tool_designate_kind
			for dy in range(drect.position.y, drect.position.y + drect.size.y):
				for dx in range(drect.position.x, drect.position.x + drect.size.x):
					var dc := Vector2i(dx, dy)
					if host._cell_matches_designate(dkind, dc):
						_draw_rect_outline(float(dx) + 0.08, float(dy) + 0.08,
							float(dx) + 0.92, float(dy) + 0.92, 0.09, Color(1.0, 0.90, 0.34, 0.95))
					elif dkind == "gather" and host._cell_is_regrowing_berry(dc):
						_draw_rect_outline(float(dx) + 0.08, float(dy) + 0.08,
							float(dx) + 0.92, float(dy) + 0.92, 0.08, Color(0.76, 0.56, 0.36, 0.78))
	elif tm != "" and hc.x >= 0 and hc.y >= 0 and hc.x < map_w and hc.y < map_h:
		if tm == "prefab":
			var pf: Dictionary = host._find_prefab(host.tool_prefab)
			if not pf.is_empty():
				var pw := int(pf.get("w", 1))
				var ph := int(pf.get("h", 1))
				var origin: Vector2i = host._prefab_origin(hc, pf, host.tool_prefab_rot)
				var cells = pf.get("cells", [])
				if cells is Array:
					for cl in cells:
						if not (cl is Dictionary):
							continue
						var rdx := int(cl.get("dx", 0))
						var rdy := int(cl.get("dy", 0))
						var rot := posmod(host.tool_prefab_rot, 4)
						var rx := rdx
						var ry := rdy
						if rot == 1:
							rx = ph - 1 - rdy
							ry = rdx
						elif rot == 2:
							rx = pw - 1 - rdx
							ry = ph - 1 - rdy
						elif rot == 3:
							rx = rdy
							ry = pw - 1 - rdx
						var tx := origin.x + rx
						var tz := origin.y + ry
						_draw_rect_outline(float(tx) + 0.05, float(tz) + 0.05, float(tx) + 0.95, float(tz) + 0.95, 0.08, Color(0.45, 0.98, 0.56, 0.95))
		else:
			var pcol := Color(0.96, 0.36, 0.36, 0.95) if tm in ["erase", "cancel_designation"] else Color(0.45, 0.98, 0.56, 0.95)
			_draw_rect_outline(float(hc.x) + 0.04, float(hc.y) + 0.04, float(hc.x) + 0.96, float(hc.y) + 0.96, 0.08, pcol)

	if not _ov_verts.is_empty():
		overlay_mesh.surface_begin(Mesh.PRIMITIVE_LINES)
		for i in range(_ov_verts.size()):
			overlay_mesh.surface_set_color(_ov_cols[i])
			overlay_mesh.surface_add_vertex(_ov_verts[i])
		overlay_mesh.surface_end()


func _try_add_obj_sprite(ws_items: Array[Dictionary], sh_xforms: Array[Transform3D], sh_cols: Array[Color],
		uvs: Dictionary, sizes: Dictionary, key: String, cx: float, oyf: float, ox: int, th: float,
		w_tiles: float, z_off: float, sh_w: float, sh_h: float, sh_a: float) -> bool:
	if not uvs.has(key):
		return false
	var ouv: Rect2 = uvs[key]
	var osz: Vector2i = sizes.get(key, Vector2i(192, 192))
	var oar := float(osz.x) / maxf(1.0, float(osz.y))
	var ow := w_tiles
	var oh := ow / oar
	var oz := oyf + z_off + float(posmod(ox, 32)) * 0.0045 + th * 0.015
	ws_items.append({
		"xform": Transform3D(Basis.from_scale(Vector3(ow, oh, 1.0)), Vector3(cx, 0.0, oz)),
		"col": Color(1.0, 1.0, 1.0, 0.0), # sway weight = 0 for buildings/furniture
		"custom": Color(ouv.position.x, ouv.position.y, ouv.size.x, ouv.size.y),
		"z": oz,
	})
	_add_shadow(sh_xforms, sh_cols, cx, oz, sh_w, sh_h, sh_a)
	return true

func get_perf_stats() -> Dictionary:
	return {
		"active": active,
		"pitch": pitch_deg,
		"chunks": terrain_chunks.size(),
		"world_sprites": stat_world_sprites,
		"walls": stat_walls,
		"props": stat_props,
		"shadows": stat_shadows + stat_dyn_shadows,
		"lights": stat_lights,
		"dyn_sprites": stat_dyn_sprites,
		"macro_lod": macro_lod,
	}
