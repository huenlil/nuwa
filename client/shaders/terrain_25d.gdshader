shader_type spatial;
render_mode unshaded, cull_back;

uniform sampler2D terrain_map : filter_nearest, repeat_disable;
uniform sampler2D water_field_map : filter_linear, repeat_disable;
uniform sampler2D zone_map : filter_nearest, repeat_disable;
uniform vec2 map_size = vec2(100.0, 100.0);
uniform vec3 day_tint = vec3(1.0, 0.965, 0.91);
uniform float snow_cover = 0.0;

varying vec2 world_xz;

float hash21(vec2 p) {
	p = fract(p * vec2(123.34, 456.21));
	p += dot(p, p + 45.32);
	return fract(p.x * p.y);
}

float vnoise(vec2 p) {
	vec2 i = floor(p);
	vec2 f = fract(p);
	vec2 u = f * f * (3.0 - 2.0 * f);
	float a = hash21(i);
	float b = hash21(i + vec2(1.0, 0.0));
	float c = hash21(i + vec2(0.0, 1.0));
	float d = hash21(i + vec2(1.0, 1.0));
	return mix(mix(a, b, u.x), mix(c, d, u.x), u.y);
}

int terrain_code_at(vec2 tc) {
	vec2 c = clamp(tc, vec2(0.0), map_size - vec2(1.0));
	float r = texture(terrain_map, (c + 0.5) / map_size).r;
	return int(round(r * 255.0));
}

float rock_at(vec2 tc) {
	return terrain_code_at(tc) == 8 ? 1.0 : 0.0;
}

// T-CORE-28 organic mountain field: bilinear rock presence over
// cell centres, domain-warped, so the silhouette curves instead
// of stepping in squares (same idea as the web contour layers).
float rock_field(vec2 wxz) {
	vec2 warp = vec2(
		vnoise(wxz * 0.38 + vec2(5.2, 1.7)) - 0.5,
		vnoise(wxz * 0.38 + vec2(13.9, 8.4)) - 0.5) * 0.55;
	vec2 p = wxz + warp - vec2(0.5);
	vec2 i = floor(p);
	vec2 f = p - i;
	vec2 u = f * f * (3.0 - 2.0 * f);
	float a = rock_at(i);
	float b = rock_at(i + vec2(1.0, 0.0));
	float c = rock_at(i + vec2(0.0, 1.0));
	float d = rock_at(i + vec2(1.0, 1.0));
	float v = mix(mix(a, b, u.x), mix(c, d, u.x), u.y);
	return v + (vnoise(wxz * 1.7 + 4.1) - 0.5) * 0.09;
}

vec3 terrain_base_color(int code, vec2 wxz) {
	float n = vnoise(wxz * 0.22);
	float n2 = vnoise(wxz * 0.95 + 17.3);
	float drift = (n - 0.5) * 0.09 + (n2 - 0.5) * 0.04;
	vec3 c = vec3(0.32, 0.42, 0.24); // Grass
	if (code == 1) {
		c = vec3(0.38, 0.30, 0.21); // Dirt
	} else if (code == 2) {
		c = vec3(0.62, 0.52, 0.40); // Wood floor
		float plank = smoothstep(0.02, 0.08, abs(fract(wxz.y * 3.0) - 0.5));
		float seam = 1.0 - 0.14 * (1.0 - plank);
		float grain = 0.96 + 0.07 * sin(wxz.x * 18.0 + n2 * 6.0);
		return c * seam * grain;
	} else if (code == 3) {
		c = vec3(0.55, 0.50, 0.44); // Stone road
		float cobble = vnoise(wxz * 3.8);
		return c + vec3((cobble - 0.5) * 0.075);
	} else if (code == 4) {
		c = vec3(0.66, 0.59, 0.42); // Sand
	} else if (code == 5) {
		c = vec3(0.24, 0.46, 0.62); // Shallow water
	} else if (code == 6) {
		c = vec3(0.10, 0.22, 0.38); // Deep water
	} else if (code == 7) {
		c = vec3(0.90, 0.93, 0.96); // Snow surface (T-CORE-15)
	} else if (code == 8) {
		c = vec3(0.45, 0.40, 0.36); // Mountain rock (T-CORE-23)
		float strata = 0.92 + 0.08 * sin(wxz.y * 9.0 + n2 * 4.0);
		return c * strata;
	}
	return c + vec3(drift * 0.95, drift * 0.85, drift * 0.55);
}

vec3 srgb_to_linear(vec3 c) {
	return pow(max(c, vec3(0.0)), vec3(2.2));
}

void vertex() {
	world_xz = (MODEL_MATRIX * vec4(VERTEX, 1.0)).xz;
}

