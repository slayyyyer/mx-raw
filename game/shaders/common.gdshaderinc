// Pictures are kept as the simulator has them: colours as stored, times how solid they are.
vec3 linear(vec3 c) {
	return mix(c / 12.92, pow((c + 0.055) / 1.055, vec3(2.4)), step(vec3(0.04045), c));
}

vec3 plain(vec4 c) {
	return linear(clamp(c.rgb / max(c.a, 0.004), vec3(0.0), vec3(1.0)));
}
