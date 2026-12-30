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
uniform float fade = 0.0; // over how many feet the first panel breaks up into dots
uniform float tone = 0.0; // how strong the pattern in the cloth is
uniform float seam = 0.0; // above 0 the last panel is a line, and this half its width
uniform float ribs = 0.0; // above 0 the last panel stretches, and this is how far apart its ribs are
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
global uniform vec3 sunward;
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

// How a surface faces that is so many feet higher than it was made.
vec3 raised(vec3 n, vec3 at, float high) {
	vec3 x = dFdx(at), y = dFdy(at);
	vec3 a = cross(y, n), b = cross(n, x);
	float all = dot(x, a);
	return normalize(abs(all) * n - sign(all) * (dFdx(high) * a + dFdy(high) * b));
}

// A seam where two panels meet: how deep it is drawn in, and the thread to either side of it.
vec2 sewn(float far, float along) {
	float size = max(fwidth(far), 0.0002);
	float near = 1.0 - smoothstep(0.004, 0.012, size);
	float deep = exp(-far * far / 0.00006);
	float dash = smoothstep(0.25, 0.35, abs(fract(along / 0.03) - 0.5));
	return vec2(deep, smoothstep(0.5, -0.5, (abs(abs(far) - 0.017) - 0.0022) / size) * (1.0 - dash)) * near;
}

// Small wrinkles in loose cloth, 0 to 1: round on top, wide between, and gathered in some places.
float wrinkles(vec3 p) {
	vec3 q = p + 0.045 * sin(p.yzx * 13.0 + vec3(0.0, 2.0, 4.0)) + 0.016 * sin(p.zxy * 31.0);
	float a = 0.5 + 0.5 * cos(dot(q, vec3(46.0, 26.0, 36.0)));
	float b = 0.5 + 0.5 * cos(dot(q, vec3(-34.0, 38.0, 50.0)) + 2.6);
	float here = 0.5 + 0.5 * sin(dot(p, vec3(9.0, -13.0, 11.0))) * sin(dot(p, vec3(-7.0, 8.0, 12.0)) + 0.7);
	return a * sqrt(a) * smoothstep(0.35, 0.8, here) + b * sqrt(b) * smoothstep(0.65, 0.2, here);
}