void fragment() {
	vec2 tc = floor(world_xz);
	vec2 f = fract(world_xz);
	int c_exact = terrain_code_at(tc);
	vec3 col;
	float is_water = 0.0;

	if (c_exact == 2) {
		// Keep man-made wood floors crisp & aligned with 3D walls.
		col = terrain_base_color(2, world_xz);
	} else {
		// Soft domain warp on precomputed smooth water_field_map:
		// melts 90-degree riverbank staircases and keeps thin diagonal creeks connected.
		vec2 river_warp = vec2(
			vnoise(world_xz * 0.42 + vec2(3.1, 7.4)) - 0.5,
			vnoise(world_xz * 0.42 + vec2(19.7, 2.3)) - 0.5
		) * 0.28 + vec2(
			vnoise(world_xz * 1.15 + vec2(11.3, 5.1)) - 0.5,
			vnoise(world_xz * 1.15 + vec2(4.7, 23.9)) - 0.5
		) * 0.10;

		vec2 wuv = clamp((world_xz + river_warp) / map_size, vec2(0.001), vec2(0.999));
		vec4 wf = texture(water_field_map, wuv);
		float water_val = wf.r;
		float deep_val = wf.g;
		float ford_val = wf.b;
		float sand_val = wf.a;

		// Smooth local shoreline gradient -> local downstream tangent vector.
		vec2 eps = vec2(0.65) / map_size;
		float wx_p = texture(water_field_map, clamp(wuv + vec2(eps.x, 0.0), vec2(0.001), vec2(0.999))).r;
		float wx_m = texture(water_field_map, clamp(wuv - vec2(eps.x, 0.0), vec2(0.001), vec2(0.999))).r;
		float wy_p = texture(water_field_map, clamp(wuv + vec2(0.0, eps.y), vec2(0.001), vec2(0.999))).r;
		float wy_m = texture(water_field_map, clamp(wuv - vec2(0.0, eps.y), vec2(0.001), vec2(0.999))).r;
		vec2 grad = vec2(wx_p - wx_m, wy_p - wy_m);
		float g_len = length(grad);
		vec2 flow_dir = vec2(0.0, 1.0);
		if (g_len > 0.015) {
			vec2 tang = vec2(-grad.y, grad.x) / g_len;
			if (tang.y < 0.0) tang = -tang;
			flow_dir = normalize(mix(vec2(0.0, 1.0), tang, clamp(g_len * 2.2, 0.0, 0.72)));
		}

		// Base land color (never borrow square water tiles directly
		// on land edges). T-CORE-34: sand (4) keeps its own base --
		// desert surface is all sand, not grass tinted by bank mix.
		int land_code = (c_exact >= 5 && c_exact != 7) ? 0 : c_exact;
		vec3 land_col = terrain_base_color(land_code, world_xz);
		// T-CORE-28: scree -> cliff -> body -> peak contour bands
		float rv = rock_field(world_xz);
		if (rv > 0.10) {
			vec3 rock_col = vec3(0.62, 0.55, 0.45); // scree apron
			rock_col = mix(rock_col, vec3(0.34, 0.29, 0.24),
				smoothstep(0.30, 0.42, rv)); // cliff shadow
			rock_col = mix(rock_col, vec3(0.47, 0.42, 0.37),
				smoothstep(0.42, 0.55, rv)); // body
			rock_col = mix(rock_col, vec3(0.60, 0.55, 0.47),
				smoothstep(0.68, 0.85, rv)); // peak light
			float strata = 0.94 + 0.06 * sin(world_xz.y * 7.0
				+ vnoise(world_xz * 0.9) * 5.0);
			land_col = mix(land_col, rock_col * strata,
				smoothstep(0.10, 0.30, rv));
		}
		float bank_sand = max(sand_val * 0.85, smoothstep(0.14, 0.38, water_val));
		vec3 sand_col = (c_exact == 7) ? vec3(0.93, 0.95, 0.98)
			: terrain_base_color(4, world_xz); // snow bank, not sand
		land_col = mix(land_col, sand_col, clamp(bank_sand * 0.88, 0.0, 0.92));
		float wet = smoothstep(0.24, 0.39, water_val);
		land_col = mix(land_col, (c_exact == 7) ? vec3(0.74, 0.83, 0.92) : vec3(0.42, 0.36, 0.25), wet * 0.48);

		// Smooth shallow -> deep gradient (no blocky blotches or horizontal ford bars).
		float depth = smoothstep(0.42, 0.84, water_val) * mix(0.25, 1.0, smoothstep(0.08, 0.62, deep_val));
		depth *= (1.0 - ford_val * 0.55);
		vec3 shallow_c = vec3(0.25, 0.52, 0.67);
		vec3 ford_c = vec3(0.32, 0.56, 0.62);
		vec3 deep_c = vec3(0.09, 0.22, 0.39);
		vec3 water_col = mix(shallow_c, deep_c, depth);
		water_col = mix(water_col, ford_c, clamp(ford_val * 0.65, 0.0, 0.65));

		// Flow-aligned longitudinal current shimmer & organic caustics.
		vec2 cross_dir = vec2(-flow_dir.y, flow_dir.x);
		float along = dot(world_xz, flow_dir);
		float across = dot(world_xz, cross_dir);
		float warp_f = vnoise(world_xz * 0.55 - flow_dir * TIME * 0.25) - 0.5;
		float streak1 = vnoise(vec2(across * 2.1 + warp_f * 1.4, along * 0.65 - TIME * 0.55));
		float streak2 = vnoise(vec2(across * 3.4 - warp_f * 1.1, along * 0.92 - TIME * 0.82 + 7.3));
		float shimmer = smoothstep(0.56, 0.88, streak1 * 0.62 + streak2 * 0.38);
		vec3 crest_c = mix(vec3(0.46, 0.71, 0.85), vec3(0.21, 0.40, 0.60), depth);
		water_col = mix(water_col, crest_c, shimmer * 0.30);

		// Visible stepping stones & pale gravel bed across walkable river fords.
		is_water = smoothstep(0.35, 0.43, water_val);
		if (ford_val > 0.22 && is_water > 0.25) {
			vec2 cell_p = floor(world_xz * 1.9);
			vec2 local_p = fract(world_xz * 1.9) - 0.5;
			float h_s = hash21(cell_p + vec2(3.7, 9.1));
			vec2 stone_off = vec2(hash21(cell_p + vec2(1.3, 4.7)) - 0.5, hash21(cell_p + vec2(8.2, 2.1)) - 0.5) * 0.36;
			float stone_d = length((local_p - stone_off) * vec2(1.0, 1.25));
			float stone_mask = step(0.56, h_s) * (1.0 - smoothstep(0.14, 0.24, stone_d));
			water_col = mix(water_col, vec3(0.44, 0.50, 0.44), ford_val * 0.24);
			water_col = mix(water_col, vec3(0.62, 0.60, 0.52), stone_mask * clamp(ford_val * 1.35, 0.0, 0.90));
		}

		col = mix(land_col, water_col, is_water);

		// Broken organic shoreline foam right inside the curved water edge.
		float shore_band = smoothstep(0.38, 0.43, water_val) * (1.0 - smoothstep(0.44, 0.52, water_val));
		float foam_n = vnoise(vec2(across * 2.4, along * 1.6 - TIME * 0.65));
		float foam_mask = smoothstep(0.32, 0.72, foam_n) * (1.0 - ford_val * 0.5);
		col = mix(col, vec3(0.80, 0.90, 0.96), shore_band * foam_mask * 0.48);
	}

	// Subtle washi grain (eliminates flat digital look).
	float grain = (hash21(floor(world_xz * 14.0)) - 0.5) * 0.028;
	col += vec3(grain);

	// Soft snow cover on outdoor land tiles.
	if (snow_cover > 0.01 && c_exact != 2 && c_exact != 8 && is_water < 0.35) { // T-WEB-95 rock slopes stay rock, snow cap only
		float sn_mask = clamp(snow_cover * (0.72 + 0.35 * vnoise(world_xz * 0.7)), 0.0, 0.82);
		col = mix(col, vec3(0.86, 0.90, 0.94), sn_mask);
	}

	// Zones overlay (R=stockpile, G=farm, B=moisture).
	vec4 z = texture(zone_map, (tc + 0.5) / map_size);
	bool border = (f.x < 0.06 || f.x > 0.94 || f.y < 0.06 || f.y > 0.94);
	if (z.r > 0.75) {
		col = mix(col, vec3(0.88, 0.74, 0.28), border ? 0.58 : 0.20);
	} else if (z.r > 0.25) {
		col = mix(col, vec3(0.59, 0.51, 0.43), border ? 0.58 : 0.24);
	} else if (z.g > 0.05) {
		vec3 fcol = mix(vec3(0.30, 0.72, 0.34), vec3(0.20, 0.54, 0.68), z.b);
		col = mix(col, fcol, border ? 0.55 : (0.20 + z.b * 0.16));
	}
	// Overlay areas in alpha (kind/16): 10 home, 11 roof,
	// 12 build-roof, 13 remove-roof, 14 clear-snow (T-WEB-67)
	float okind = z.a * 16.0;
	if (okind > 9.5 && okind < 10.5) {
		col = mix(col, vec3(1.0, 0.84, 0.37), border ? 0.55 : 0.14);
	} else if (okind > 10.5 && okind < 12.5) {
		col = mix(col, vec3(0.55, 0.43, 0.35), border ? 0.55 : 0.26);
	} else if (okind > 12.5 && okind < 13.5) {
		col = mix(col, vec3(0.90, 0.28, 0.30), border ? 0.55 : 0.18);
	} else if (okind > 13.5) {
		col = mix(col, vec3(0.50, 0.81, 1.0), border ? 0.55 : 0.22);
	}

	ALBEDO = srgb_to_linear(col * day_tint);
}
