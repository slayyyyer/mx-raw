// Loose lumps of dirt. Each lies on the ground wherever that is by now, so a rut takes them down with it.
shader_type spatial;
render_mode specular_disabled;
#include "heights.gdshaderinc"

uniform sampler2D soil : filter_linear_mipmap, repeat_enable;
uniform float reach = 80.0; // feet from the eye to the last of them

varying vec3 made;
varying vec3 way;

void vertex() {
	vec3 foot = MODEL_MATRIX[3].xyz;
	vec2 g = foot.xz / grid;
	ivec2 c = ivec2(floor(g));
	vec2 f = g - vec2(c);
	float y = mix(mix(height(c), height(c + ivec2(1, 0)), f.x), mix(height(c + ivec2(0, 1)), height(c + ivec2(1, 1)), f.x), f.y);
	float off = distance(vec3(foot.x, y, foot.z), CAMERA_POSITION_WORLD);
	made = VERTEX * 3.0 + foot;
	VERTEX *= 1.0 - smoothstep(0.6, 1.0, off / reach);
	way = mat3(MODEL_MATRIX) * VERTEX;
	// so small a thing has light from all round: its dark side is no darker than a hollow in the ground
	NORMAL = inverse(MODEL_NORMAL_MATRIX) * normalize(normalize(MODEL_NORMAL_MATRIX * NORMAL) + normalize(slope(c)) * 2.2);
	VERTEX = (inverse(MODEL_MATRIX) * vec4(way + vec3(foot.x, y + foot.y, foot.z), 1.0)).xyz;
}

void fragment() {
	float fine = texture(soil, made.xz * 0.4 + made.y * 0.3).a;
	LIGHT_VERTEX = VERTEX + (VIEW_MATRIX * vec4(0.0, 0.2, 0.0, 0.0)).xyz; // it does not shade itself
	// its foot is in the shade of the ground and of what lies beside it
	ALBEDO = COLOR.rgb * (0.65 + 0.7 * fine) * mix(0.7, 1.12, smoothstep(-0.04, 0.09, way.y));
}
