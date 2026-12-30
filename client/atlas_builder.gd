class_name NuwaAtlasBuilder
extends RefCounted
## Shelf-packing Texture Atlas builder + procedural fallback sprite images
## for the Godot 2.5D Orthographic Diorama renderer (ADR-28).


static func _defringe_image(img: Image) -> void:
	var w := img.get_width()
	var h := img.get_height()
	if w <= 0 or h <= 0:
		return
	var src: PackedByteArray = img.get_data()
	var dst: PackedByteArray = src.duplicate()

	# Pass 1: de-matte white-matted semi-transparent borders & remap alpha [38..235] -> [0..255].
	for y in range(h):
		for x in range(w):
			var idx := (y * w + x) * 4
			var a := int(src[idx + 3])
			if a < 38:
				dst[idx + 3] = 0
				continue
			if a >= 235:
				continue
			var sr := 0
			var sg := 0
			var sb := 0
			var cnt := 0
			for dy in range(-1, 2):
				var ny := y + dy
				if ny < 0 or ny >= h:
					continue
				for dx in range(-1, 2):
					var nx := x + dx
					if nx < 0 or nx >= w:
						continue
					var nidx := (ny * w + nx) * 4
					if int(src[nidx + 3]) >= 235:
						sr += int(src[nidx])
						sg += int(src[nidx + 1])
						sb += int(src[nidx + 2])
						cnt += 1
			if cnt == 0:
				for dy in range(-2, 3):
					var ny := y + dy
					if ny < 0 or ny >= h:
						continue
					for dx in range(-2, 3):
						var nx := x + dx
						if nx < 0 or nx >= w:
							continue
						var nidx := (ny * w + nx) * 4
						if int(src[nidx + 3]) >= 235:
							sr += int(src[nidx])
							sg += int(src[nidx + 1])
							sb += int(src[nidx + 2])
							cnt += 1
			if cnt > 0:
				var ar := float(sr) / float(cnt)
				var ag := float(sg) / float(cnt)
				var ab := float(sb) / float(cnt)
				if a < 180:
					dst[idx] = clampi(int(round(ar)), 0, 255)
					dst[idx + 1] = clampi(int(round(ag)), 0, 255)
					dst[idx + 2] = clampi(int(round(ab)), 0, 255)
				else:
					var t := float(a - 180) / 55.0
					dst[idx] = clampi(int(round(lerpf(ar, float(src[idx]), t))), 0, 255)
					dst[idx + 1] = clampi(int(round(lerpf(ag, float(src[idx + 1]), t))), 0, 255)
					dst[idx + 2] = clampi(int(round(lerpf(ab, float(src[idx + 2]), t))), 0, 255)
			dst[idx + 3] = clampi(int(round(float(a - 38) * 255.0 / 197.0)), 0, 255)

	# Pass 2: RGB color bleed into adjacent a==0 pixels so bilinear/mipmap filtering never fringes.
	var out: PackedByteArray = dst.duplicate()
	for y in range(h):
		for x in range(w):
			var idx := (y * w + x) * 4
			if int(dst[idx + 3]) != 0:
				continue
			var sr := 0
			var sg := 0
			var sb := 0
			var cnt := 0
			for dy in range(-1, 2):
				var ny := y + dy
				if ny < 0 or ny >= h:
					continue
				for dx in range(-1, 2):
					var nx := x + dx
					if nx < 0 or nx >= w:
						continue
					var nidx := (ny * w + nx) * 4
					if int(dst[nidx + 3]) >= 120:
						sr += int(dst[nidx])
						sg += int(dst[nidx + 1])
						sb += int(dst[nidx + 2])
						cnt += 1
			if cnt > 0:
				out[idx] = clampi(sr / cnt, 0, 255)
				out[idx + 1] = clampi(sg / cnt, 0, 255)
				out[idx + 2] = clampi(sb / cnt, 0, 255)

	img.set_data(w, h, false, Image.FORMAT_RGBA8, out)


static func _to_rgba8_image(val: Variant) -> Image:
	var img: Image = null
	var is_tex := false
	if val is Image:
		img = (val as Image).duplicate()
	elif val is Texture2D:
		is_tex = true
		img = (val as Texture2D).get_image()
		if img != null:
			img = img.duplicate()
	if img == null or img.is_empty():
		return null
	if img.is_compressed():
		img.decompress()
	if img.get_format() != Image.FORMAT_RGBA8:
		img.convert(Image.FORMAT_RGBA8)
	if is_tex:
		_defringe_image(img)
	return img


