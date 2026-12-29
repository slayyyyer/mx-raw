shader_type spatial;
render_mode cull_disabled;
#include "common.gdshaderinc"
#include "heights.gdshaderinc"

uniform sampler2D slopes : filter_linear_mipmap, repeat_disable;  // of the whole map, for what is far away
uniform sampler2D hollows : filter_linear_mipmap, repeat_disable; // how much lower it lies than what is around it
uniform float damp : hint_range(0.0, 1.0) = 1.0; // how dark the dirt is there
uniform sampler2D far : filter_linear_mipmap_anisotropic, repeat_disable;
uniform sampler2D near1 : filter_linear, repeat_disable;
uniform sampler2D near2 : filter_linear, repeat_disable;
uniform sampler2D near3 : filter_linear, repeat_disable;
uniform sampler2D less1 : filter_linear, repeat_disable; // the same, a half, a quarter and an eighth the size
uniform sampler2D less2 : filter_linear, repeat_disable;
uniform sampler2D less3 : filter_linear, repeat_disable;
// which of the three shows the wide piece and which the fine one, while the third is painted
uniform int which1 = 0;
uniform int which2 = 1;
uniform vec4 at1; // x0, z0, side, 1 if painted
uniform vec4 at2;
uniform vec3 bare = vec3(0.0); // the dirt that shows on far hills where the grass is gone, if any
uniform float grain : hint_range(0.0, 2.0) = 0.35; // how much the dirt's picture stands out
uniform sampler2D soil : filter_linear_mipmap_anisotropic, repeat_enable; // which way it faces, how high, how open
uniform float soil_feet = 8.0;
uniform float rough : hint_range(0.0, 3.0) = 1.0; // how much of that shows

varying vec3 place;

void vertex() {
	vec3 w = (MODEL_MATRIX * vec4(VERTEX.x * grid, 0.0, VERTEX.z * grid, 1.0)).xyz;
	ivec2 c = clamp(ivec2(round(w.xz / grid)), ivec2(0), ivec2(side - 1));
	w.xz = vec2(c) * grid;
	w.y = height(c) + VERTEX.y; // what hangs below the edges closes the gaps between neighbours
	place = w;
	VERTEX = (inverse(MODEL_MATRIX) * vec4(w, 1.0)).xyz;
	NORMAL = normalize(slope(c));
}

vec3 less(sampler2D pic, vec2 uv, float level) {
	// 2048, 1024 and 512 pixels a side, one below the other in 2048 by 3584
	float s = 1.0;
	float top = 0.0;
	if (level > 1.5) { s = 0.25; top = 3072.0; } else if (level > 0.5) { s = 0.5; top = 2048.0; }
	vec2 px = clamp(uv * 2048.0 * s, vec2(0.5), vec2(2048.0 * s - 0.5));
	return textureLod(pic, (px + vec2(0.0, top)) / vec2(2048.0, 3584.0), 0.0).rgb;
}

vec3 close(sampler2D full, sampler2D pic, vec2 uv, float level) {
	if (level <= 0.0) { return textureLod(full, uv, 0.0).rgb; }
	float low = min(floor(level), 2.0);
	vec3 a = low < 0.5 ? textureLod(full, uv, 0.0).rgb : less(pic, uv, low - 1.0);
	return mix(a, less(pic, uv, low), clamp(level - low, 0.0, 1.0));
}

vec3 sheet(int k, vec2 uv, float level) {
	if (k == 0) { return close(near1, less1, uv, level); }
	if (k == 1) { return close(near2, less2, uv, level); }
	return close(near3, less3, uv, level);
}

float inside(vec4 at, vec2 uv) {
	vec2 e = min(uv, 1.0 - uv);
	return at.w * smoothstep(0.0, 0.05, min(e.x, e.y));
}

