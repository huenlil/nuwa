shader_type spatial;
render_mode unshaded, cull_back;

uniform sampler2D terrain_map : filter_nearest, repeat_disable;
uniform sampler2D water_field_map : filter_linear, repeat_disable;
uniform sampler2D zone_map : filter_nearest, repeat_disable;
uniform vec2 map_size = vec2(100.0, 100.0);
uniform vec3 day_tint = vec3(1.0, 0.965, 0.91);
uniform float snow_cover = 0.0;
uniform float desert_map = 0.0; // T-WEB-111 dual-grid priority
uniform float terrain_mode = 0.0; // T-WEB-113 0=dual-grid 1=edge fade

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
		c = vec3(0.79, 0.68, 0.49); // Sand (T-WEB-112 dimmer)
	} else if (code == 5) {
		c = vec3(0.37, 0.53, 0.60); // Shallow water #5f8699
	} else if (code == 6) {
		c = vec3(0.24, 0.35, 0.43); // Deep water #3d5a6e
	} else if (code == 9) {
		c = vec3(0.54, 0.48, 0.32); // Riverbank #8a7a52 (T-WEB-112)
	} else if (code == 7) {
		c = vec3(0.90, 0.93, 0.96); // Snow #e6edf4 (T-CORE-15)
	} else if (code == 8) {
		c = vec3(0.45, 0.40, 0.36); // Mountain rock (T-CORE-23)
		float mottle = 0.94 + 0.10 * (vnoise(wxz * 1.35 + 6.2) - 0.5)
			+ 0.05 * (vnoise(wxz * 3.1 + 2.8) - 0.5);
		return c * mottle;
	}
	return c + vec3(drift * 0.95, drift * 0.85, drift * 0.55);
}


// T-WEB-111 full dual-grid contact transitions (same mechanism,
// kernel, thresholds and layer priority as web stampDualGrid
// and Godot 2D _dual_stamp): dual cell corners are logic-tile
// centres; each terrain layer's coverage is the corner-kernel
// field of its 16-mask shape, feather/mid/body/inner bands.
float dual_kernel_at(vec2 f, vec2 corner) {
	vec2 d = f - corner;
	float d2 = dot(d, d);
	if (d2 >= 0.81) return 0.0;
	float t = 1.0 - d2 / 0.81;
	return t * t;
}
int dual_code_at(vec2 tc) {
	int c = terrain_code_at(tc);
	if (c == 2 || c == 3) return desert_map > 0.5 ? 4 : 0;
	return c;
}
float dual_field(int code, vec2 i, vec2 f) {
	float v = 0.0;
	if (dual_code_at(i) == code) v += dual_kernel_at(f, vec2(0.0, 0.0));
	if (dual_code_at(i + vec2(1.0, 0.0)) == code) v += dual_kernel_at(f, vec2(1.0, 0.0));
	if (dual_code_at(i + vec2(0.0, 1.0)) == code) v += dual_kernel_at(f, vec2(0.0, 1.0));
	if (dual_code_at(i + vec2(1.0, 1.0)) == code) v += dual_kernel_at(f, vec2(1.0, 1.0));
	return v;
}
vec3 dual_body(int code) {
	if (code == 0) return vec3(0.40, 0.45, 0.29);
	if (code == 1) return vec3(0.66, 0.55, 0.38);
	if (code == 4) return vec3(0.79, 0.68, 0.49);
	if (code == 7) return vec3(0.90, 0.93, 0.96);
	if (code == 9) return vec3(0.54, 0.48, 0.32); // riverbank
	if (code == 5) return vec3(0.37, 0.53, 0.60);
	if (code == 6) return vec3(0.24, 0.35, 0.43);
	return vec3(0.47, 0.42, 0.36); // rock
}
vec3 dual_feather(int code) {
	if (code == 0) return vec3(0.49, 0.54, 0.35);
	if (code == 1) return vec3(0.72, 0.60, 0.43);
	if (code == 4) return vec3(0.83, 0.73, 0.54);
	if (code == 7) return vec3(0.93, 0.95, 0.97);
	if (code == 9) return vec3(0.63, 0.55, 0.37);
	if (code == 5) return vec3(0.53, 0.66, 0.71);
	if (code == 6) return vec3(0.33, 0.47, 0.55);
	return vec3(0.63, 0.56, 0.45);
}
vec3 dual_inner(int code) {
	if (code == 5) return vec3(0.29, 0.44, 0.51);
	if (code == 6) return vec3(0.18, 0.28, 0.35);
	if (code == 8) return vec3(0.55, 0.50, 0.42);
	return vec3(0.0);
}
vec3 dual_layer(vec3 col, int code, vec2 i, vec2 f) {
	float v = dual_field(code, i, f);
	if (v <= 0.001) return col;
	// T-WEB-112: water (5/6) narrower feather band (thresholds
	// 0.28/0.42/0.5/0.68 in web/Godot shape tables), inner deep
	// colour earlier; no wide pale shoreline outline.
	if (code == 5 || code == 6) {
		col = mix(col, dual_feather(code), smoothstep(0.22, 0.32, v) * 0.30);
		col = mix(col, dual_feather(code), smoothstep(0.36, 0.46, v) * 0.55);
		col = mix(col, dual_body(code), smoothstep(0.46, 0.54, v));
		col = mix(col, dual_inner(code), smoothstep(0.60, 0.72, v));
		return col;
	}
	col = mix(col, dual_feather(code), smoothstep(0.10, 0.20, v) * 0.30);
	col = mix(col, dual_feather(code), smoothstep(0.26, 0.38, v) * 0.55);
	col = mix(col, dual_body(code), smoothstep(0.44, 0.56, v));
	if (code == 8)
		col = mix(col, dual_inner(code), smoothstep(0.72, 0.84, v));
	return col;
}


