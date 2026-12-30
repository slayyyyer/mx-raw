#include "common.gdshaderinc"

const int STUFFS = 13;
const int MAIN = 0; // as in src/machine.rs
const int DARK = 1;
const int WHITE = 2;
const int ALLOY = 3;
const int CAST = 4;
const int STEEL = 5;
const int BLACK = 6;
const int RUBBER = 7;
const int SEAT = 8;
const int BRIGHT = 9;
const int PIPE = 10;
const int COVER = 11;
const int TUBE = 12;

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
uniform vec4 flower_at;
uniform float wheel = 0.0; // how far out its tyre begins, feet, or 0 for what is no wheel
uniform float frame = 0.0;
global uniform float calm;
global uniform vec3 over;  // the light from the sky, and from the ground
global uniform vec3 under;
global uniform vec3 mud_colour;
#ifdef SOLID
instance uniform float solid = 1.0;
#else
global uniform float mud;
global uniform vec3 mud_from;
#endif

varying vec3 place;
varying vec4 made;   // where it is on its part, and how open it is there
varying vec3 inside; // of its panel, how far from its line, and whether that is there; feet
varying vec3 faces;  // which way it faces on its part
varying flat int stuff;

void vertex() {
	made = CUSTOM0;
	inside = CUSTOM1.xyz;
	stuff = int(CUSTOM1.w + 0.5);
	faces = NORMAL;
	place = (MODEL_MATRIX * vec4(VERTEX, 1.0)).xyz;
}

float on(float far) {
	return smoothstep(-0.5, 0.5, far / max(fwidth(far), 0.0005));
}

vec4 three(vec3 p, vec3 n) {
	vec3 w = pow(abs(n), vec3(4.0));
	w = max(w / (w.x + w.y + w.z) - 0.04, 0.0);
	w /= w.x + w.y + w.z;
	// most of it faces one way: what would hardly be seen is not looked up
	vec3 x = dFdx(p), y = dFdy(p);
	vec4 c = vec4(0.0);
	if (w.x > 0.0) { c += textureGrad(soil, p.zy, x.zy, y.zy) * w.x; }
	if (w.y > 0.0) { c += textureGrad(soil, p.xz, x.xz, y.xz) * w.y; }
	if (w.z > 0.0) { c += textureGrad(soil, p.xy, x.xy, y.xy) * w.z; }
	return c;
}