vec3 painted(vec2 xz, vec2 dx, vec2 dz) {
	vec3 c = textureGrad(far, xz / (grid * float(side - 1)), dx / (grid * float(side - 1)), dz / (grid * float(side - 1))).rgb;
	// between the longer and the shorter way a pixel reaches
	float wide = mix(max(length(dx), length(dz)), min(length(dx), length(dz)), 0.5);
	vec2 a = (xz - at1.xy) / max(at1.z, 1.0);
	float k = inside(at1, a);
	if (k > 0.0) { c = mix(c, sheet(which1, a, log2(max(wide * 4096.0 / at1.z, 1.0))), k * (1.0 - smoothstep(2.5, 3.0, log2(max(wide * 4096.0 / at1.z, 1.0))))); }
	vec2 b = (xz - at2.xy) / max(at2.z, 1.0);
	k = inside(at2, b);
	if (k > 0.0) { c = mix(c, sheet(which2, b, log2(max(wide * 4096.0 / at2.z, 1.0))), k * (1.0 - smoothstep(2.5, 3.0, log2(max(wide * 4096.0 / at2.z, 1.0))))); }
	return c;
}

// Clods and pebbles at two sizes, the smaller turned so that they never line up, and each in two places by turns.
vec4 dirt(vec2 xz) {
	vec2 a = xz / soil_feet;
	vec2 b = mat2(vec2(0.829, 0.559), vec2(-0.559, 0.829)) * xz / (soil_feet * 0.37);
	float turn = smoothstep(0.42, 0.58, texture(soil, xz / 71.0).b);
	vec4 big = mix(texture(soil, a), texture(soil, a.yx * vec2(-1.0, 1.0) + 0.37).yxzw * vec4(1.0, -1.0, 1.0, 1.0) + vec4(0.0, 1.0, 0.0, 0.0), turn);
	vec4 small = texture(soil, b);
	vec2 n = small.xy * 2.0 - 1.0;
	n = vec2(0.829 * n.x + 0.559 * n.y, -0.559 * n.x + 0.829 * n.y);
	return vec4((big.xy * 2.0 - 1.0) + n * 0.5, big.b, big.a + (small.a - 0.5) * 0.6);
}

