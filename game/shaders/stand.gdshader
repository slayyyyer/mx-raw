// What is solid and stands on the ground: bales, boards, posts and sheds. Dirt splashes up at it from there.
shader_type spatial;
render_mode cull_disabled;
#include "common.gdshaderinc"
#include "props.gdshaderinc"

uniform sampler2D soil : filter_linear_mipmap_anisotropic, repeat_enable;
instance uniform vec3 earth = vec3(0.2, 0.13, 0.08); // the ground where it stands

void fragment() {
	if (between(FRAGCOORD.xy, VERTEX) && !IN_SHADOW_PASS) { discard; }
	if (!FRONT_FACING) { NORMAL = -NORMAL; } // both faces are lit as the model says
	vec4 c = texture(picture, UV);
	ALPHA = c.a;
	ALPHA_SCISSOR_THRESHOLD = 0.5;
	ALPHA_ANTIALIASING_EDGE = 0.3;
	ALPHA_TEXTURE_COORDINATE = UV * vec2(textureSize(picture, 0));
	vec3 world = (INV_VIEW_MATRIX * vec4(VERTEX, 1.0)).xyz;
	vec3 way = (INV_VIEW_MATRIX * vec4(NORMAL, 0.0)).xyz;
	float high = world.y - MODEL_MATRIX[3].y;
	// laid on from the side it faces most
	vec3 to = abs(way);
	bool flat_top = to.y > max(to.x, to.z);
	vec3 u = flat_top || to.z > to.x ? vec3(1.0, 0.0, 0.0) : vec3(0.0, 0.0, 1.0);
	vec3 v = flat_top ? vec3(0.0, 0.0, 1.0) : vec3(0.0, 1.0, 0.0);
	vec2 at = vec2(dot(world, u), dot(world, v));
	vec4 wide = texture(soil, at / 3.1);
	vec4 fine = texture(soil, at / 0.83 + 0.4);
	// most of it low down, and single splashes higher up
	float low = smoothstep(1.5, 0.0, high);
	float least = 0.55 - 0.24 * low;
	float film = smoothstep(least, least + 0.07, wide.b + 0.45 * (fine.b - 0.39));
	float dust = 0.05 + 0.20 * low + 0.30 * smoothstep(0.6, 0.95, way.y) * (0.4 + wide.a);
	float dirty = max(0.92 * film, dust);
	vec3 seen = lit(plain(c) * linear(tint.rgb), way.y);
	seen = mix(seen, earth * (0.65 + 0.7 * fine.a), dirty);
	// little light gets in where it touches the ground
	seen *= mix(0.5, 1.0, smoothstep(-0.05, 0.4, high));
	ALBEDO = seen;
	// nothing that is covered with cloth or sheet is quite flat
	vec4 wave = texture(soil, at / 6.3 + 0.7) - 0.5;
	vec3 bent = way + (u * wave.r + v * wave.g) * 0.30 + (u * (fine.r - 0.5) + v * (fine.g - 0.5)) * (0.10 + 0.5 * film);
	NORMAL = normalize((VIEW_MATRIX * vec4(bent, 0.0)).xyz);
	SPECULAR = 0.35 * (1.0 - dirty);
	ROUGHNESS = mix(0.50, 1.0, dirty);
}