static func pack_textures(entries: Dictionary, max_width: int = 2048, pad: int = 4) -> Dictionary:
	var items: Array = []
	for key in entries.keys():
		var img := _to_rgba8_image(entries[key])
		if img == null:
			continue
		items.append({
			"key": str(key),
			"img": img,
			"w": img.get_width(),
			"h": img.get_height(),
		})
	items.sort_custom(func(a: Dictionary, b: Dictionary) -> bool:
		var ha := int(a["h"])
		var hb := int(b["h"])
		if ha != hb:
			return ha > hb
		return int(a["w"]) > int(b["w"]))

	var cur_x := 0
	var cur_y := 0
	var row_h := 0
	var used_w := 64
	var used_h := 64
	var placed: Array = []
	for it in items:
		var pw := int(it["w"]) + pad * 2
		var ph := int(it["h"]) + pad * 2
		if cur_x > 0 and cur_x + pw > max_width:
			cur_x = 0
			cur_y += row_h
			row_h = 0
		placed.append({
			"key": it["key"],
			"img": it["img"],
			"x": cur_x + pad,
			"y": cur_y + pad,
			"w": int(it["w"]),
			"h": int(it["h"]),
		})
		cur_x += pw
		if ph > row_h:
			row_h = ph
		if cur_x > used_w:
			used_w = cur_x
		if cur_y + row_h > used_h:
			used_h = cur_y + row_h

	var atlas_w := clampi(used_w, 64, 4096)
	var atlas_h := clampi(used_h, 64, 4096)
	var atlas_img := Image.create(atlas_w, atlas_h, false, Image.FORMAT_RGBA8)
	atlas_img.fill(Color(0, 0, 0, 0))

	var uvs: Dictionary = {}
	var rects: Dictionary = {}
	var sizes: Dictionary = {}
	var inv_w := 1.0 / float(atlas_w)
	var inv_h := 1.0 / float(atlas_h)

	for p in placed:
		var src: Image = p["img"]
		var x: int = p["x"]
		var y: int = p["y"]
		var w: int = p["w"]
		var h: int = p["h"]
		if x + w + pad > atlas_w or y + h + pad > atlas_h:
			continue
		atlas_img.blit_rect(src, Rect2i(0, 0, w, h), Vector2i(x, y))
		# Extrude borders outward by `pad` px to prevent linear filter bleed.
		for k in range(1, pad + 1):
			# Top & bottom rows
			atlas_img.blit_rect(src, Rect2i(0, 0, w, 1), Vector2i(x, y - k))
			atlas_img.blit_rect(src, Rect2i(0, h - 1, w, 1), Vector2i(x, y + h - 1 + k))
			# Left & right columns
			atlas_img.blit_rect(src, Rect2i(0, 0, 1, h), Vector2i(x - k, y))
			atlas_img.blit_rect(src, Rect2i(w - 1, 0, 1, h), Vector2i(x + w - 1 + k, y))
		# Corners
		var c_tl := src.get_pixel(0, 0)
		var c_tr := src.get_pixel(w - 1, 0)
		var c_bl := src.get_pixel(0, h - 1)
		var c_br := src.get_pixel(w - 1, h - 1)
		for dy in range(1, pad + 1):
			for dx in range(1, pad + 1):
				atlas_img.set_pixel(x - dx, y - dy, c_tl)
				atlas_img.set_pixel(x + w - 1 + dx, y - dy, c_tr)
				atlas_img.set_pixel(x - dx, y + h - 1 + dy, c_bl)
				atlas_img.set_pixel(x + w - 1 + dx, y + h - 1 + dy, c_br)

		var k_str: String = p["key"]
		rects[k_str] = Rect2i(x, y, w, h)
		sizes[k_str] = Vector2i(w, h)
		uvs[k_str] = Rect2(
			float(x) * inv_w,
			float(y) * inv_h,
			float(w) * inv_w,
			float(h) * inv_h
		)

	atlas_img.generate_mipmaps()

	return {
		"texture": ImageTexture.create_from_image(atlas_img),
		"uvs": uvs,
		"rects": rects,
		"sizes": sizes,
		"atlas_size": Vector2i(atlas_w, atlas_h),
	}


