// Pictures are kept as the simulator has them: colours as stored, times how solid they are.
vec3 linear(vec3 c) {
	return mix(c / 12.92, pow((c + 0.055) / 1.055, vec3(2.4)), step(vec3(0.04045), c));
}

vec3 plain(vec4 c) {
	return linear(clamp(c.rgb / max(c.a, 0.004), vec3(0.0), vec3(1.0)));
}

// The shade beside a bike: the sky lights it from above and the ground from below. `way` is where a surface faces.
vec4 around(vec3 over_it, vec3 under_it, vec3 way) {
	float up = way.y * 0.5 + 0.5;
	return vec4(mix(under_it, over_it, up * up * (3.0 - 2.0 * up)), 1.0);
}
