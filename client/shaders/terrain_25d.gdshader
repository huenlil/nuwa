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
	} else if (code == 6) {
		c = vec3(0.10, 0.22, 0.38); // Deep water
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
		// Organic 2-octave domain warp + 4-tap bilinear field for curving shorelines.
		vec2 warp = vec2(
			vnoise(world_xz * 0.65 + vec2(3.1, 7.4)) - 0.5,
			vnoise(world_xz * 0.65 + vec2(19.7, 2.3)) - 0.5
		) * 0.52 + vec2(
			vnoise(world_xz * 1.9 + vec2(11.3, 5.1)) - 0.5,
			vnoise(world_xz * 1.9 + vec2(4.7, 23.9)) - 0.5
		) * 0.18;

		vec2 g = world_xz + warp - vec2(0.5);
		vec2 b0 = floor(g);
		vec2 bf = fract(g);
		vec2 bu = bf * bf * (3.0 - 2.0 * bf);

		float k00 = (1.0 - bu.x) * (1.0 - bu.y);
		float k10 = bu.x * (1.0 - bu.y);
		float k01 = (1.0 - bu.x) * bu.y;
		float k11 = bu.x * bu.y;

		int c00 = terrain_code_at(b0);
		int c10 = terrain_code_at(b0 + vec2(1.0, 0.0));
		int c01 = terrain_code_at(b0 + vec2(0.0, 1.0));
		int c11 = terrain_code_at(b0 + vec2(1.0, 1.0));

		float water_val = 0.0;
		float deep_val = 0.0;
		float land_w = 0.0;
		vec3 land_acc = vec3(0.0);

		if (c00 >= 5) {
			water_val += k00;
			if (c00 == 6) deep_val += k00;
		} else if (c00 != 2) {
			land_acc += terrain_base_color(c00, world_xz) * k00;
			land_w += k00;
		}
		if (c10 >= 5) {
			water_val += k10;
			if (c10 == 6) deep_val += k10;
		} else if (c10 != 2) {
			land_acc += terrain_base_color(c10, world_xz) * k10;
			land_w += k10;
		}
		if (c01 >= 5) {
			water_val += k01;
			if (c01 == 6) deep_val += k01;
		} else if (c01 != 2) {
			land_acc += terrain_base_color(c01, world_xz) * k01;
			land_w += k01;
		}
		if (c11 >= 5) {
			water_val += k11;
			if (c11 == 6) deep_val += k11;
		} else if (c11 != 2) {
			land_acc += terrain_base_color(c11, world_xz) * k11;
			land_w += k11;
		}

		vec3 land_col = land_w > 0.001 ? (land_acc / land_w) : terrain_base_color(4, world_xz);
		float wet = smoothstep(0.24, 0.50, water_val);
		land_col = mix(land_col, vec3(0.46, 0.40, 0.29), wet * 0.42);

		// Flowing shallow -> deep river gradient with organic downstream wave crests.
		float n_w = vnoise(world_xz * 0.42 + vec2(0.0, -TIME * 0.18));
		float deep_ratio = smoothstep(0.12, 0.78, deep_val / max(water_val, 0.001));
		vec3 shallow_c = vec3(0.24, 0.49, 0.65);
		vec3 deep_c = vec3(0.10, 0.23, 0.40);
		vec3 water_col = mix(shallow_c, deep_c, deep_ratio);
		float flow = sin(world_xz.x * 1.9 + n_w * 4.5 + world_xz.y * 0.4 - TIME * 1.2) * 0.5 + 0.5;
		float wave_arg = world_xz.y * 2.5 - TIME * 1.6 + vnoise(world_xz * 1.15) * 4.2;
		float crest = smoothstep(0.80, 0.97, sin(wave_arg + sin(world_xz.x * 1.7) * 1.1));
		water_col = mix(water_col, mix(vec3(0.40, 0.65, 0.80), vec3(0.19, 0.37, 0.56), deep_ratio), flow * 0.22);
		water_col += mix(vec3(0.30, 0.42, 0.48), vec3(0.24, 0.40, 0.58), deep_ratio) * crest * 0.26;

		is_water = smoothstep(0.45, 0.54, water_val);
		col = mix(land_col, water_col, is_water);

		// Animated lapping shoreline foam right inside the curved water edge.
		float shore_band = smoothstep(0.48, 0.54, water_val) * (1.0 - smoothstep(0.55, 0.68, water_val));
		float foam_wave = 0.55 + 0.45 * sin(world_xz.y * 3.0 - TIME * 1.8 + vnoise(world_xz * 2.5) * 5.0);
		col = mix(col, vec3(0.78, 0.89, 0.96), shore_band * foam_wave * 0.45);
	}

	// Subtle washi grain (eliminates flat digital look).
	float grain = (hash21(floor(world_xz * 14.0)) - 0.5) * 0.028;
	col += vec3(grain);

	// Soft snow cover on outdoor land tiles.
	if (snow_cover > 0.01 && c_exact != 2 && is_water < 0.35) {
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
