shader_type spatial;
render_mode cull_disabled, depth_draw_never, specular_disabled, shadows_disabled;
#include "common.gdshaderinc"

uniform sampler2D picture : filter_linear_mipmap, repeat_disable;
uniform sampler2D deep : hint_depth_texture, filter_nearest, repeat_disable;

void fragment() {
	vec4 p = INV_PROJECTION_MATRIX * vec4(SCREEN_UV * 2.0 - 1.0, texture(deep, SCREEN_UV).r, 1.0);
	float behind = VERTEX.z - p.z / p.w;
	float a = texture(picture, UV).a;
	NORMAL = normalize((VIEW_MATRIX * vec4(0.0, 1.0, 0.0, 0.0)).xyz);
	ALBEDO = linear(COLOR.rgb);
	BACKLIGHT = ALBEDO * 0.4; // the sun behind it shines through
	ALPHA = a * COLOR.a * smoothstep(-0.2, 0.8, behind);
}
