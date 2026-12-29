// What a crown casts its shadow with: only where it has leaves, and how it leans in the wind. See props.gdshaderinc.
shader_type spatial;
render_mode cull_disabled, unshaded;

uniform sampler2D picture : filter_linear_mipmap, repeat_enable;

void vertex() {
	vec3 foot = MODEL_MATRIX[3].xyz;
	vec3 w = (MODEL_MATRIX * vec4(VERTEX, 1.0)).xyz;
	float high = max(w.y - foot.y, 0.0);
	float gust = 0.35 + sin(TIME * 1.1 - foot.x * 0.030 - foot.z * 0.022) * 0.6 + sin(TIME * 2.6 + foot.x * 0.11) * 0.22;
	// it is only turned, never stretched
	VERTEX += vec3(0.86, 0.0, 0.5) * mat3(MODEL_MATRIX) * gust * 0.0005 * high * high / (1.0 + 0.02 * high);
}

void fragment() {
	ALPHA = texture(picture, UV).a;
	ALPHA_SCISSOR_THRESHOLD = 0.5;
}