static func _fill_circle(img: Image, cx: float, cy: float, rx: float, ry: float, col: Color) -> void:
	var w := img.get_width()
	var h := img.get_height()
	var x0 := maxi(0, int(floor(cx - rx - 1.0)))
	var x1 := mini(w - 1, int(ceil(cx + rx + 1.0)))
	var y0 := maxi(0, int(floor(cy - ry - 1.0)))
	var y1 := mini(h - 1, int(ceil(cy + ry + 1.0)))
	for y in range(y0, y1 + 1):
		var dy := (float(y) + 0.5 - cy) / maxf(0.001, ry)
		for x in range(x0, x1 + 1):
			var dx := (float(x) + 0.5 - cx) / maxf(0.001, rx)
			var d := dx * dx + dy * dy
			if d <= 1.0:
				var aa := clampf((1.0 - d) * 6.0, 0.0, 1.0)
				var dst := img.get_pixel(x, y)
				var a := col.a * aa
				var out_a := a + dst.a * (1.0 - a)
				if out_a > 0.001:
					var out_rgb := (col * a + dst * dst.a * (1.0 - a)) / out_a
					img.set_pixel(x, y, Color(out_rgb.r, out_rgb.g, out_rgb.b, out_a))


static func _fill_rect(img: Image, x0: int, y0: int, rw: int, rh: int, col: Color) -> void:
	var w := img.get_width()
	var h := img.get_height()
	for y in range(maxi(0, y0), mini(h, y0 + rh)):
		for x in range(maxi(0, x0), mini(w, x0 + rw)):
			img.set_pixel(x, y, col)


static func _fill_triangle(img: Image, a: Vector2, b: Vector2, c: Vector2, col: Color) -> void:
	var w := img.get_width()
	var h := img.get_height()
	var x0 := maxi(0, int(floor(minf(a.x, minf(b.x, c.x)))))
	var x1 := mini(w - 1, int(ceil(maxf(a.x, maxf(b.x, c.x)))))
	var y0 := maxi(0, int(floor(minf(a.y, minf(b.y, c.y)))))
	var y1 := mini(h - 1, int(ceil(maxf(a.y, maxf(b.y, c.y)))))
	var denom := (b.y - c.y) * (a.x - c.x) + (c.x - b.x) * (a.y - c.y)
	if absf(denom) < 0.0001:
		return
	for y in range(y0, y1 + 1):
		for x in range(x0, x1 + 1):
			var px := float(x) + 0.5
			var py := float(y) + 0.5
			var u := ((b.y - c.y) * (px - c.x) + (c.x - b.x) * (py - c.y)) / denom
			var v := ((c.y - a.y) * (px - c.x) + (a.x - c.x) * (py - c.y)) / denom
			var wt := 1.0 - u - v
			if u >= -0.01 and v >= -0.01 and wt >= -0.01:
				var dst := img.get_pixel(x, y)
				var a_src := col.a
				var out_a := a_src + dst.a * (1.0 - a_src)
				if out_a > 0.001:
					var out_rgb := (col * a_src + dst * dst.a * (1.0 - a_src)) / out_a
					img.set_pixel(x, y, Color(out_rgb.r, out_rgb.g, out_rgb.b, out_a))


static func _draw_line(img: Image, p0: Vector2, p1: Vector2, thickness: float, col: Color) -> void:
	var steps := maxi(1, int(ceil(p0.distance_to(p1) * 1.5)))
	var r := thickness * 0.5
	for i in range(steps + 1):
		var t := float(i) / float(steps)
		var p := p0.lerp(p1, t)
		_fill_circle(img, p.x, p.y, r, r, col)


static func make_cedar_image() -> Image:
	var img := Image.create(128, 200, false, Image.FORMAT_RGBA8)
	img.fill(Color(0, 0, 0, 0))
	# Trunk
	_fill_rect(img, 56, 138, 16, 58, Color(0.36, 0.25, 0.17, 1.0))
	_fill_rect(img, 64, 140, 6, 54, Color(0.45, 0.32, 0.22, 1.0))
	# Layered drooping cedar boughs
	var dark := Color(0.11, 0.24, 0.16, 1.0)
	var mid := Color(0.17, 0.35, 0.23, 1.0)
	var lite := Color(0.27, 0.48, 0.30, 1.0)
	for i in range(6):
		var fi := float(i)
		var yb := 152.0 - fi * 23.0
		var yt := yb - (44.0 - fi * 2.5)
		var hw := 54.0 - fi * 7.5
		_fill_triangle(img, Vector2(64.0 - hw, yb), Vector2(64.0 + hw, yb), Vector2(64.0, yt), dark)
		_fill_triangle(img, Vector2(64.0 - hw * 0.86, yb - 5.0), Vector2(64.0 + hw * 0.86, yb - 5.0), Vector2(64.0, yt + 2.0), mid)
		_fill_triangle(img, Vector2(64.0 - hw * 0.25, yb - 12.0), Vector2(64.0 + hw * 0.65, yb - 9.0), Vector2(64.0, yt + 4.0), lite)
	return img


