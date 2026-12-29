shader_type spatial;
render_mode cull_disabled, depth_draw_never, specular_disabled;
#include "common.gdshaderinc"

uniform sampler2D picture : filter_linear_mipmap, repeat_disable;
uniform sampler2D deep : hint_depth_texture, filter_nearest, repeat_disable;

void fragment() {
	vec4 p = INV_PROJECTION_MATRIX * vec4(SCREEN_UV * 2.0 - 1.0, texture(deep, SCREEN_UV).r, 1.0);
	float behind = VERTEX.z - p.z / p.w;
	float a = texture(picture, UV).a;
	// a puff is round: brighter where it faces the sun, and all of it mostly lit from above
	vec2 px = inverse(mat2(dFdx(UV), dFdy(UV))) * (UV - 0.5);
	vec3 off = dFdx(VERTEX) * px.x + dFdy(VERTEX) * px.y;
	float wide = max(length(dFdx(VERTEX)) / max(length(dFdx(UV)), 0.00001), 0.001);
	NORMAL = normalize((VIEW_MATRIX * vec4(0.0, 0.9, 0.0, 0.0)).xyz + off / wide * 2.6 + vec3(0.0, 0.0, 0.25));
	ALBEDO = linear(COLOR.rgb);
	BACKLIGHT = ALBEDO * 0.4; // the sun behind it shines through
	ALPHA = a * COLOR.a * smoothstep(-0.2, 0.8, behind);
}
