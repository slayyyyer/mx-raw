shader_type spatial;
render_mode unshaded, blend_add, cull_disabled, depth_draw_never, depth_test_disabled, fog_disabled, shadows_disabled;
#include "common.gdshaderinc"

uniform sampler2D picture : filter_linear_mipmap, repeat_disable;

void fragment() {
	// what a light leaves on the lens is added to what is seen
	ALBEDO = linear(clamp(texture(picture, UV).rgb * COLOR.rgb, vec3(0.0), vec3(1.0)));
}