static func make_bamboo_image() -> Image:
	var img := Image.create(128, 192, false, Image.FORMAT_RGBA8)
	img.fill(Color(0, 0, 0, 0))
	var culms := [
		[28.0, 42.0, 6.0, 0.85],
		[48.0, 22.0, 7.5, 1.0],
		[66.0, 14.0, 8.0, 0.95],
		[84.0, 30.0, 7.0, 1.0],
		[100.0, 52.0, 6.0, 0.88],
	]
	for cl in culms:
		var bx: float = cl[0]
		var ty: float = cl[1]
		var w: float = cl[2]
		var lean: float = (bx - 64.0) * 0.14
		var c_base := Color(0.26, 0.38, 0.20, 1.0)
		var c_lite := Color(0.36, 0.48, 0.26, 1.0)
		var c_node := Color(0.14, 0.22, 0.11, 1.0)
		_draw_line(img, Vector2(bx, 188.0), Vector2(bx + lean, ty), w, c_base)
		_draw_line(img, Vector2(bx + 1.5, 186.0), Vector2(bx + lean + 1.5, ty + 4.0), w * 0.38, c_lite)
		for seg in range(1, 6):
			var t := float(seg) / 6.0
			var ny := lerpf(188.0, ty, t)
			var nx := bx + lean * t
			_draw_line(img, Vector2(nx - w * 0.65, ny), Vector2(nx + w * 0.65, ny), 2.5, c_node)
		# Leaf sprays near top
		for lf in range(4):
			var lt := 0.58 + float(lf) * 0.12
			var ly := lerpf(188.0, ty, lt)
			var lx := bx + lean * lt
			var dir := -1.0 if lf % 2 == 0 else 1.0
			_fill_circle(img, lx + dir * 13.0, ly - 2.0, 13.0, 4.5, Color(0.23, 0.36, 0.18, 0.96))
			_fill_circle(img, lx + dir * 17.0, ly - 6.0, 10.0, 3.8, Color(0.32, 0.46, 0.24, 0.92))
	return img


static func make_stone_image() -> Image:
	var img := Image.create(96, 80, false, Image.FORMAT_RGBA8)
	img.fill(Color(0, 0, 0, 0))
	var dark := Color(0.36, 0.36, 0.38, 1.0)
	var mid := Color(0.56, 0.56, 0.58, 1.0)
	var hi := Color(0.75, 0.75, 0.74, 1.0)
	# Back rock
	_fill_circle(img, 36.0, 44.0, 24.0, 20.0, dark)
	_fill_circle(img, 34.0, 40.0, 21.0, 16.0, mid)
	_fill_circle(img, 30.0, 33.0, 12.0, 7.0, hi)
	# Right rock
	_fill_circle(img, 62.0, 48.0, 22.0, 18.0, dark)
	_fill_circle(img, 60.0, 45.0, 19.0, 14.0, mid)
	_fill_circle(img, 58.0, 39.0, 10.0, 6.0, hi)
	# Front pebble
	_fill_circle(img, 45.0, 58.0, 14.0, 10.0, dark)
	_fill_circle(img, 44.0, 56.0, 11.0, 7.5, mid)
	_fill_circle(img, 42.0, 53.0, 6.0, 3.5, hi)
	return img


static func make_blob_shadow_image() -> Image:
	var sz := 64
	var img := Image.create(sz, sz, false, Image.FORMAT_RGBA8)
	var center := float(sz - 1) * 0.5
	for y in range(sz):
		var dy := (float(y) - center) / center
		for x in range(sz):
			var dx := (float(x) - center) / center
			var d := sqrt(dx * dx + dy * dy)
			var a := clampf(1.0 - smoothstep(0.15, 0.98, d), 0.0, 1.0)
			a = a * a * 0.85
			img.set_pixel(x, y, Color(0.06, 0.04, 0.02, a))
	return img


