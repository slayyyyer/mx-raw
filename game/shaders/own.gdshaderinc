#include "common.gdshaderinc"

uniform sampler2D prints : filter_linear_mipmap_anisotropic, repeat_disable; // red where the ink is, green round it
uniform sampler2D soil : filter_linear_mipmap_anisotropic, repeat_enable;
uniform vec3 base;
uniform vec3 panel0;
uniform vec3 panel1;
uniform vec3 panel2;
uniform vec3 panel3;
uniform vec3 line;   // along the edge of the first panel, twice `thread` wide
uniform float thread = 0.0;
uniform float fade = 0.0; // over how many feet the first panel breaks up into stripes
uniform float tone = 0.0; // how strong the pattern in the cloth is
uniform float seam = 0.0; // above 0 the last panel is a line, and this half its width
uniform float matt = 0.0; // how rough the second panel is, above 0
uniform vec3 ink;
uniform vec3 ink_edge;
uniform vec4 front = vec4(0.0); // where in the prints the one on the front is, and the one on the back
uniform vec4 back = vec4(0.0);
uniform float cloth = 0.0;
uniform float rough = 0.5;
uniform float coat = 0.0;
uniform float glass = 0.0;
global uniform float calm;
global uniform vec3 over;  // the light from the sky, and from the ground
global uniform vec3 under;
#ifdef SOLID
instance uniform float solid = 1.0;
#else
global uniform float mud;
global uniform vec3 mud_colour;
global uniform vec3 mud_from;
instance uniform float wind = 0.0; // feet a second
#endif

varying vec3 place;
varying vec4 made;   // where it was before anything moved, and how open it is there
varying vec4 inside; // of each panel, feet

void vertex() {
	made = CUSTOM0;
	inside = CUSTOM1;
#ifndef SOLID
	// loose cloth flaps from the front to the back
	float gust = 0.6 + 0.4 * sin(TIME * 2.3 + made.x * 2.0);
	float flap = sin(dot(made.xyz, vec3(5.0, -9.0, -13.0)) + TIME * (14.0 + 0.45 * wind)) + 0.6 * sin(dot(made.xyz, vec3(-17.0, 13.0, -7.0)) + TIME * (23.0 + 0.6 * wind));
	VERTEX += NORMAL * UV2.y * flap * gust * 0.012 * smoothstep(8.0, 70.0, wind);
#endif
	place = (MODEL_MATRIX * vec4(VERTEX, 1.0)).xyz;
}

float on(float far) {
	return smoothstep(-0.5, 0.5, far / max(fwidth(far), 0.0005));
}

// A thin line where it is 0, so wide to either side. What is thinner than a pixel fades: where the value jumps past 0 there is none.
float line_at(float far, float wide) {
	float share = min(2.0 * wide / max(fwidth(far), 0.0005), 1.0);
	return on(wide - abs(far)) * share * share;
}

vec4 three(vec3 p, vec3 n) {
	vec3 w = pow(abs(n), vec3(4.0));
	w /= w.x + w.y + w.z;
	return texture(soil, p.zy) * w.x + texture(soil, p.xz) * w.y + texture(soil, p.xy) * w.z;
}

void fragment() {
	vec3 flat_way = normalize(cross(dFdx(made.xyz), dFdy(made.xyz)));
	vec3 c = mix(base, panel3, seam > 0.0 ? line_at(inside.w, seam) : on(inside.w));
	c = mix(c, panel0, on(inside.x));
	if (fade > 0.0) {
		float d = -inside.x;
		float each = d / 0.045;
		float wide = max(fwidth(each), 0.001);
		float t = fract(each);
		float stripe = smoothstep(-0.5, 0.5, (min(t, 1.0) - clamp(d / fade, 0.0, 1.0)) / wide);
		stripe = mix(stripe, 1.0 - clamp(d / fade, 0.0, 1.0), smoothstep(0.5, 1.2, wide)); // from afar they run together
		c = mix(c, panel0, stripe * step(0.0, d) * step(d, fade));
	}
	if (thread > 0.0) { c = mix(c, line, on(thread - abs(inside.x))); }
	if (tone > 0.0) {
		// chevrons a little lighter than the cloth
		float each = (abs(made.x) * 0.9 + made.y + made.z * 0.45) / 0.075;
		float wide = max(fwidth(each), 0.001);
		float band = smoothstep(-0.5, 0.5, (0.25 - abs(fract(each) - 0.5)) / wide);
		c *= 1.0 + tone * (mix(band, 0.5, smoothstep(0.4, 1.0, wide)) - 0.5);
	}
	c = mix(c, panel1, on(inside.y));
	c = mix(c, panel2, on(inside.z));
	vec4 cell = UV2.x > 0.0 ? front : back;
	if (cell.z > 0.0 && all(greaterThan(UV, vec2(0.0))) && all(lessThan(UV, vec2(1.0))) && abs(UV2.x) > 0.15) {
		vec4 p = texture(prints, cell.xy + clamp(UV, vec2(0.01), vec2(0.99)) * cell.zw);
		c = mix(mix(c, ink_edge, p.g), ink, p.r);
	}
	vec3 seen = linear(c);
	float light = dot(seen, vec3(0.2126, 0.7152, 0.0722));
	seen *= (1.0 - 0.15 * light) * mix(1.0, calm, smoothstep(0.1, 0.6, light)); // nothing is as white as paper
	float hard = matt > 0.0 ? mix(rough, matt, on(inside.y)) : rough;
	SPECULAR = 0.5 - 0.25 * cloth;
	if (cloth > 0.0) {
		// a weave that is seen from near; the folds are in the shape
		vec4 g = three(made.xyz * 9.0, flat_way);
		NORMAL = normalize(NORMAL + vec3(g.r - 0.5, g.g - 0.5, 0.0) * 0.22 * cloth);
		RIM = 0.12 * cloth;
		RIM_TINT = 0.5;
	}
	CLEARCOAT = coat;
	CLEARCOAT_ROUGHNESS = 0.12;
	METALLIC = 0.75 * glass;
	AO = made.w;
	IRRADIANCE = around(over, under, (INV_VIEW_MATRIX * vec4(NORMAL, 0.0)).xyz);
	AO_LIGHT_AFFECT = 0.45;
#ifdef SOLID
	ALPHA = solid;
#else
	// dirt comes from below, and stays in the folds
	float low = 1.0 - smoothstep(0.2, 4.6, place.y - mud_from.y);
	vec4 spots = three(made.xyz * 0.9, flat_way);
	float much = mud * (0.12 + 0.88 * low) * (1.0 - 0.7 * glass);
	float edge = 0.59 - 0.36 * much - 0.1 * much * (1.0 - made.w);
	float film = smoothstep(edge, edge + 0.13, spots.b + 0.35 * three(made.xyz * 3.7, flat_way).b) * min(much * 8.0, 1.0);
	seen = mix(seen, mud_colour * (0.55 + 0.7 * spots.a), max(film * 0.88, much * 0.35));
	hard = mix(hard, 0.95, max(film, much * 0.5));
	METALLIC *= 1.0 - film;
	CLEARCOAT *= 1.0 - max(film, much * 0.6);
	SPECULAR *= 1.0 - 0.7 * film;
#endif
	ALBEDO = seen;
	ROUGHNESS = hard;
}
