#include "common.gdshaderinc"

uniform sampler2D picture : filter_linear_mipmap_anisotropic, repeat_enable;
uniform float sharp = 1.0;  // how sharp its shine is
uniform float strong = 0.0; // and how strong
uniform float mirror = 0.0; // how much of the sky shows in it
uniform bool once = false;  // the picture does not begin again past its edges
#ifdef SOLID
instance uniform float solid = 1.0;
#endif

// What lies exactly on something else, as the number does on the jersey, is lifted a hair towards the camera, or it would
// be chance which of them shows.
void vertex() {
	POSITION = PROJECTION_MATRIX * vec4((MODELVIEW_MATRIX * vec4(VERTEX, 1.0)).xyz * (once ? 0.998 : 1.0), 1.0);
}

void fragment() {
	vec4 c = texture(picture, UV);
	if (c.a < 0.3 || once && any(greaterThan(abs(UV - 0.5), vec2(0.5)))) { discard; }
	ALBEDO = plain(c);
#ifdef SOLID
	ALPHA = solid;
#endif
	ROUGHNESS = clamp(pow(2.0 / (sharp + 2.0), 0.25), 0.5, 0.9);
	SPECULAR = 0.2 + 0.25 * strong;
	if (mirror > 0.0) {
		ROUGHNESS = mix(0.55, 0.42, min(sqrt(mirror), 1.0));
		METALLIC = min(mirror * 0.7, 0.5);
		SPECULAR = 0.5;
	}
}
