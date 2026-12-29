#include "common.gdshaderinc"

const int STUFFS = 12;
const int RUBBER = 7; // as in src/machine.rs
const int PIPE = 10;

uniform sampler2D prints : filter_linear_mipmap_anisotropic, repeat_disable; // red where the ink is, green round it
uniform sampler2D soil : filter_linear_mipmap_anisotropic, repeat_enable;
uniform vec3 colours[STUFFS];
uniform vec3 panels[STUFFS];
uniform vec3 lines[STUFFS];
uniform vec3 finish[STUFFS]; // how rough it is, how much of a metal, how much varnish is on it
uniform vec3 letters;
uniform vec3 number;
uniform vec4 letters_at; // where in the prints
uniform vec4 number_at;
uniform float wheel = 0.0;
global uniform float calm;
#ifdef SOLID
instance uniform float solid = 1.0;
#else
global uniform float mud;
global uniform vec3 mud_colour;
global uniform vec3 mud_from;
#endif

varying vec3 place;
varying vec4 made;   // where it is on its part, and how open it is there
varying vec3 inside; // of its panel, how far from its line, and whether that is there; feet
varying flat int stuff;

void vertex() {
	made = CUSTOM0;
	inside = CUSTOM1.xyz;
	stuff = int(CUSTOM1.w + 0.5);
	place = (MODEL_MATRIX * vec4(VERTEX, 1.0)).xyz;
}

float on(float far) {
	return smoothstep(-0.5, 0.5, far / max(fwidth(far), 0.0005));
}

vec4 three(vec3 p, vec3 n) {
	vec3 w = pow(abs(n), vec3(4.0));
	w /= w.x + w.y + w.z;
	return texture(soil, p.zy) * w.x + texture(soil, p.xz) * w.y + texture(soil, p.xy) * w.z;
}

void fragment() {
	vec3 flat_way = normalize(cross(dFdx(made.xyz), dFdy(made.xyz)));
	vec3 c = mix(colours[stuff], panels[stuff], on(inside.x));
	c = mix(c, lines[stuff], on(0.011 - abs(inside.y)) * on(inside.z));
	vec4 cell = UV2.x > 0.0 ? letters_at : number_at;
	if (abs(UV2.x) > 0.5 && all(greaterThan(UV, vec2(0.0))) && all(lessThan(UV, vec2(1.0)))) {
		c = mix(c, UV2.x > 0.0 ? letters : number, texture(prints, cell.xy + clamp(UV, vec2(0.01), vec2(0.99)) * cell.zw).r);
	}
	vec3 seen = linear(c);
	vec3 f = finish[stuff];
	vec4 fine = three(made.xyz * 2.3, flat_way);
	if (stuff == PIPE) {
		// it was hottest near the engine, and has the colours of that
		float hot = smoothstep(0.9, -0.5, made.z + 0.5 * (fine.b - 0.5));
		seen = mix(seen, mix(vec3(0.36, 0.24, 0.13), vec3(0.17, 0.17, 0.30), smoothstep(0.35, 0.9, hot)), 0.75 * smoothstep(0.0, 0.5, hot));
	}
	float light = dot(seen, vec3(0.2126, 0.7152, 0.0722));
	seen *= (1.0 - 0.15 * light) * mix(1.0, calm, smoothstep(0.1, 0.6, light)); // nothing is as white as paper
	seen *= mix(0.55, 1.0, made.w); // little comes back out of a gap
	// use has made it a little uneven everywhere
	float hard = clamp(f.x + (fine.r - 0.5) * 0.35, 0.05, 1.0);
	SPECULAR = stuff == RUBBER ? 0.3 : 0.5;
	METALLIC = f.y;
	CLEARCOAT = f.z;
	CLEARCOAT_ROUGHNESS = 0.12;
	AO = made.w;
	AO_LIGHT_AFFECT = 0.45;
#ifdef SOLID
	ALPHA = solid;
#else
	// dirt comes from below, wheels first, and stays where nothing wipes it off
	float low = 1.0 - smoothstep(0.2, 4.6, place.y - mud_from.y);
	vec4 spots = three(made.xyz * 0.9, flat_way);
	float much = mud * max(wheel, 0.12 + 0.88 * low);
	float edge = 0.59 - 0.36 * much - 0.16 * much * (1.0 - made.w);
	float film = smoothstep(edge, edge + 0.13, spots.b + 0.35 * three(made.xyz * 3.7, flat_way).b) * min(much * 8.0, 1.0);
	seen = mix(seen, mud_colour * (0.55 + 0.7 * spots.a), max(film * 0.88, much * 0.35));
	hard = mix(hard, 0.95, max(film, much * 0.5));
	METALLIC *= 1.0 - max(film, much * 0.35);
	CLEARCOAT *= 1.0 - max(film, much * 0.6);
	SPECULAR *= 1.0 - 0.7 * film;
#endif
	ALBEDO = seen;
	ROUGHNESS = hard;
}
