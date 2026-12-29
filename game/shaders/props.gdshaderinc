uniform sampler2D picture : filter_linear_mipmap_anisotropic, repeat_enable;
uniform bool turns = false; // to the camera, as a flat picture of a tree does
instance uniform vec4 tint = vec4(1.0);
uniform float leaves = 0.0; // how much sun comes through
uniform float lift = 1.0; // for trees painted too dark
uniform bool lively = false; // somebody who watches, and does not stand still
uniform bool sways = false; // in the wind, as trees and bushes do

global uniform float clear_to; // feet before the camera as far as you, or 0 when it looks through your eyes

varying vec3 green; // no two trees have quite the same green

// What stands between the camera and you is left out, grain by grain where that begins.
bool between(vec2 px, vec3 at) {
	float off = length(at.xy) / 3.2;
	float gone = (1.0 - smoothstep(0.88, 1.0, off)) * (1.0 - smoothstep(clear_to * 0.88, clear_to, -at.z));
	return gone > 0.001 + 0.998 * fract(52.9829189 * fract(dot(px, vec2(0.06711056, 0.00583715))));
}

void vertex() {
	green = vec3(1.0);
	if (sways) {
		vec3 foot = MODEL_MATRIX[3].xyz;
		vec2 any = fract(sin(vec2(dot(foot.xz, vec2(12.99, 78.23)), dot(foot.xz, vec2(39.35, 11.13)))) * 4375.5) - 0.5;
		green = vec3(1.0 + any.x * 0.34, 1.0, 1.0 - any.x * 0.25) * (1.0 + any.y * 0.3);
		vec3 w = (MODEL_MATRIX * vec4(VERTEX, 1.0)).xyz;
		float high = max(w.y - foot.y, 0.0);
		// all of it leans with the gusts, and every twig has its own small way
		float gust = 0.35 + sin(TIME * 1.1 - foot.x * 0.030 - foot.z * 0.022) * 0.6 + sin(TIME * 2.6 + foot.x * 0.11) * 0.22;
		float twig = min(high * 0.2, 1.0) * 0.05;
		w.xz += vec2(0.86, 0.5) * gust * 0.0005 * high * high / (1.0 + 0.02 * high);
		w += vec3(sin(TIME * 4.1 + w.x * 1.7 + w.y * 2.3), 0.5 * sin(TIME * 5.3 + w.z * 2.1), sin(TIME * 4.7 + w.z * 1.9 + w.y * 1.3)) * twig;
		VERTEX = (inverse(MODEL_MATRIX) * vec4(w, 1.0)).xyz;
	}
	if (turns) {
		vec3 back = normalize(vec3(INV_VIEW_MATRIX[2].x, 0.0, INV_VIEW_MATRIX[2].z) + vec3(0.0, 0.0, 0.0001));
		vec3 across = cross(vec3(0.0, 1.0, 0.0), back);
		vec3 q = vec3(VERTEX.x * length(MODEL_MATRIX[0].xyz), VERTEX.y * length(MODEL_MATRIX[1].xyz), 0.0);
		if (lively) {
			// from foot to foot, and now and then a hop, everybody in their own time
			vec2 own = fract(sin(vec2(dot(MODEL_MATRIX[3].xz, vec2(12.99, 78.23)), dot(MODEL_MATRIX[3].xz, vec2(39.35, 11.13)))) * 4375.5);
			q.x += q.y * 0.022 * sin(TIME * (1.1 + own.x) + own.y * 6.3);
			float now = smoothstep(0.72, 0.8, sin(TIME * (0.35 + 0.25 * own.y) + own.x * 6.3 + MODEL_MATRIX[3].x * 0.05));
			q.y += now * 0.55 * abs(sin(TIME * (5.5 + own.x) + own.y * 6.3));
		}
		VERTEX = (inverse(MODEL_MATRIX) * vec4(MODEL_MATRIX[3].xyz + across * q.x + vec3(0.0, q.y, 0.0), 1.0)).xyz;
		NORMAL = normalize(inverse(mat3(MODEL_MATRIX)) * vec3(0.0, 1.0, 0.0));
	}
}

// Leaves have the light of a whole crown, brighter on top and darker underneath. All else is lit as its model says.
vec3 lit(vec3 c, float up) {
	c *= lift;
	return sways ? c * green * vec3(1.1, 1.04, 0.78) * (0.86 + 0.26 * up) : c; // the blue of the sky is on them anyway
}

// A crown is made of flat cards. One seen from its edge is only a line, so it goes before it gets there.
float edge(vec3 at) {
	if (!sways) { return 1.0; }
	vec3 flat_way = normalize(cross(dFdx(at), dFdy(at)));
	return smoothstep(0.1, 0.34, abs(dot(flat_way, normalize(at))));
}
