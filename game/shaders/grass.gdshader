shader_type spatial;
render_mode cull_disabled, specular_disabled;

uniform float reach = 150.0; // feet from the eye to where the last of it stands

void vertex() {
	vec3 foot = MODEL_MATRIX[3].xyz;
	float off = distance(foot, CAMERA_POSITION_WORLD);
	float gust = sin(TIME * 1.7 + foot.x * 0.11 + foot.z * 0.07) * 0.6 + sin(TIME * 4.3 + foot.x * 0.6 - foot.z * 0.4) * 0.25;
	VERTEX.xz += vec2(0.9, 0.5) * gust * 0.12 * UV.y * UV.y;
	VERTEX *= 1.0 - smoothstep(reach - 40.0, reach, off);
	VERTEX.xz *= 1.0 + smoothstep(25.0, 90.0, off); // fewer stand there, so each is wider
}

void fragment() {
	ALBEDO = COLOR.rgb * mix(0.42, 1.55, UV.y);
	BACKLIGHT = ALBEDO * 0.5;
	if (!FRONT_FACING) { NORMAL = -NORMAL; } // lit as the ground it stands on
}