static func make_warm_light_image() -> Image:
	var sz := 128
	var img := Image.create(sz, sz, false, Image.FORMAT_RGBA8)
	var center := float(sz - 1) * 0.5
	for y in range(sz):
		var dy := (float(y) - center) / center
		for x in range(sz):
			var dx := (float(x) - center) / center
			var d := clampf(sqrt(dx * dx + dy * dy), 0.0, 1.0)
			# Smooth Gaussian falloff fading softly to zero (no hard yellow discs).
			var g := exp(-d * d * 4.6)
			var edge_fade := 1.0 - smoothstep(0.76, 1.0, d)
			var falloff := clampf(g * edge_fade, 0.0, 1.0)
			var col := Color(1.0, 0.94, 0.84, falloff)
			img.set_pixel(x, y, col)
	return img


static func make_raider_image() -> Image:
	var img := Image.create(78, 140, false, Image.FORMAT_RGBA8)
	img.fill(Color(0, 0, 0, 0))
	var outline := Color(0.20, 0.10, 0.09, 1.0)
	var cloak := Color(0.62, 0.19, 0.15, 1.0)
	var cloak_hi := Color(0.78, 0.30, 0.22, 1.0)
	var skin := Color(0.88, 0.72, 0.58, 1.0)
	var steel := Color(0.82, 0.85, 0.88, 1.0)
	# Boots
	_fill_circle(img, 30.0, 127.0, 9.0, 7.0, outline)
	_fill_circle(img, 48.0, 127.0, 9.0, 7.0, outline)
	# Body cloak
	_fill_circle(img, 39.0, 88.0, 22.0, 34.0, outline)
	_fill_circle(img, 39.0, 88.0, 19.0, 31.0, cloak)
	_fill_circle(img, 35.0, 80.0, 10.0, 18.0, cloak_hi)
	# Head & bandana
	_fill_circle(img, 39.0, 42.0, 18.0, 18.0, outline)
	_fill_circle(img, 39.0, 42.0, 15.0, 15.0, skin)
	_fill_circle(img, 39.0, 34.0, 15.0, 9.0, cloak)
	_fill_rect(img, 24, 30, 30, 7, cloak_hi)
	# Blade
	_draw_line(img, Vector2(54.0, 86.0), Vector2(72.0, 24.0), 6.0, outline)
	_draw_line(img, Vector2(54.0, 86.0), Vector2(72.0, 24.0), 3.4, steel)
	return img


static func make_caravan_image() -> Image:
	var img := Image.create(112, 120, false, Image.FORMAT_RGBA8)
	img.fill(Color(0, 0, 0, 0))
	var outline := Color(0.28, 0.20, 0.12, 1.0)
	var coat := Color(0.76, 0.60, 0.38, 1.0)
	var coat_hi := Color(0.88, 0.74, 0.50, 1.0)
	var pack := Color(0.68, 0.34, 0.24, 1.0)
	var trim := Color(0.92, 0.78, 0.42, 1.0)
	# Legs
	for lx in [34, 46, 66, 78]:
		_fill_rect(img, lx - 4, 78, 8, 36, outline)
		_fill_rect(img, lx - 2, 79, 4, 33, coat)
	# Body & hump
	_fill_circle(img, 56.0, 68.0, 32.0, 18.0, outline)
	_fill_circle(img, 56.0, 68.0, 29.0, 15.0, coat)
	_fill_circle(img, 56.0, 50.0, 14.0, 13.0, coat_hi)
	# Cargo packs
	_fill_rect(img, 36, 48, 40, 20, outline)
	_fill_rect(img, 38, 50, 36, 16, pack)
	_fill_rect(img, 38, 56, 36, 4, trim)
	# Neck & head
	_draw_line(img, Vector2(80.0, 62.0), Vector2(92.0, 30.0), 14.0, outline)
	_draw_line(img, Vector2(80.0, 62.0), Vector2(92.0, 30.0), 9.0, coat_hi)
	_fill_circle(img, 96.0, 28.0, 12.0, 9.0, outline)
	_fill_circle(img, 96.0, 28.0, 9.0, 7.0, coat_hi)
	return img


