shader_type spatial;
render_mode cull_disabled, specular_disabled;
#include "common.gdshaderinc"

uniform sampler2D picture : filter_linear_mipmap_anisotropic, repeat_enable;
uniform bool turns = false; // to the camera, as a flat picture of a tree does
instance uniform vec4 tint = vec4(1.0);
uniform float leaves = 0.0; // how much sun comes through

void vertex() {
	if (turns) {
		vec3 back = normalize(vec3(INV_VIEW_MATRIX[2].x, 0.0, INV_VIEW_MATRIX[2].z) + vec3(0.0, 0.0, 0.0001));
		vec3 across = cross(vec3(0.0, 1.0, 0.0), back);
		vec3 q = vec3(VERTEX.x * length(MODEL_MATRIX[0].xyz), VERTEX.y * length(MODEL_MATRIX[1].xyz), 0.0);
		VERTEX = (inverse(MODEL_MATRIX) * vec4(MODEL_MATRIX[3].xyz + across * q.x + vec3(0.0, q.y, 0.0), 1.0)).xyz;
		NORMAL = normalize(inverse(mat3(MODEL_MATRIX)) * vec3(0.0, 1.0, 0.0));
	}
}

void fragment() {
	vec4 c = texture(picture, UV);
	ALBEDO = plain(c) * linear(tint.rgb);
	ALPHA = c.a;
	ALPHA_SCISSOR_THRESHOLD = 0.5;
	ALPHA_ANTIALIASING_EDGE = 0.3;
	ALPHA_TEXTURE_COORDINATE = UV * vec2(textureSize(picture, 0));
	BACKLIGHT = ALBEDO * leaves;
	if (!FRONT_FACING) { NORMAL = -NORMAL; } // both faces are lit as the model says
}
