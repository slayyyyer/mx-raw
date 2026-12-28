shader_type spatial;
render_mode cull_disabled, depth_draw_never, specular_disabled;
#include "common.gdshaderinc"

uniform sampler2D picture : filter_linear_mipmap, repeat_disable;
global uniform vec3 mud_colour; // of the ground it comes from
uniform sampler2D deep : hint_depth_texture, filter_nearest, repeat_disable;

void fragment() {
	vec4 c = texture(picture, UV);
	vec4 p = INV_PROJECTION_MATRIX * vec4(SCREEN_UV * 2.0 - 1.0, texture(deep, SCREEN_UV).r, 1.0);
	float behind = VERTEX.z - p.z / p.w; // it fades out where it meets something
	NORMAL = normalize((VIEW_MATRIX * vec4(0.0, 1.0, 0.0, 0.0)).xyz); // lit as the ground it comes from
	vec3 seen = plain(c) * linear(COLOR.rgb);
	// as light or dark as the track has it, but in the colour of the ground there
	vec3 by = vec3(0.2126, 0.7152, 0.0722);
	float light = dot(seen, by);
	ALBEDO = mix(mix(vec3(light), seen, 0.75), mud_colour * clamp(light / max(dot(mud_colour, by), 0.01), 0.45, 1.25), 0.8);
	ALPHA = c.a * COLOR.a * smoothstep(0.0, 0.25, behind);
}
