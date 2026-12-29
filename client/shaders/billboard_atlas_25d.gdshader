shader_type spatial;
render_mode unshaded, cull_disabled, depth_prepass_alpha;

uniform sampler2D atlas_tex : source_color, filter_linear_mipmap, repeat_disable;
uniform vec3 day_tint = vec3(1.0, 0.965, 0.91);
uniform float wind_strength = 0.05;
uniform float inv_cos_pitch = 2.0;

varying vec2 v_uv;
varying vec3 v_col;

void vertex() {
	float sway_mask = clamp(VERTEX.y, 0.0, 1.0);
	VERTEX.y *= inv_cos_pitch;
	float w_phase = MODEL_MATRIX[3].x * 1.7 + MODEL_MATRIX[3].z * 2.3;
	VERTEX.x += sin(TIME * 1.3 + w_phase) * wind_strength * sway_mask * COLOR.a;
	v_uv = INSTANCE_CUSTOM.xy + UV * INSTANCE_CUSTOM.zw;
	v_col = COLOR.rgb;
}

vec3 srgb_to_linear(vec3 c) {
	return pow(max(c, vec3(0.0)), vec3(2.2));
}

void fragment() {
	vec4 tex = texture(atlas_tex, v_uv);
	if (tex.a < 0.04) {
		discard;
	}
	ALBEDO = tex.rgb * srgb_to_linear(v_col * day_tint);
	ALPHA = tex.a;
}
