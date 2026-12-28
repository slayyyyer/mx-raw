// What moves: bikes and riders, the starting gate, thrown dirt, and the shadow of a bike.
struct Scene {
    view: mat4x4f,
    eye: vec4f,
    sun: vec4f,
    shade: vec4f,
    geo: vec4f,
    layers: array<vec4f, 3>,
    ahead: vec4f,
    right: vec4f,
    up: vec4f,
    way: vec4f,                 // to the sun
    onto: mat4x4f,              // from the world to the picture of the shadow; the third is how far toward the sun
    fog: vec4f,                 // its colour, and how much of what is seen each foot of it takes
};
@group(0) @binding(0) var<uniform> s: Scene;
@group(0) @binding(11) var shadow: texture_2d<f32>;
@group(1) @binding(0) var picture: texture_2d<f32>;
@group(1) @binding(1) var how: sampler;

struct Part {
    @builtin(position) at: vec4f,
    @location(0) uv: vec2f,
    @location(1) out: vec3f,
    @location(2) seen: vec3f,   // from there to the eye
    @location(3) look: vec4f,   // how sharp its shine is, how strong, and how solid it is
    @location(4) place: vec3f,
};

fn placed(p: vec3f, a: vec4f, b: vec4f, c: vec4f) -> vec3f {
    let q = vec4f(p, 1.0);
    return vec3f(dot(a, q), dot(b, q), dot(c, q));
}

@vertex fn part_v(@location(0) p: vec3f, @location(1) out: vec3f, @location(2) uv: vec2f,
                  @location(3) a: vec4f, @location(4) b: vec4f, @location(5) c: vec4f, @location(6) look: vec4f) -> Part {
    let w = placed(p, a, b, c);
    let o = vec3f(dot(a.xyz, out), dot(b.xyz, out), dot(c.xyz, out));
    return Part(s.view * vec4f(w, 1.0), uv, o, s.eye.xyz - w, look, w);
}

// How near to the sun the bike comes at one place of the shadow's picture. Nothing is at its edge.
fn nearest(uv: vec2f) -> f32 {
    let size = vec2f(textureDimensions(shadow));
    return textureLoad(shadow, vec2i(clamp(uv * size, vec2f(0.0), size - 1.0)), 0).r;
}

// How much of the sun the bike keeps from a place: what is further from the sun than it lies in its shadow, with a
// softer edge the further that is.
fn covered(p: vec3f, near: f32) -> f32 {
    let q = s.onto * vec4f(p, 1.0);
    if (s.sun.w == 0.0 || any(q.xy < vec2f(0.0)) || any(q.xy > vec2f(1.0)) || q.z < -90.0) { return 0.0; }
    var far = 0.0;
    var hits = 0.0;
    for (var i = 0; i < 8; i++) {
        let a = f32(i) * 2.39996;
        let d = nearest(q.xy + vec2f(cos(a), sin(a)) * 0.02 * sqrt((f32(i) + 0.5) / 8.0)) - q.z;
        if (d > near) { far += d; hits += 1.0; }
    }
    let wide = 0.0022 + 0.0016 * far / max(hits, 1.0);
    var sum = 0.0;
    for (var i = 0; i < 28; i++) {
        let a = f32(i) * 2.39996;
        sum += smoothstep(near, near * 2.0, nearest(q.xy + vec2f(cos(a), sin(a)) * wide * sqrt((f32(i) + 0.5) / 28.0)) - q.z);
    }
    return sum / 28.0 * smoothstep(-90.0, -60.0, q.z);
}

@fragment fn part_f(p: Part, @builtin(front_facing) front: bool) -> @location(0) vec4f {
    let c = textureSample(picture, how, p.uv);
    if (c.a < 0.02 || !front && p.look.z < 0.99) { discard; } // a ghost would show its inside
    if (p.look.w > 0.5 && any(abs(p.uv - 0.5) > vec2f(0.5))) { discard; }
    let o = normalize(p.out) * select(-1.0, 1.0, front);
    let lit = max(dot(o, s.way.xyz), 0.0) * (1.0 - covered(p.place + o * 0.09, 0.08));
    // a little of the sky's light from above, so that what the sun misses still has a shape
    var light = s.shade.rgb * (0.85 + 0.15 * o.y) + s.sun.rgb * lit;
    let glint = pow(max(dot(o, normalize(s.way.xyz + normalize(p.seen))), 0.0), max(p.look.x, 1.0)) * p.look.y * step(0.0001, lit);
    let rgb = min(c.rgb * light + s.sun.rgb * glint * 0.35 * c.a, vec3f(c.a));
    return vec4f(mix(s.fog.rgb * c.a, rgb, exp(-s.fog.a * length(p.seen))), c.a) * p.look.z;
}

struct Cast {
    @builtin(position) at: vec4f,
    @location(0) near: f32,     // how far toward the sun
};

@vertex fn cast_v(@location(0) p: vec3f, @location(1) out: vec3f, @location(2) uv: vec2f,
                  @location(3) a: vec4f, @location(4) b: vec4f, @location(5) c: vec4f, @location(6) look: vec4f) -> Cast {
    let q = s.onto * vec4f(placed(p, a, b, c), 1.0);
    return Cast(vec4f(q.x * 2.0 - 1.0, 1.0 - q.y * 2.0, 0.5, 1.0), q.z);
}

@fragment fn cast_f(c: Cast) -> @location(0) vec4f {
    return vec4f(c.near);
}

struct Speck {
    @builtin(position) at: vec4f,
    @location(0) uv: vec2f,
    @location(1) colour: vec4f,
    @location(2) clear: f32,    // how much of it the fog leaves
};

@vertex fn speck_v(@builtin(vertex_index) k: u32, @location(0) at: vec3f, @location(1) size: f32, @location(2) colour: vec4f, @location(3) turn: f32) -> Speck {
    let uv = vec2f(f32(k & 1u), f32(k >> 1u));
    let q = (uv - 0.5) * size;
    let c = cos(turn);
    let n = sin(turn);
    let w = at + normalize(s.right.xyz) * (q.x * c + q.y * n) + normalize(s.up.xyz) * (q.y * c - q.x * n);
    return Speck(s.view * vec4f(w, 1.0), uv, colour, exp(-s.fog.a * distance(w, s.eye.xyz)));
}

@fragment fn speck_f(p: Speck) -> @location(0) vec4f {
    let c = textureSample(picture, how, p.uv);
    let light = s.shade.rgb + s.sun.rgb * 0.6;
    let a = c.a * p.colour.a;
    return vec4f(mix(s.fog.rgb * c.a, min(c.rgb * p.colour.rgb * light, vec3f(c.a)), p.clear) * p.colour.a, a);
}

// Light on the lens adds to what is seen.
@fragment fn glare_f(p: Speck) -> @location(0) vec4f {
    return vec4f(textureSample(picture, how, p.uv).rgb * p.colour.rgb, 0.0);
}