void fragment() {
	vec2 xz = place.xz;
	vec2 dx = dFdx(xz);
	vec2 dz = dFdy(xz);
	vec3 paint = painted(xz, dx, dz);
	float off = length(VERTEX);
	vec2 g = xz / grid;
	ivec2 c = ivec2(floor(g));
	vec2 f = g - vec2(c);
	vec2 s = textureLod(slopes, (g + 0.5) / float(side), log2(max(max(length(dx), length(dz)) / grid, 1.0))).rg * 2.0 - 1.0;
	vec3 n = vec3(s.x, sqrt(max(1.0 - dot(s, s), 0.01)), s.y);
	float k = 1.0 - smoothstep(90.0, 150.0, off);
	if (k > 0.0) {
		vec3 m = mix(mix(slope(c), slope(c + ivec2(1, 0)), f.x), mix(slope(c + ivec2(0, 1)), slope(c + ivec2(1, 1)), f.x), f.y);
		n = mix(n, normalize(m), k);
	}
	float bump = grain * (1.0 - smoothstep(15.0, 60.0, off));
	if (bump > 0.0) {
		float step_ = 0.11;
		float h = dot(paint, vec3(0.333));
		float hx = dot(painted(xz + vec2(step_, 0.0), dx, dz), vec3(0.333));
		float hz = dot(painted(xz + vec2(0.0, step_), dx, dz), vec3(0.333));
		n += vec3(h - hx, 0.0, h - hz) * bump * 1.5;
	}
	vec3 seen = linear(paint);
	float green = clamp(min((paint.g - paint.r) / max(paint.g, 0.01) + 0.04, (paint.g - paint.b) / max(paint.g, 0.01) - 0.1) * 12.0, 0.0, 1.0);
	// no meadow is as green as some are painted; grass.rs does the same to what stands on it
	float glaring = clamp((0.62 - seen.r / max(seen.g, 0.0001)) / 0.4, 0.0, 1.0) * 0.6 * green;
	seen = mix(seen, dot(seen, vec3(0.2126, 0.7152, 0.0722)) * vec3(0.98, 1.06, 0.42), glaring);
	// ruts and hollows stay damp, with an edge that wanders; ridges are left as they are painted
	float low = texture(hollows, xz / (grid * float(side - 1))).r - 0.502 + 0.09 * (texture(soil, xz / 23.0).b - 0.45);
	float wet = damp * smoothstep(0.015, 0.26, low) * (1.0 - 0.7 * green);
	seen *= mix(vec3(1.0), vec3(0.44, 0.42, 0.42), wet);
	// it is never one colour: wide patches that are drier or richer, and on grass where it grows thin
	float wide = texture(soil, xz / 211.0).b + texture(soil, mat2(vec2(0.6, 0.8), vec2(-0.8, 0.6)) * xz / 83.0).b - 1.0;
	seen *= 1.0 + wide * mix(0.22, 0.5, green) * min(rough, 1.0);
	seen = mix(seen, seen * vec3(1.35, 1.08, 0.62), green * clamp(wide * 1.6, 0.0, 0.7) * min(rough, 1.0));
	// far off a meadow is made of dots, not of paint
	seen *= 1.0 + green * rough * smoothstep(40.0, 140.0, off) * 0.7 * (texture(soil, xz / 27.0).a - 0.5);
	// farther still the dots run together too, so a hill gets tufts and hollows as large as can be seen from there
	float hill = green * min(rough, 1.0) * smoothstep(120.0, 320.0, off);
	if (hill > 0.0) {
		vec4 tuft = texture(soil, mat2(vec2(0.8, 0.6), vec2(-0.6, 0.8)) * xz / 90.0);
		vec4 dell = texture(soil, mat2(vec2(0.28, 0.96), vec2(-0.96, 0.28)) * xz / 370.0);
		n = normalize(n);
		n.xz += ((tuft.rg - 0.5) * 0.7 + (dell.rg - 0.5) * 0.5) * hill;
		seen *= mix(1.0, clamp(1.0 + 1.5 * (tuft.a - 0.5) + 1.0 * (dell.a - 0.5), 0.45, 1.6), hill);
		// the height in that picture lies about 0.39, and nine of ten within 0.08 of it
		float dry = ((dell.b - 0.39) * 0.65 + (tuft.b - 0.39) * 0.35) / 0.08;
		// only where the paint is plain and glaring: a maker who painted a real meadow has put its patches in
		float plain = hill * clamp(glaring * 2.0, 0.0, 1.0);
		seen *= 1.0 - 0.3 * clamp(-dry, 0.0, 1.0) * plain;
		seen = mix(seen, dot(seen, vec3(0.2126, 0.7152, 0.0722)) * vec3(1.45, 1.2, 0.5), smoothstep(-0.3, 0.8, dry) * 0.8 * plain);
		float gone = smoothstep(0.75, 1.15, dry + 1.2 * (1.0 - n.y));
		seen = mix(seen, bare * (0.5 + tuft.a), gone * 0.85 * plain * step(0.001, bare.g));
	}
	float fine = rough * (1.0 - smoothstep(45.0, 220.0, off));
	if (fine > 0.0) {
		vec4 d = dirt(xz);
		n = normalize(n);
		n.xz += d.xy * fine * mix(0.42, 0.18, green);
		seen *= mix(1.0, clamp(0.5 + d.a, 0.4, 1.4), fine * mix(0.8, 0.4, green));
		// and what wheels have thrown up and pressed down: lumps as long as a boot, that show from the saddle
		vec4 big = texture(soil, mat2(vec2(0.8, 0.6), vec2(-0.6, 0.8)) * xz / 31.0);
		n.xz += (mat2(vec2(0.8, -0.6), vec2(0.6, 0.8)) * (big.rg * 2.0 - 1.0)) * fine * mix(0.5, 0.12, green);
		seen *= mix(1.0, clamp(0.45 + 1.1 * big.a, 0.5, 1.35), fine * mix(0.55, 0.2, green));
		seen *= mix(1.0, 0.75 + 0.5 * texture(soil, xz / 53.0).b, 0.5 * rough); // drier and damper places
	}
	ALBEDO = seen;
	// dry dirt has no shine at all, and damp dirt that wheels have pressed smooth has some
	ROUGHNESS = mix(1.0, 0.62, wet);
	SPECULAR = 0.3 * wet;
	NORMAL = normalize((VIEW_MATRIX * vec4(normalize(n), 0.0)).xyz);
}