static func make_crop_image(species: String, stage: int) -> Image:
	# 96x96 painterly 4-stage crop sprites (0=seed, 1=sprout, 2=growing, 3=mature).
	var img := Image.create(96, 96, false, Image.FORMAT_RGBA8)
	img.fill(Color(0, 0, 0, 0))
	var outline := Color(0.24, 0.17, 0.11, 1.0)
	var soil_dk := Color(0.32, 0.22, 0.13, 1.0)
	var soil := Color(0.46, 0.33, 0.20, 1.0)
	var soil_hi := Color(0.56, 0.42, 0.26, 1.0)
	var leaf_dk := Color(0.22, 0.42, 0.17, 1.0)
	var leaf := Color(0.35, 0.60, 0.24, 1.0)
	var leaf_hi := Color(0.52, 0.76, 0.34, 1.0)
	var potato_col := Color(0.80, 0.64, 0.38, 1.0)
	var potato_hi := Color(0.92, 0.78, 0.50, 1.0)
	var rice_gold := Color(0.88, 0.72, 0.28, 1.0)
	var rice_hi := Color(0.96, 0.85, 0.45, 1.0)
	var herb_flower := Color(0.68, 0.50, 0.82, 1.0)
	var herb_hi := Color(0.82, 0.68, 0.94, 1.0)
	var blossom := Color(0.96, 0.93, 0.82, 1.0)

	# Soft tilled soil ridge at base (subtle shadow, never a hard dark pancake)
	var ridge_col := Color(0.38, 0.27, 0.17, 0.90) if stage >= 1 else Color(0.32, 0.22, 0.13, 0.96)
	var ridge_hi := Color(0.50, 0.37, 0.24, 0.85)
	_fill_circle(img, 48.0, 81.5, 29.0, 8.2, Color(0.24, 0.17, 0.11, 0.55 if stage >= 1 else 0.85))
	_fill_circle(img, 48.0, 80.0, 26.5, 6.8, ridge_col)
	_fill_circle(img, 46.0, 78.0, 18.0, 4.0, ridge_hi)

	if stage <= 0:
		# Seed mound with tiny shoots / seeds
		for sp_p in [Vector2(36, 77), Vector2(48, 75), Vector2(60, 78)]:
			_fill_circle(img, sp_p.x, sp_p.y, 4.0, 2.8, outline)
			_fill_circle(img, sp_p.x, sp_p.y, 2.8, 1.9, Color(0.76, 0.66, 0.44, 1.0))
			_draw_line(img, sp_p + Vector2(0, -1), sp_p + Vector2(0, -7), 3.0, outline)
			_draw_line(img, sp_p + Vector2(0, -1), sp_p + Vector2(0, -7), 1.6, leaf_hi)
		return img

	if stage == 1:
		# Fresh sprouts
		for bx in [33.0, 48.0, 63.0]:
			var top_y := 58.0 if bx == 48.0 else 63.0
			_draw_line(img, Vector2(bx, 78.0), Vector2(bx, top_y), 4.0, outline)
			_draw_line(img, Vector2(bx, 78.0), Vector2(bx, top_y), 2.2, leaf)
			_fill_circle(img, bx - 5.0, top_y, 6.0, 3.6, outline)
			_fill_circle(img, bx - 5.0, top_y, 4.6, 2.5, leaf_hi)
			_fill_circle(img, bx + 5.0, top_y + 1.0, 6.0, 3.6, outline)
			_fill_circle(img, bx + 5.0, top_y + 1.0, 4.6, 2.5, leaf)
		return img

	if species == "rice":
		var stem_col := rice_gold if stage >= 3 else leaf
		var tip_col := rice_hi if stage >= 3 else leaf_hi
		var count := 7 if stage >= 3 else 5
		for i in range(count):
			var frac := float(i) / float(maxi(1, count - 1)) - 0.5
			var bx := 48.0 + frac * 34.0
			var tx := 48.0 + frac * 50.0
			var ty := (24.0 if stage >= 3 else 36.0) + absf(frac) * 18.0
			_draw_line(img, Vector2(bx, 78.0), Vector2(tx, ty), 4.8, outline)
			_draw_line(img, Vector2(bx, 78.0), Vector2(tx, ty), 2.8, leaf if stage < 3 else Color(0.68, 0.62, 0.26, 1.0))
			if stage >= 3:
				# Drooping golden rice panicle
				var droop := Vector2(tx + (8.0 if frac >= 0.0 else -8.0), ty + 11.0)
				_draw_line(img, Vector2(tx, ty), droop, 7.0, outline)
				_draw_line(img, Vector2(tx, ty), droop, 4.6, stem_col)
				_fill_circle(img, droop.x, droop.y - 3.0, 3.2, 2.4, tip_col)
			else:
				_fill_circle(img, tx, ty, 3.5, 6.0, outline)
				_fill_circle(img, tx, ty, 2.2, 4.5, tip_col)
		return img

	if species == "herb":
		var bush_h := 32.0 if stage >= 3 else 44.0
		for st in [Vector2(30, bush_h + 10), Vector2(40, bush_h + 2), Vector2(48, bush_h - 4), Vector2(58, bush_h + 3), Vector2(66, bush_h + 12)]:
			_draw_line(img, Vector2(48.0, 78.0), st, 4.5, outline)
			_draw_line(img, Vector2(48.0, 78.0), st, 2.5, leaf_dk)
			_fill_circle(img, st.x, st.y + 8.0, 8.5, 6.5, outline)
			_fill_circle(img, st.x, st.y + 8.0, 6.8, 4.8, leaf)
			_fill_circle(img, st.x - 1.5, st.y + 6.5, 4.0, 2.8, leaf_hi)
			if stage >= 3:
				_fill_circle(img, st.x, st.y - 2.0, 5.8, 6.2, outline)
				_fill_circle(img, st.x, st.y - 2.0, 4.4, 4.8, herb_flower)
				_fill_circle(img, st.x - 1.0, st.y - 3.5, 2.2, 2.4, herb_hi)
		return img

	# Default / potato: rooted branching leafy stems + airy leaflets (no floating broccoli blobs)
	var leaf_edge := Color(0.14, 0.27, 0.11, 0.92)
	var stem_col_p := Color(0.28, 0.48, 0.19, 1.0)
	var stem_specs: Array = []
	if stage >= 3:
		stem_specs = [
			[Vector2(42, 79), Vector2(24, 46), 3],
			[Vector2(45, 79), Vector2(35, 32), 4],
			[Vector2(48, 79), Vector2(48, 26), 4],
			[Vector2(51, 79), Vector2(61, 33), 4],
			[Vector2(54, 79), Vector2(72, 47), 3],
		]
	else:
		stem_specs = [
			[Vector2(43, 79), Vector2(29, 53), 2],
			[Vector2(46, 79), Vector2(40, 44), 3],
			[Vector2(49, 79), Vector2(56, 43), 3],
			[Vector2(53, 79), Vector2(67, 54), 2],
		]
	# Draw stems rooted into soil mound first
	for sp_s in stem_specs:
		var p_base: Vector2 = sp_s[0]
		var p_top: Vector2 = sp_s[1]
		_draw_line(img, p_base, p_top, 4.6, leaf_edge)
		_draw_line(img, p_base, p_top, 2.6, stem_col_p)
	# Subtle base foliage skirt so stems feel anchored and lush
	for bx in [36.0, 48.0, 60.0]:
		_fill_circle(img, bx, 72.0, 8.2, 5.2, leaf_edge)
		_fill_circle(img, bx, 71.5, 6.8, 4.2, leaf_dk)
	# Alternating paired oval leaflets along each stem (back pass dark, front pass lit)
	for sp_s in stem_specs:
		var p_base: Vector2 = sp_s[0]
		var p_top: Vector2 = sp_s[1]
		var pairs: int = sp_s[2]
		var dir := (p_top - p_base).normalized()
		var perp := Vector2(-dir.y, dir.x)
		for pi in range(pairs):
			var t := 0.34 + 0.56 * (float(pi) / maxf(1.0, float(pairs - 1)))
			var node := p_base.lerp(p_top, t)
			var spread := lerpf(9.5, 6.5, t)
			var lrx := lerpf(7.8, 5.8, t)
			var lry := lerpf(4.8, 3.8, t)
			for side_v in [-1.0, 1.0]:
				var side: float = float(side_v)
				var lc: Vector2 = node + perp * (side * spread) + Vector2(0.0, 1.0)
				_fill_circle(img, lc.x, lc.y, lrx + 1.1, lry + 1.0, leaf_edge)
				_fill_circle(img, lc.x, lc.y, lrx, lry, leaf_dk if t < 0.55 else leaf)
				_fill_circle(img, lc.x - 1.2, lc.y - 1.0, lrx * 0.62, lry * 0.58, leaf if t < 0.55 else leaf_hi)
		# Fresh terminal shoot leaflet at top of stem
		_fill_circle(img, p_top.x, p_top.y, 6.2, 4.6, leaf_edge)
		_fill_circle(img, p_top.x, p_top.y, 5.0, 3.6, leaf)
		_fill_circle(img, p_top.x - 1.0, p_top.y - 1.0, 3.2, 2.2, leaf_hi)
	if stage == 2:
		# Subtle pale green/cream flower buds at upper stems
		for bp in [Vector2(40, 42), Vector2(56, 41)]:
			_fill_circle(img, bp.x, bp.y, 3.0, 3.0, leaf_edge)
			_fill_circle(img, bp.x, bp.y, 2.0, 2.0, Color(0.84, 0.90, 0.68, 1.0))
	if stage >= 3:
		# Delicate cream-white 5-dot potato blossoms on mature bush
		for bp in [Vector2(35, 30), Vector2(48, 24), Vector2(61, 31)]:
			for petal_v in [0.0, 1.256, 2.513, 3.770, 5.026]:
				var petal_ang: float = float(petal_v)
				var px: float = bp.x + cos(petal_ang) * 2.8
				var py: float = bp.y + sin(petal_ang) * 2.4
				_fill_circle(img, px, py, 2.2, 2.0, blossom)
			_fill_circle(img, bp.x, bp.y, 1.6, 1.5, Color(0.92, 0.78, 0.30, 1.0))
		# Earthy-gold potatoes nestled half-buried in the tilled soil ridge
		for pp in [Vector2(34, 79), Vector2(48, 82), Vector2(62, 78)]:
			_fill_circle(img, pp.x, pp.y, 7.6, 5.2, outline)
			_fill_circle(img, pp.x, pp.y, 6.2, 4.0, potato_col)
			_fill_circle(img, pp.x - 1.5, pp.y - 1.2, 3.0, 1.8, potato_hi)
	return img


