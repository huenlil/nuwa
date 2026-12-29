shader_type spatial;
render_mode unshaded, cull_back;

uniform sampler2D terrain_map : filter_nearest, repeat_disable;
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
		float flow = sin(wxz.x * 2.4 - TIME * 1.4 + vnoise(wxz * 1.2) * 4.0) * 0.5 + 0.5;
		float ripple = smoothstep(0.76, 0.96, sin((wxz.y * 3.2 + wxz.x * 0.9) - TIME * 1.9 + n * 5.0));
		return mix(c, vec3(0.42, 0.66, 0.80), flow * 0.14) + vec3(0.34, 0.44, 0.50) * ripple * 0.28;
	} else if (code == 6) {
		c = vec3(0.10, 0.22, 0.38); // Deep water
		float flow = sin(wxz.x * 1.9 - TIME * 1.1 + n * 4.0) * 0.5 + 0.5;
		float crest = smoothstep(0.82, 0.98, sin((wxz.y * 2.8 - wxz.x * 0.5) - TIME * 1.5 + n * 6.0));
		return mix(c, vec3(0.18, 0.36, 0.54), flow * 0.20) + vec3(0.28, 0.44, 0.62) * crest * 0.30;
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
	int c_mid = terrain_code_at(tc);
	vec3 col = terrain_base_color(c_mid, world_xz);

	// Organic noise-perturbed neighbor edge blending (eliminates checkerboard).
	float edge_n = (vnoise(world_xz * 3.4) - 0.5) * 0.24;
	float w_n = clamp((0.28 - f.y + edge_n) / 0.28, 0.0, 1.0);
	float w_s = clamp((f.y - 0.72 - edge_n) / 0.28, 0.0, 1.0);
	float w_w = clamp((0.28 - f.x + edge_n) / 0.28, 0.0, 1.0);
	float w_e = clamp((f.x - 0.72 - edge_n) / 0.28, 0.0, 1.0);

	int cn = terrain_code_at(tc + vec2(0.0, -1.0));
	int cs = terrain_code_at(tc + vec2(0.0, 1.0));
	int cw = terrain_code_at(tc + vec2(-1.0, 0.0));
	int ce = terrain_code_at(tc + vec2(1.0, 0.0));

	bool mid_water = (c_mid == 5 || c_mid == 6);
	if (cn != c_mid && w_n > 0.0) {
		col = mix(col, terrain_base_color(cn, world_xz), w_n * 0.58);
		if (mid_water && cn < 5) col = mix(col, vec3(0.76, 0.88, 0.96), smoothstep(0.62, 0.95, w_n) * 0.42);
	}
	if (cs != c_mid && w_s > 0.0) {
		col = mix(col, terrain_base_color(cs, world_xz), w_s * 0.58);
		if (mid_water && cs < 5) col = mix(col, vec3(0.76, 0.88, 0.96), smoothstep(0.62, 0.95, w_s) * 0.42);
	}
	if (cw != c_mid && w_w > 0.0) {
		col = mix(col, terrain_base_color(cw, world_xz), w_w * 0.58);
		if (mid_water && cw < 5) col = mix(col, vec3(0.76, 0.88, 0.96), smoothstep(0.62, 0.95, w_w) * 0.42);
	}
	if (ce != c_mid && w_e > 0.0) {
		col = mix(col, terrain_base_color(ce, world_xz), w_e * 0.58);
		if (mid_water && ce < 5) col = mix(col, vec3(0.76, 0.88, 0.96), smoothstep(0.62, 0.95, w_e) * 0.42);
	}

	// Subtle washi grain (eliminates flat digital look).
	float grain = (hash21(floor(world_xz * 14.0)) - 0.5) * 0.028;
	col += vec3(grain);

	// Soft snow cover on outdoor land tiles.
	if (snow_cover > 0.01 && c_mid != 2 && !mid_water) {
		float sn_mask = clamp(snow_cover * (0.72 + 0.35 * vnoise(world_xz * 0.7)), 0.0, 0.82);
		col = mix(col, vec3(0.86, 0.90, 0.94), sn_mask);
	}

	// Zones overlay (R=stockpile, G=farm, B=moisture).
	vec4 z = texture(zone_map, (tc + 0.5) / map_size);
	bool border = (f.x < 0.06 || f.x > 0.94 || f.y < 0.06 || f.y > 0.94);
	if (z.r > 0.5) {
		col = mix(col, vec3(0.88, 0.74, 0.28), border ? 0.58 : 0.20);
	} else if (z.g > 0.05) {
		vec3 fcol = mix(vec3(0.30, 0.72, 0.34), vec3(0.20, 0.54, 0.68), z.b);
		col = mix(col, fcol, border ? 0.55 : (0.20 + z.b * 0.16));
	}

	ALBEDO = srgb_to_linear(col * day_tint);
}