void fragment() {
	vec3 n = normalize(faces);
	vec3 way = (INV_VIEW_MATRIX * vec4(NORMAL, 0.0)).xyz;
	vec3 c = mix(colours[stuff], panels[stuff], on(inside.x));
	c = mix(c, lines[stuff], on(0.011 - abs(inside.y)) * on(inside.z));
	vec4 cell = UV2.x > 1.5 ? flower_at : UV2.x > 0.0 ? letters_at : number_at;
	if (abs(UV2.x) > 0.5 && all(greaterThan(UV, vec2(0.0))) && all(lessThan(UV, vec2(1.0)))) {
		vec4 ink = texture(prints, cell.xy + clamp(UV, vec2(0.01), vec2(0.99)) * cell.zw);
		if (stuff == RUBBER) { c = min(c * (1.0 + 0.55 * ink.r), vec3(1.0)); } // moulded, not printed
		else if (stuff == COVER || stuff == PIPE) { c *= 1.0 - 0.5 * ink.r; } // cut into the metal
		else if (UV2.x > 1.5) { c = mix(mix(c, vec3(0.98, 0.74, 0.16), ink.g), vec3(0.93), ink.r); }
		else {
			if (UV2.x > 0.0) { c = mix(c, panels[stuff], ink.g); } // the letters have an edge
			c = mix(c, UV2.x > 0.0 ? letters : number, ink.r);
		}
	}
	vec3 seen = linear(c);
	vec3 f = finish[stuff];
	float hard = f.x;
	float metal = f.y;
	float varnish = f.z;
	bool plastic = stuff == MAIN || stuff == WHITE || stuff == DARK;
	vec4 fine = three(made.xyz * 2.3, n);   // blotches
	vec4 grain = three(made.xyz * 17.0, n); // what can be felt
	vec3 bump = vec3(0.0);
	// how sharply it bends here: edges are what wears first
	float bend = length(fwidth(n)) / max(length(fwidth(made.xyz)), 0.0004);
	float edge = smoothstep(45.0, 130.0, bend) * smoothstep(0.42, 0.62, fine.g + 0.3 * grain.b);

	if (stuff == PIPE) {
		// it was hottest near the engine, and has the colours of that
		float hot = smoothstep(1.7, -0.95, made.z + 0.25 * (fine.b - 0.4));
		// titanium goes from straw over purple to blue
		vec3 burnt = mix(vec3(0.60, 0.52, 0.40), vec3(0.60, 0.42, 0.23), smoothstep(0.15, 0.70, hot));
		burnt = mix(burnt, vec3(0.36, 0.18, 0.26), 0.8 * smoothstep(0.86, 0.94, hot));
		burnt = mix(burnt, vec3(0.16, 0.23, 0.46), 0.8 * smoothstep(0.93, 0.975, hot));
		seen = mix(seen, burnt, 0.85 * smoothstep(0.02, 0.3, hot));
		hard += 0.06 * hot;
	} else if (stuff == CAST || stuff == COVER) {
		// sand left its grain on it
		bump = (grain.rgb - 0.5) * 0.5;
		hard += 0.2 * (grain.b - 0.5);
		seen *= 0.85 + 0.3 * grain.b;
	} else if (stuff == ALLOY) {
		// brushed along the bike
		vec4 brushed = three(made.xyz * vec3(31.0, 31.0, 1.3), n);
		hard += 0.35 * (brushed.r - 0.5);
		bump = (vec3(brushed.g, brushed.r, 0.5) - 0.5) * 0.10;
		seen *= 0.92 + 0.16 * brushed.b;
	} else if (stuff == SEAT) {
		// small lozenges that hold the rider
		vec2 q = vec2(made.x * 1.2 + made.y * 0.9, made.z) * 105.0;
		vec2 at = vec2(q.x + q.y, q.x - q.y);
		float near = 1.0 - smoothstep(0.35, 1.2, length(fwidth(at)));
		bump = vec3(cos(at.x), 0.0, cos(at.y)) * 0.22 * near;
		seen *= 1.0 + 0.25 * near * sin(at.x) * sin(at.y);
	} else if (stuff == RUBBER) {
		bump = (grain.rgb - 0.5) * 0.35;
		hard += 0.1 * (grain.b - 0.5);
		if (wheel > 0.0) {
			// knobs are torn along their edges and scoured on top
			float top = smoothstep(0.55, 0.85, made.w) * smoothstep(wheel * 0.86, wheel * 0.90, length(made.yz));
			seen = mix(seen, vec3(0.105, 0.10, 0.095), 0.8 * edge * top);
			seen *= 1.0 + 0.5 * top * (grain.r - 0.35);
			bump *= 1.0 + 1.5 * top;
		}
	} else if (plastic) {
		// moulded, not quite flat, and scratched by boots, knees and branches
		bump = (fine.rgb - 0.5) * 0.05;
		vec4 marks = three(made.xyz * vec3(3.0, 21.0, 2.2), n);
		float worn = smoothstep(0.60, 0.72, marks.r) * smoothstep(0.45, 0.6, fine.r);
		hard += 0.25 * worn + 0.12 * (fine.r - 0.5);
		varnish *= 1.0 - 0.7 * worn;
		seen = mix(seen, seen * 0.8 + 0.05, 0.4 * worn);
	} else if (stuff == STEEL && wheel > 0.0 && abs(n.x) > 0.8) {
		// the pads grind a brake in circles: a light makes a streak across it, not a mirror of all of it
		float out_there = length(made.yz);
		vec4 rings = texture(soil, vec2(out_there * 9.0, 0.37)) - 0.5;
		bump = vec3(0.0, made.yz / max(out_there, 0.01)) * (rings.r + 0.6 * rings.g) * 0.9;
		hard = 0.46 + 0.12 * rings.b;
		seen *= 0.80 + 0.5 * (rings.g + 0.5) * 0.5;
	} else if (stuff == STEEL || stuff == BRIGHT || stuff == TUBE) {
		hard += 0.2 * (fine.r - 0.5);
	}
	// paint comes off the edges of metal, and plastic turns pale there
	if (stuff == BLACK || stuff == COVER || stuff == BRIGHT) {
		seen = mix(seen, vec3(0.45), 0.75 * edge);
		metal = mix(metal, 0.9, 0.8 * edge);
	} else if (plastic) {
		seen = mix(seen, seen * 0.7 + 0.12, 0.45 * edge);
	}
	if (frame > 0.0 && (stuff == ALLOY || stuff == COVER)) {
		// boots rub here all day
		float rub = smoothstep(0.24, 0.31, abs(made.x)) * smoothstep(-0.52, -0.3, made.y) * smoothstep(0.75, 0.35, made.y) * smoothstep(-0.1, 0.2, made.z) * smoothstep(0.85, 0.6, made.z);
		rub *= smoothstep(0.35, 0.65, fine.b + 0.4 * (grain.r - 0.5));
		if (stuff == COVER) { seen = mix(seen, vec3(0.42, 0.41, 0.40), rub); metal = mix(metal, 0.9, rub); }
		hard = mix(hard, 0.24 + 0.2 * grain.g, rub);
	}
	float light = dot(seen, vec3(0.2126, 0.7152, 0.0722));
	seen *= (1.0 - 0.15 * light) * mix(1.0, calm, smoothstep(0.1, 0.6, light)); // nothing is as white as paper
	seen *= mix(0.45, 1.0, made.w); // little comes back out of a gap

	// dust lies on what faces up, stays in every corner, and is wiped off where one rubs
#ifdef SOLID
	float much = 0.0;
#else
	float low = 1.0 - smoothstep(0.2, 4.6, place.y - mud_from.y);
	float much = mud * max(sign(wheel), 0.12 + 0.88 * low);
#endif
	float lies = 0.35 * smoothstep(0.1, 0.9, way.y) + 0.85 * (1.0 - made.w);
	float dust = clamp((0.16 + 0.9 * much) * lies * (0.5 + fine.b), 0.0, 0.85);
	float film = 0.0;
	if (wheel > 0.0 && stuff == RUBBER) {
		// the ground is still between the knobs, and their tops are clean
		float out_there = length(made.yz);
		dust = max(dust, (0.25 + 0.6 * much) * (1.0 - smoothstep(wheel * 0.90, wheel * 0.97, out_there)) * (0.35 + fine.b));
		// and packed hard in some places, with none in others
		float packed = smoothstep(0.46 - 0.18 * much, 0.51 - 0.18 * much, three(made.xyz * 3.1, n).b + 0.12 * (grain.r - 0.5));
		packed *= smoothstep(0.80, 0.55, made.w + 0.25 * (fine.r - 0.5)); // what is open is knocked clean
		packed *= smoothstep(wheel * 0.80, wheel * 0.88, out_there);
		dust = max(dust, 0.95 * packed);
		bump = mix(bump, (grain.rgb - 0.5) * 1.3, packed);
	}
#ifndef SOLID
	// and what the wheels threw: large splashes, and small ones all round them
	vec4 spots = three(made.xyz * 0.9, n);
	vec4 small = three(made.xyz * 3.7, n);
	float from = 0.59 - 0.36 * much - 0.16 * much * (1.0 - made.w);
	film = smoothstep(from, from + 0.10, spots.b + 0.35 * small.b) * min(much * 8.0, 1.0);
	film = max(film, 0.9 * smoothstep(0.80 - 0.22 * much, 0.86 - 0.22 * much, small.b) * min(much * 8.0, 1.0));
	if (frame > 0.0) {
		// each wheel throws long splashes outward, over the panels behind it and up under the tail
		vec2 rear = made.zy - vec2(2.45, -0.60);
		vec2 front = made.zy - vec2(-1.98, -0.30);
		vec2 q = dot(rear, rear) < dot(front, front) ? rear : front;
		float far = length(q);
		float splash = texture(soil, vec2(atan(q.y, q.x) * 1.5, far * 0.35)).b + 0.45 * texture(soil, vec2(atan(q.y, q.x) * 5.0, far * 1.3) + 0.4).b;
		float thrown = smoothstep(0.05, 0.5, mud) * smoothstep(2.3, 1.1, far);
		float least = 0.76 - 0.24 * thrown * (0.4 + 0.6 * mud);
		film = max(film, smoothstep(least, least + 0.05, splash) * step(0.02, thrown));
	}
	bump = mix(bump, (small.rgb - 0.5) * 0.9, film);
	dust = max(dust, much * 0.25);
#endif
	vec3 dirt = mud_colour * (0.6 + 0.7 * fine.a);
	seen = mix(seen, dirt * 1.25, dust);
	seen = mix(seen, dirt, 0.92 * film);
	float dull = max(film, dust);
	NORMAL = normalize(NORMAL + (VIEW_MATRIX * MODEL_MATRIX * vec4(bump, 0.0)).xyz);
	// low sun on plastic would be a white sheet if it shone as much as metal does
	SPECULAR = (stuff == RUBBER || stuff == SEAT ? 0.3 : metal > 0.0 ? 0.5 : 0.2) * mix(0.25, 1.0, made.w) * (1.0 - 0.7 * dull);
	METALLIC = metal * (1.0 - dull);
	CLEARCOAT = varnish * (1.0 - min(dull * 1.5, 1.0)) * made.w;
	CLEARCOAT_ROUGHNESS = 0.20;
	AO = made.w;
	AO_LIGHT_AFFECT = 0.3;
	IRRADIANCE = around(over, under, way);
	ALBEDO = seen;
	ROUGHNESS = clamp(mix(hard, 0.95, dull), 0.08, 1.0);
#ifdef SOLID
	ALPHA = solid;
#endif
}
