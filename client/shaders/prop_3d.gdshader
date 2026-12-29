shader_type spatial;
render_mode unshaded, cull_back;

uniform vec3 day_tint = vec3(1.0, 0.965, 0.91);

varying vec3 v_normal;
varying vec4 v_color;

vec3 srgb_to_linear(vec3 c) {
	return pow(max(c, vec3(0.0)), vec3(2.2));
}

void vertex() {
	v_normal = normalize((MODEL_MATRIX * vec4(NORMAL, 0.0)).xyz);
	v_color = COLOR;
}

void fragment() {
	vec3 sun = normalize(vec3(0.38, 0.86, 0.34));
	float shade = mix(0.55, 1.12, clamp(dot(normalize(v_normal), sun), 0.0, 1.0));
	ALBEDO = srgb_to_linear(v_color.rgb * day_tint) * shade;
}
