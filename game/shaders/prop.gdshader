shader_type spatial;
render_mode cull_disabled, specular_disabled;
#include "common.gdshaderinc"
#include "props.gdshaderinc"

void fragment() {
	if (between(FRAGCOORD.xy, VERTEX) && !IN_SHADOW_PASS) { discard; }
	if (!FRONT_FACING) { NORMAL = -NORMAL; } // both faces are lit as the model says
	vec4 c = texture(picture, UV);
	ALBEDO = lit(plain(c) * linear(tint.rgb), (INV_VIEW_MATRIX * vec4(NORMAL, 0.0)).y);
	ALPHA = c.a;
	ALPHA_SCISSOR_THRESHOLD = 0.5;
	ALPHA_ANTIALIASING_EDGE = 0.3;
	ALPHA_TEXTURE_COORDINATE = UV * vec2(textureSize(picture, 0));
	BACKLIGHT = ALBEDO * leaves;
}
