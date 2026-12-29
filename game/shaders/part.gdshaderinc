#include "common.gdshaderinc"

uniform sampler2D picture : filter_linear_mipmap_anisotropic, repeat_enable;
uniform sampler2D soil : filter_linear_mipmap_anisotropic, repeat_enable; // the same as on the ground
uniform float sharp = 1.0;  // how sharp its shine is
uniform float strong = 0.0; // and how strong
uniform float mirror = 0.0; // how much of the sky shows in it
uniform bool once = false;  // the picture does not begin again past its edges
uniform int stuff = 0;      // 0 bike, 1 cloth, 2 helmet, 3 wheel
global uniform vec3 over; // the light from the sky, and from the ground
global uniform vec3 under;
global uniform float calm; // white gear under a very bright sun
#ifdef SOLID
instance uniform float solid = 1.0;
#else
global uniform float mud;        // how dirty they have become
global uniform vec3 mud_colour;
global uniform vec3 mud_from;    // the lowest of the rear wheel
#endif

varying vec3 place;

// What lies exactly on something else, as the number does on the jersey, is lifted a hair towards the camera, or it would
// be chance which of them shows.
void vertex() {
	place = (MODEL_MATRIX * vec4(VERTEX, 1.0)).xyz;
	POSITION = PROJECTION_MATRIX * vec4((MODELVIEW_MATRIX * vec4(VERTEX, 1.0)).xyz * (once ? 0.998 : 1.0), 1.0);
}

// Turns a surface as its picture's own small hills and hollows do.
vec3 uneven(vec3 n, vec3 at, vec2 uv, vec2 by) {
	vec3 x = dFdx(at);
	vec3 y = dFdy(at);
	vec2 u = dFdx(uv);
	vec2 v = dFdy(uv);
	vec3 a = cross(y, n);
	vec3 b = cross(n, x);
	vec3 t = a * u.x + b * v.x;
	vec3 s = a * u.y + b * v.y;
	float most = max(dot(t, t), dot(s, s));
	return most > 0.0 ? normalize(n + (t * by.x + s * by.y) / sqrt(most)) : n;
}

void fragment() {
	vec4 c = texture(picture, UV);
	if (c.a < 0.3 || once && any(greaterThan(abs(UV - 0.5), vec2(0.5)))) { discard; }
	vec3 seen = plain(c);
	float light = dot(seen, vec3(0.2126, 0.7152, 0.0722));
	seen *= (1.0 - 0.22 * light) * mix(1.0, calm, smoothstep(0.1, 0.6, light)); // nothing is as white as paper
	float hue = (max(seen.r, max(seen.g, seen.b)) - min(seen.r, min(seen.g, seen.b))) / max(max(seen.r, max(seen.g, seen.b)), 0.02);
	float rough = clamp(pow(2.0 / (sharp + 2.0), 0.25), 0.5, 0.9);
	SPECULAR = 0.2 + 0.25 * strong;
	if (stuff == 1) {
		// cloth: folds, and an edge that catches light
		vec2 f = texture(soil, UV * 1.7).rg + 0.5 * texture(soil, UV.yx * 4.3).gr - 0.75;
		if (!once) { NORMAL = uneven(NORMAL, VERTEX, UV, -f * 0.45); }
		rough = 0.88;
		SPECULAR = 0.25;
		RIM = 0.25;
		RIM_TINT = 0.8;
	} else if (stuff == 2) {
		rough = 0.32;
		SPECULAR = 0.5;
	} else {
		// what has a colour or is white is plastic, what is grey is metal, and what is dark is rubber or a seat
		float dark = 1.0 - smoothstep(0.015, 0.05, light);
		float grey = (1.0 - smoothstep(0.12, 0.3, hue)) * smoothstep(0.05, 0.12, light) * (1.0 - smoothstep(0.5, 0.7, light));
		rough = mix(mix(0.36, 0.42, grey), 0.82, dark);
		METALLIC = 0.55 * grey;
		SPECULAR = mix(0.5, 0.25, dark);
	}
	if (mirror > 0.0) {
		rough = mix(0.5, 0.34, min(sqrt(mirror), 1.0));
		METALLIC = max(METALLIC, min(mirror * 0.7, 0.5));
		SPECULAR = 0.5;
	}
	IRRADIANCE = around(over, under, (INV_VIEW_MATRIX * vec4(NORMAL, 0.0)).xyz);
#ifdef SOLID
	ALPHA = solid;
#else
	// dirt comes from below: wheels first, then boots and side panels, and least on the back
	float low = 1.0 - smoothstep(0.2, 4.6, place.y - mud_from.y);
	vec4 spots = texture(soil, UV * (stuff == 1 ? 1.4 : 0.7));
	float much = mud * (stuff == 3 ? 1.0 : 0.12 + 0.88 * low);
	float edge = 0.59 - 0.36 * much; // from afar the spots are about 0.54 high
	float film = smoothstep(edge, edge + 0.13, spots.b + 0.35 * texture(soil, UV * 5.1).b) * min(much * 8.0, 1.0);
	seen = mix(seen, mud_colour * (0.55 + 0.7 * spots.a), max(film * 0.88, much * 0.35));
	rough = mix(rough, 0.95, max(film, much * 0.5));
	METALLIC *= 1.0 - film;
	SPECULAR *= 1.0 - 0.7 * film;
#endif
	ALBEDO = seen;
	ROUGHNESS = rough;
}