// T-WEB-113 edge-fade mode (RW-style), T-WEB-114 continuous
// field fix. Same data, client-only switch.
float depth_val(int c) {
	if (c == 6) return 1.0;
	if (c == 5) return 0.62;
	if (c == 9) return 0.30;
	if (c == 4) return 0.16;
	return 0.0;
}
float depth_field(vec2 wxz) {
	vec2 warp = vec2(sin(wxz.x * 1.7 + wxz.y * 2.3) * 0.09
		+ sin(wxz.x * 0.6 - wxz.y * 1.1) * 0.12,
		cos(wxz.x * 1.3 - wxz.y * 1.9) * 0.09);
	vec2 p = wxz + warp - vec2(0.5);
	vec2 i = floor(p);
	vec2 f = p - i;
	vec2 u = f * f * (3.0 - 2.0 * f);
	float a = depth_val(dual_code_at(i));
	float b = depth_val(dual_code_at(i + vec2(1.0, 0.0)));
	float c = depth_val(dual_code_at(i + vec2(0.0, 1.0)));
	float d = depth_val(dual_code_at(i + vec2(1.0, 1.0)));
	return mix(mix(a, b, u.x), mix(c, d, u.x), u.y);
}
// T-WEB-114: continuous scalar field per terrain layer
// (tile-centre indicator, bilinear smoothstep, value-noise
// domain warp) -- replaces per-tile neighbour-distance fade
// whose rectangular falloff squared every contact corner,
// and sin(y) rock strata that striped horizontally.
float edge_field(int code, vec2 wxz) {
	vec2 warp = vec2(vnoise(wxz * 0.35 + vec2(13.7, 4.1)) - 0.5,
		vnoise(wxz * 0.35 + vec2(7.3, 19.9)) - 0.5) * 0.36;
	vec2 p = wxz + warp - vec2(0.5);
	vec2 i = floor(p);
	vec2 f = p - i;
	vec2 u = f * f * (3.0 - 2.0 * f);
	float a = dual_code_at(i) == code ? 1.0 : 0.0;
	float b = dual_code_at(i + vec2(1.0, 0.0)) == code ? 1.0 : 0.0;
	float c = dual_code_at(i + vec2(0.0, 1.0)) == code ? 1.0 : 0.0;
	float d = dual_code_at(i + vec2(1.0, 1.0)) == code ? 1.0 : 0.0;
	return mix(mix(a, b, u.x), mix(c, d, u.x), u.y);
}
vec3 edge_layer(vec3 col, int code, vec2 wxz) {
	float v = edge_field(code, wxz);
	if (v <= 0.02) return col;
	col = mix(col, dual_feather(code), smoothstep(0.08, 0.24, v) * 0.32);
	col = mix(col, dual_feather(code), smoothstep(0.26, 0.42, v) * 0.55);
	col = mix(col, dual_body(code), smoothstep(0.44, 0.56, v));
	if (code == 8)
		col = mix(col, dual_inner(code), smoothstep(0.72, 0.84, v));
	return col;
}
vec3 edge_fade_color(vec2 wxz, int c_exact, out float is_water) {
	vec3 col;
	if (desert_map > 0.5) {
		col = dual_body(4);
		col = edge_layer(col, 0, wxz);
		col = edge_layer(col, 1, wxz);
	} else {
		col = dual_body(0);
		col = edge_layer(col, 1, wxz);
		col = edge_layer(col, 4, wxz);
		col = edge_layer(col, 7, wxz);
	}
	col = edge_layer(col, 9, wxz);
	// rock texture: value-noise mottling inside the rock field,
	// never horizontal strata stripes
	float rv = edge_field(8, wxz);
	col = edge_layer(col, 8, wxz);
	float mottle = (vnoise(wxz * 1.35 + 6.2) - 0.5) * 0.10
		+ (vnoise(wxz * 3.1 + 2.8) - 0.5) * 0.05;
	col += vec3(mottle) * smoothstep(0.5, 0.7, rv);
	// continuous depth bands curve the shoreline
	float dv = depth_field(wxz);
	col = mix(col, vec3(0.63, 0.55, 0.37), smoothstep(0.10, 0.18, dv) * 0.55);
	col = mix(col, vec3(0.53, 0.66, 0.71), smoothstep(0.28, 0.36, dv) * 0.85);
	col = mix(col, vec3(0.37, 0.53, 0.60), smoothstep(0.46, 0.54, dv));
	col = mix(col, vec3(0.24, 0.35, 0.43), smoothstep(0.72, 0.80, dv));
	col = mix(col, vec3(0.18, 0.28, 0.35), smoothstep(0.88, 0.96, dv));
	is_water = smoothstep(0.46, 0.54, dv);
	float shimmer = smoothstep(0.66, 0.92,
		vnoise(wxz * vec2(1.1, 2.6) + vec2(0.0, -TIME * 0.55)));
	col = mix(col, vec3(0.67, 0.80, 0.87), is_water * shimmer * 0.16);
	return col;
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
	} else if (terrain_mode > 0.5) {
		col = edge_fade_color(world_xz, c_exact, is_water); // T-WEB-113
		float drift = (vnoise(world_xz * 0.22) - 0.5) * 0.07;
		col += vec3(drift);
	} else {
		// T-WEB-111 dual-grid layers in priority order;
		// T-WEB-114 domain warp breaks puzzle-piece shapes,
		// water bands below are already smoothstep fields
		vec2 p = world_xz + vec2(
			vnoise(world_xz * 0.5 + vec2(9.1, 2.7)) - 0.5,
			vnoise(world_xz * 0.5 + vec2(4.3, 15.9)) - 0.5) * 0.18
			- vec2(0.5);
		vec2 di = floor(p);
		vec2 df = p - di;
		if (desert_map > 0.5) {
			col = dual_body(4);
			col = dual_layer(col, 0, di, df);
			col = dual_layer(col, 1, di, df);
		} else {
			col = dual_body(0);
			col = dual_layer(col, 1, di, df);
			col = dual_layer(col, 4, di, df);
			col = dual_layer(col, 7, di, df);
		}
		col = dual_layer(col, 9, di, df); // T-WEB-112 riverbank under water
		col = dual_layer(col, 5, di, df);
		col = dual_layer(col, 6, di, df);
		col = dual_layer(col, 8, di, df);
		// texture drift + water shimmer over the dual shapes
		float drift = (vnoise(world_xz * 0.22) - 0.5) * 0.07
			+ (vnoise(world_xz * 0.95 + 17.3) - 0.5) * 0.03;
		col += vec3(drift);
		float wv = max(dual_field(5, di, df), dual_field(6, di, df));
		is_water = smoothstep(0.46, 0.54, wv);
		// T-WEB-112: shimmer/foam narrower and fainter
		float shimmer = smoothstep(0.66, 0.92,
			vnoise(world_xz * vec2(1.1, 2.6) + vec2(0.0, -TIME * 0.55)));
		col = mix(col, vec3(0.67, 0.80, 0.87), is_water * shimmer * 0.16);
		float shore = smoothstep(0.36, 0.46, wv) * (1.0 - smoothstep(0.46, 0.54, wv));
		col = mix(col, vec3(0.85, 0.91, 0.94), shore * 0.16);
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
