// Real flames: each burning spot sends up a tongue of flame, a pointed, rippling shape
// licking upward, drawn as a little upright card that turns to face the eye. Many
// together make a fire with distinct flames and crisp edges.

struct Emitter {
    // xyz position, w radius.
    pos: vec4<f32>,
    // flame rate, smoke rate, tint a, tint b.
    val: vec4<f32>,
};

@group(1) @binding(0) var<storage, read> emitters_ro: array<Emitter>;

struct TongueOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) @interpolate(flat) seed: f32,
    @location(2) @interpolate(flat) strength: f32,
    @location(3) @interpolate(flat) tint: vec2<f32>,
};

fn h11(x: f32) -> f32 {
    return fract(sin(x * 127.1) * 43758.5453);
}

@vertex
fn vs_tongue(@builtin(vertex_index) vi: u32, @builtin(instance_index) ii: u32) -> TongueOut {
    var o: TongueOut;
    let e = emitters_ro[ii / 2u];
    let sub = f32(ii % 2u);
    let w = e.val.x;
    let seed = h11(f32(ii) * 1.37 + e.pos.x * 31.0 + e.pos.z * 17.0);
    let corner = array<vec2<f32>, 6>(
        vec2<f32>(-1.0, 0.0), vec2<f32>(1.0, 0.0), vec2<f32>(1.0, 1.0),
        vec2<f32>(-1.0, 0.0), vec2<f32>(1.0, 1.0), vec2<f32>(-1.0, 1.0),
    )[vi];
    let t = g.eye.w;
    // Height from the heat of the clump (flame height grows with power), flickering;
    // the second tongue a little smaller, out of step.
    let kw = w / 1000.0;
    let flick = 0.72 + 0.2 * sin(t * (4.0 + 3.0 * seed) + seed * 40.0) + 0.1 * sin(t * 11.0 + seed * 9.0);
    let tall = 0.55 + 0.9 * h11(e.pos.x * 91.0 + e.pos.z * 37.0 + sub);
    let height = clamp(0.3 * pow(kw, 0.4), 0.04, 0.6) * flick * tall * (1.0 - 0.3 * sub);
    let half_w = clamp(0.016 + 0.03 * pow(kw, 0.3), 0.014, 0.06) * (1.0 - 0.25 * sub);
    // Turned to the eye about the upright, swaying as it rises.
    let base0 = e.pos.xyz - vec3<f32>(0.0, 0.015, 0.0);
    let to_eye = g.eye.xyz - base0;
    let side = normalize(vec3<f32>(to_eye.z, 0.0, -to_eye.x));
    let base = base0 + side * (sub - 0.5) * half_w * 1.2;
    let sway = (sin(t * 2.1 + seed * 20.0) * 0.6 + sin(t * 3.7 + seed * 7.0) * 0.4) * 0.03 * corner.y * corner.y;
    let p = base + side * (corner.x * half_w + sway) + vec3<f32>(0.0, corner.y * height, 0.0);
    o.clip = g.view_proj * vec4<f32>(p, 1.0);
    o.uv = corner;
    o.seed = seed;
    o.strength = clamp(kw * 1.5, 0.3, 1.0);
    o.tint = e.val.zw;
    return o;
}

@fragment
fn fs_tongue(in: TongueOut) -> @location(0) vec4<f32> {
    let t = g.eye.w;
    let y = in.uv.y;
    // A teardrop: widest low down, narrowing to a point, its edges licked by rising
    // ripples.
    var width = pow(1.0 - y, 0.75) * smoothstep(0.0, 0.12, y + 0.04);
    let rip = noise2(vec2<f32>(in.uv.x * 2.0 + in.seed * 13.0, y * 5.0 - t * 4.5 + in.seed * 7.0));
    let rip2 = noise2(vec2<f32>(in.uv.x * 5.0 - in.seed * 3.0, y * 11.0 - t * 7.0));
    width *= 0.7 + 0.45 * rip + 0.15 * rip2;
    let bend = (rip - 0.5) * 0.5 * y;
    let x = (in.uv.x - bend) / max(width, 0.001);
    if abs(x) > 1.0 {
        discard;
    }
    // Crisp edge, bright core, cooling toward the tip.
    let edge = 1.0 - smoothstep(0.75, 1.0, abs(x));
    let core = 1.0 - smoothstep(0.0, 0.6, abs(x));
    let heat = clamp((1.0 - y * 0.85) * (0.55 + 0.45 * core), 0.0, 1.0);
    var col = mix(vec3<f32>(0.9, 0.16, 0.02), vec3<f32>(1.0, 0.48, 0.08), smoothstep(0.15, 0.5, heat));
    col = mix(col, vec3<f32>(1.0, 0.78, 0.36), smoothstep(0.55, 0.95, heat));
    // A touch of blue right at the root.
    col = mix(col, vec3<f32>(0.25, 0.35, 1.0), (1.0 - smoothstep(0.0, 0.08, y)) * core * 0.6);
    // Salts color it.
    let ta = clamp(in.tint.x, 0.0, 1.0);
    let tb = clamp(in.tint.y, 0.0, 1.0);
    col = mix(col, mix(vec3<f32>(0.1, 0.95, 0.55), vec3<f32>(0.3, 0.75, 1.0), heat), ta);
    col = mix(col, vec3<f32>(1.0, 0.12, 0.25), tb);
    // Colored flames stay colored: less of the white-hot core.
    let bright = (0.6 + 1.6 * heat * heat) * in.strength * edge * (1.0 - 0.6 * min(ta + tb, 1.0));
    return vec4<f32>(col * bright * 0.32, 0.0);
}
