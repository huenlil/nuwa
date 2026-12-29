shader_type canvas_item;
// Honogurashi paper grain + vignette overlay (Godot_spec.md 2.1 / 2.3).
// Static washi-fibre noise at low alpha plus soft edge darkening.
// Rendered on a CanvasLayer above the world, below the HUD.

uniform float noise_alpha : hint_range(0.0, 0.2) = 0.08;
uniform float vignette_strength : hint_range(0.0, 0.4) = 0.18;
uniform vec4 paper_tint : source_color = vec4(0.953, 0.925, 0.882, 1.0);
uniform vec4 shade_tint : source_color = vec4(0.180, 0.161, 0.141, 1.0);

float hash12(vec2 p) {
	vec3 p3 = fract(vec3(p.xyx) * 0.1031);
	p3 += dot(p3, p3.yzx + 33.33);
	return fract((p3.x + p3.y) * p3.z);
}

void fragment() {
	// Two-octave fibre grain: coarse blotches + fine speckle.
	float coarse = hash12(floor(FRAGCOORD.xy / 3.0));
	float fine = hash12(floor(FRAGCOORD.xy));
	float grain = coarse * 0.65 + fine * 0.35;
	// Slight horizontal fibre streaks, like washi paper.
	float fibre = hash12(vec2(floor(FRAGCOORD.x / 14.0), floor(FRAGCOORD.y)));
	grain = mix(grain, fibre, 0.25);

	vec2 centered = UV - vec2(0.5);
	centered.x *= 1.25;
	float dist = length(centered) * 1.4142;
	float vignette = smoothstep(0.55, 1.15, dist) * vignette_strength;

	vec3 col = mix(shade_tint.rgb, paper_tint.rgb, grain);
	float alpha = noise_alpha * (0.45 + 0.55 * abs(grain - 0.5) * 2.0) + vignette;
	// Vignette darkens toward warm charcoal; grain lightens toward paper.
	col = mix(col, shade_tint.rgb, clamp(vignette * 3.0, 0.0, 1.0));
	COLOR = vec4(col, alpha);
}
