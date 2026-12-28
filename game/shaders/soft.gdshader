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
	BACKLIGHT = ALBEDO * leaves;
}