void fragment() {
	vec3 flat_way = normalize(cross(dFdx(made.xyz), dFdy(made.xyz)));
	vec3 c = seam > 0.0 ? base : mix(base, panel3, on(inside.w));
	c = mix(c, panel0, on(inside.x));
	if (fade > 0.0) {
		float d = -inside.x;
		float share = 1.0 - clamp(d / fade, 0.0, 1.0);
		vec3 w = abs(flat_way);
		vec2 q = (w.x > w.y && w.x > w.z ? made.zy : w.y > w.z ? made.xz : made.xy) / 0.040;
		q = vec2(q.x + q.y, q.x - q.y);
		float wide = max(length(fwidth(q)) * 0.7, 0.001);
		float dots = smoothstep(-0.5, 0.5, (0.74 * sqrt(share) - length(fract(q) - 0.5)) / wide);
		dots = mix(dots, share, smoothstep(0.35, 0.9, wide)); // from afar they run together
		c = mix(c, panel0, dots * step(0.0, d) * step(d, fade));
	}
	if (seam > 0.0) { c = mix(c, panel3, line_at(inside.w, seam)); } // over the dots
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
	if (matt > 0.0) {
		// boots are scratched along by the bike, most of all low down
		vec4 cuts = three(made.xyz * vec3(5.0, 14.0, 1.6), flat_way);
		float worn = smoothstep(0.47, 0.56, cuts.b) * (0.35 + 0.65 * three(made.xyz * 1.3, flat_way).r);
		seen = mix(seen, mix(seen * 0.45, vec3(0.16), 0.4), 0.55 * worn);
		hard = mix(hard, 0.75, worn);
	}
	if (glass > 0.0) {
		// a mirror whose colour turns with how it is looked at
		float turn = 1.0 - clamp(dot(NORMAL, VIEW), 0.0, 1.0);
		seen = mix(seen, seen.brg * 0.7 + seen * 0.3, smoothstep(0.05, 0.75, turn));
		seen = mix(seen, vec3(light + 0.35), 0.25);
	}
	SPECULAR = 0.5 - 0.25 * cloth;
	if (cloth > 0.0) {
		// a weave that is seen from near; the folds are in the shape
		vec4 g = three(made.xyz * 9.0, flat_way);
		NORMAL = normalize(NORMAL + vec3(g.r - 0.5, g.g - 0.5, 0.0) * 0.22 * cloth);
		RIM = 0.3 * cloth;
		RIM_TINT = 0.6;
		// no cloth is quite black, least of all with dust in it
		seen += 0.026 * cloth * (1.0 - smoothstep(0.02, 0.2, light));
		float high = 0.0;
		float along = made.x * 0.9 + made.y * 1.1 + made.z * 0.8;
		vec2 s = max(sewn(inside.y, along), sewn(inside.z, along));
		if (seam <= 0.0) { s = max(s, sewn(inside.w, along)); }
		if (fade <= 0.0) { s = max(s, sewn(inside.x, along)); }
		if (ribs > 0.0) { s = max(s, sewn(made.x, made.y + made.z)); } // up the middle, in front and behind
		high -= 0.0035 * s.x;
		seen = mix(seen * (1.0 - 0.45 * s.x), vec3(0.22), 0.5 * s.y);
		if (ribs > 0.0) {
			float each = UV2.x / ribs;
			float much = on(inside.w) * (1.0 - on(inside.x)) * (1.0 - smoothstep(0.3, 0.8, fwidth(each)));
			float rib = abs(sin(each * PI));
			high += 0.006 * rib * much;
			seen *= mix(1.0, 0.45 + 0.75 * rib, much);
		}
		if (seam > 0.0) {
			// collar and cuffs are knitted in ribs
			float each = inside.z / 0.0135;
			float much = on(inside.z) * (1.0 - smoothstep(0.3, 0.8, fwidth(each)));
			float rib = abs(sin(each * PI));
			high += 0.0045 * rib * much;
			seen *= mix(1.0, 0.55 + 0.65 * rib, much);
		}
		// finer than the folds in the shape: most where it is loose or squeezed, none on what is stretched or padded
		float slack = clamp(0.35 + UV2.y + 0.7 * (1.0 - made.w), 0.0, 1.0) * (1.0 - smoothstep(0.006, 0.02, length(fwidth(made.xyz))));
		// where the light only just does not reach, one would stick out into it
		slack *= smoothstep(0.04, 0.40, abs(dot(NORMAL, (VIEW_MATRIX * vec4(sunward, 0.0)).xyz)));
		if (ribs > 0.0) { slack *= (1.0 - on(inside.w)) * (1.0 - on(inside.y)); }
		float fold = wrinkles(made.xyz);
		high += 0.0042 * slack * fold;
		seen *= 1.0 - 0.16 * slack * (0.4 - fold);
		// the second panel is a mesh that lets the wind through
		vec2 q = vec2(made.x + made.z, made.y + 0.5 * made.z) / 0.021;
		q.x += 0.5 * mod(floor(q.y), 2.0);
		float hole = smoothstep(0.30, 0.18, length(fract(q) - 0.5)) * on(inside.y) * (1.0 - smoothstep(0.25, 0.6, length(fwidth(made.xyz)) / 0.021));
		seen *= 1.0 - 0.6 * hole;
		NORMAL = raised(NORMAL, VERTEX, high);
	}
	CLEARCOAT = coat;
	CLEARCOAT_ROUGHNESS = 0.05;
	METALLIC = glass;
	AO = mix(made.w, 1.0, glass);
	IRRADIANCE = around(over, under, (INV_VIEW_MATRIX * vec4(NORMAL, 0.0)).xyz);
	AO_LIGHT_AFFECT = 0.45 + 0.3 * cloth;
#ifdef SOLID
	ALPHA = solid;
#else
	// dirt comes from below, and stays in the folds
	float low = 1.0 - smoothstep(0.2, 4.6, place.y - mud_from.y);
	vec4 spots = three(made.xyz * 0.9, flat_way);
	float much = mud * (0.12 + 0.88 * low) * (1.0 - 0.7 * glass);
	float edge = 0.59 - 0.36 * much - 0.1 * much * (1.0 - made.w);
	float film = smoothstep(edge, edge + 0.13, spots.b + 0.35 * three(made.xyz * 3.7, flat_way).b) * min(much * 8.0, 1.0);
	// the rear wheel throws a stripe of it up the back, and those ahead throw some at the chest, in long splashes
	float behind = smoothstep(0.1, 0.6, flat_way.z + 0.35 * flat_way.y) * exp(-made.x * made.x / 0.10);
	float ahead = 0.55 * smoothstep(0.2, 0.7, -flat_way.z);
	vec2 at = vec2(made.x, made.y - 0.6 * made.z);
	float splash = texture(soil, at * vec2(2.6, 0.55)).b + 0.45 * texture(soil, at.yx * vec2(1.9, 6.0) + 0.37).b;
	float thrown = max(behind, ahead) * smoothstep(0.05, 0.5, mud) * (1.0 - 0.8 * glass);
	float least = 0.75 - 0.26 * thrown * (0.4 + 0.6 * mud);
	film = max(film, smoothstep(least, least + 0.05, splash) * step(0.02, thrown));
	seen = mix(seen, mud_colour * (0.55 + 0.7 * spots.a), max(film * 0.88, much * 0.35));
	hard = mix(hard, 0.95, max(film, much * 0.5));
	METALLIC *= 1.0 - film;
	CLEARCOAT *= 1.0 - max(film, much * 0.6);
	SPECULAR *= 1.0 - 0.7 * film;
#endif
	ALBEDO = seen;
	ROUGHNESS = hard;
}
