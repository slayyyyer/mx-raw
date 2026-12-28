shader_type canvas_item;
render_mode unshaded, blend_disabled;

uniform sampler2D from : filter_linear, repeat_disable;
uniform int by = 2; // how many times smaller

void fragment() {
	vec2 px = 1.0 / vec2(textureSize(from, 0));
	int n = by / 2;
	vec3 sum = vec3(0.0);
	for (int i = 0; i < n; i++) {
		for (int j = 0; j < n; j++) { sum += textureLod(from, UV + (vec2(float(i), float(j)) * 2.0 - float(n - 1)) * px, 0.0).rgb; }
	}
	COLOR = vec4(sum / float(n * n), 1.0);
}
