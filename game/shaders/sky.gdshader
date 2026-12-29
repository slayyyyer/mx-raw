shader_type sky;
#include "common.gdshaderinc"

uniform sampler2D north : filter_linear, repeat_disable;
uniform sampler2D east : filter_linear, repeat_disable;
uniform sampler2D south : filter_linear, repeat_disable;
uniform sampler2D west : filter_linear, repeat_disable;
uniform sampler2D above : filter_linear, repeat_disable;
uniform bool top = false;
uniform vec3 ground = vec3(0.2); // how bright it is, for what shines in metal and paint

// The sides of a cube around you. Past 45 degrees up or down their edges carry on.
void sky() {
	vec3 d = EYEDIR;
	float far = max(abs(d.x), abs(d.z));
	float v = clamp(-d.y / far, -1.0, 1.0) * 0.5 + 0.5;
	vec3 c;
	if (top && d.y > far) { c = textureLod(above, vec2(d.x, -d.z) / d.y * 0.5 + 0.5, 0.0).rgb; }
	else if (abs(d.z) >= abs(d.x)) {
		if (d.z < 0.0) { c = textureLod(north, vec2(d.x / far * 0.5 + 0.5, v), 0.0).rgb; }
		else { c = textureLod(south, vec2(-d.x / far * 0.5 + 0.5, v), 0.0).rgb; }
	}
	else if (d.x > 0.0) { c = textureLod(east, vec2(d.z / far * 0.5 + 0.5, v), 0.0).rgb; }
	else { c = textureLod(west, vec2(-d.z / far * 0.5 + 0.5, v), 0.0).rgb; }
	COLOR = linear(c);
	if (AT_CUBEMAP_PASS) { COLOR = mix(ground, COLOR, smoothstep(-0.06, 0.02, d.y)); }
}
