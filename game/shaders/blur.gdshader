// Smears what moved past while the shutter was open. It is drawn before dust and dirt, and leaves out you and your bike.
shader_type spatial;
render_mode unshaded, depth_test_disabled, depth_draw_never, shadows_disabled, cull_disabled, fog_disabled;
stencil_mode read, compare_not_equal, 1;

uniform sampler2D screen : hint_screen_texture, filter_linear, repeat_disable;
uniform sampler2D deep : hint_depth_texture, filter_nearest, repeat_disable;
uniform mat4 before = mat4(1.0); // from here to where it was
const float MOST = 0.012; // of the picture's width: more would wipe the ground clean

void vertex() {
	POSITION = vec4(VERTEX.xy * 2.0, 1.0, 1.0);
}

float far(vec2 uv, mat4 back) {
	vec4 p = back * vec4(uv * 2.0 - 1.0, max(texture(deep, uv).r, 0.00001), 1.0);
	return -p.z / p.w;
}

void fragment() {
	vec4 p = INV_PROJECTION_MATRIX * vec4(SCREEN_UV * 2.0 - 1.0, max(texture(deep, SCREEN_UV).r, 0.00001), 1.0);
	p /= p.w;
	vec4 q = PROJECTION_MATRIX * (before * p);
	vec2 way = q.w > 0.1 ? q.xy / q.w * 0.5 + 0.5 - SCREEN_UV : vec2(0.0);
	float much = length(way);
	if (much < 0.0009) { discard; }
	way *= min(MOST / much, 1.0);
	float here = -p.z;
	// a grain in place of steps
	float start = fract(52.9829189 * fract(dot(FRAGCOORD.xy, vec2(0.06711056, 0.00583715)))) - 0.5;
	vec3 sum = texture(screen, SCREEN_UV).rgb;
	float all = 1.0;
	for (int i = 0; i < 7; i++) {
		vec2 uv = SCREEN_UV + way * ((float(i) + 0.5 + start) / 7.0 - 0.5);
		// what is well in front of it, as you are, does not smear over it
		float w = step(here * 0.8 - 1.0, far(uv, INV_PROJECTION_MATRIX));
		sum += texture(screen, uv).rgb * w;
		all += w;
	}
	ALBEDO = sum / all;
}
