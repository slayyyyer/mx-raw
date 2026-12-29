#include "common.gdshaderinc"

uniform vec3 colour;
global uniform vec3 over;  // the light from the sky, and from the ground
global uniform vec3 under;
#ifdef SOLID
instance uniform float solid = 1.0;
#endif

varying float shade; // of the strand, below nothing for what ties a braid
varying float along;
varying float open;

void vertex() {
	shade = CUSTOM1.x;
	along = CUSTOM1.y;
	open = CUSTOM0.w;
}

void fragment() {
	vec3 c = linear(colour) * mix(0.84, 1.14, shade) * mix(0.78, 1.1, along);
	if (shade < -0.5) { c = vec3(0.012); }
	ALBEDO = clamp(c, 0.0, 0.9);
	ROUGHNESS = 0.4;
	SPECULAR = 0.42;
	RIM = 0.25;
	RIM_TINT = 0.8;
	BACKLIGHT = c * 0.3; // light comes through it
	AO = open;
	AO_LIGHT_AFFECT = 0.4;
	if (!FRONT_FACING) { NORMAL = -NORMAL; }
	IRRADIANCE = around(over, under, (INV_VIEW_MATRIX * vec4(NORMAL, 0.0)).xyz);
#ifdef SOLID
	ALPHA = solid;
#endif
}