static func make_sleeping_bag_item_image() -> Image:
	# 96x96 painterly rolled canvas bedroll with cream inner spiral & leather straps.
	var img := Image.create(96, 96, false, Image.FORMAT_RGBA8)
	img.fill(Color(0, 0, 0, 0))
	var outline := Color(0.20, 0.16, 0.12, 1.0)
	var sage_dk := Color(0.32, 0.42, 0.30, 1.0)
	var sage := Color(0.45, 0.56, 0.40, 1.0)
	var sage_hi := Color(0.58, 0.69, 0.50, 1.0)
	var cream := Color(0.88, 0.84, 0.74, 1.0)
	var cream_dk := Color(0.68, 0.63, 0.54, 1.0)
	var strap_dk := Color(0.34, 0.22, 0.14, 1.0)
	var strap := Color(0.52, 0.34, 0.21, 1.0)
	var buckle := Color(0.82, 0.72, 0.44, 1.0)

	# Soft ground contact shadow
	_fill_circle(img, 48.0, 68.0, 36.0, 8.5, Color(0.10, 0.08, 0.06, 0.28))

	# Main cylinder body (horizontal rolled sleeping bag)
	_fill_circle(img, 76.0, 50.0, 13.0, 18.0, outline)
	_fill_rect(img, 20, 32, 56, 36, outline)
	_fill_circle(img, 22.0, 50.0, 13.0, 18.0, outline)

	# Outer olive-sage canvas wrap
	_fill_circle(img, 76.0, 50.0, 11.0, 16.0, sage_dk)
	_fill_rect(img, 22, 34, 54, 32, sage)
	_fill_rect(img, 22, 52, 54, 14, sage_dk)
	_fill_rect(img, 22, 36, 54, 9, sage_hi)

	# Subtle stitched roll fold lines across canvas
	for sx_v in [40.0, 56.0]:
		var sx: float = float(sx_v)
		_draw_line(img, Vector2(sx, 36.0), Vector2(sx, 64.0), 1.6, Color(0.26, 0.34, 0.24, 0.55))

	# Two dark-brown leather cinch straps + brass buckles
	for stx_v in [31, 61]:
		var stx: int = int(stx_v)
		_fill_rect(img, stx - 1, 32, 8, 36, outline)
		_fill_rect(img, stx, 34, 6, 32, strap)
		_fill_rect(img, stx, 54, 6, 12, strap_dk)
		_fill_rect(img, stx - 1, 46, 8, 7, outline)
		_fill_rect(img, stx, 47, 6, 5, buckle)

	# Left spiral end-cap showing rolled cream lining
	_fill_circle(img, 22.0, 50.0, 11.0, 16.0, sage_dk)
	_fill_circle(img, 22.0, 50.0, 8.6, 12.6, cream)
	_fill_circle(img, 22.0, 50.0, 6.2, 9.0, sage)
	_fill_circle(img, 22.0, 50.0, 4.2, 6.2, cream_dk)
	_fill_circle(img, 22.0, 50.0, 2.2, 3.2, sage_dk)
	return img
