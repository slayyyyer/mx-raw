// How high the ground is, as it is now: ruts are dug into it while you ride.
uniform sampler2DArray heights : filter_nearest, repeat_disable; // tiles of 128 steps, one more all round
uniform float grid = 0.35; // feet between heights
uniform int side = 2049;   // of them

float height(ivec2 c) {
	c = clamp(c, ivec2(0), ivec2(side - 1));
	int across = (side - 1) / 128;
	ivec2 t = min(c / 128, ivec2(across - 1));
	return texelFetch(heights, ivec3(c - t * 128 + 1, t.y * across + t.x), 0).r;
}

vec3 slope(ivec2 c) {
	return vec3(height(c - ivec2(1, 0)) - height(c + ivec2(1, 0)), 2.0 * grid, height(c - ivec2(0, 1)) - height(c + ivec2(0, 1)));
}
