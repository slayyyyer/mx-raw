// Only where a ghost is, without any colour.
shader_type spatial;
render_mode cull_disabled, blend_mix, depth_draw_always, unshaded, shadows_disabled;

uniform sampler2D picture : filter_linear_mipmap_anisotropic, repeat_enable;
uniform bool once = false;

void vertex() {
	POSITION = PROJECTION_MATRIX * vec4((MODELVIEW_MATRIX * vec4(VERTEX, 1.0)).xyz * (once ? 0.998 : 1.0), 1.0);
}

void fragment() {
	if (texture(picture, UV).a < 0.3 || once && any(greaterThan(abs(UV - 0.5), vec2(0.5)))) { discard; }
	ALPHA = 0.0;
}
