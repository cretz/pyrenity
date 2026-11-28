// Sparks and embers: tiny glowing bits carried up by the flames, cooling as they go.

struct Spark {
    // xyz position, w life left (seconds)
    pos: vec4<f32>,
    // xyz velocity, w temperature (C)
    vel: vec4<f32>,
};

struct SparkParams {
    box_min: vec4<f32>,
    // w = dt
    box_max: vec4<f32>,
    // x count
    misc: vec4<f32>,
};

@group(1) @binding(0) var<uniform> sp: SparkParams;
@group(1) @binding(1) var<storage, read_write> sparks: array<Spark>;
@group(1) @binding(2) var vel_tex: texture_3d<f32>;
@group(1) @binding(3) var samp: sampler;

@compute @workgroup_size(64)
fn update(@builtin(global_invocation_id) id: vec3<u32>) {
    let i = id.x;
    if i >= u32(sp.misc.x) {
        return;
    }
    var s = sparks[i];
    if s.pos.w <= 0.0 {
        return;
    }
    let dt = sp.box_max.w;
    let uvw = (s.pos.xyz - sp.box_min.xyz) / (sp.box_max.xyz - sp.box_min.xyz);
    var flow = vec3<f32>(0.0);
    if all(uvw > vec3<f32>(0.0)) && all(uvw < vec3<f32>(1.0)) {
        flow = textureSampleLevel(vel_tex, samp, uvw, 0.0).xyz;
    }
    let seed = f32(i) * 0.731;
    let wob = vec3<f32>(
        noise3(s.pos.xyz * 14.0 + vec3<f32>(seed, g.eye.w * 2.0, 0.0)) - 0.5,
        0.0,
        noise3(s.pos.xyz * 14.0 + vec3<f32>(0.0, g.eye.w * 2.0, seed)) - 0.5,
    );
    // Hot sparks are light and ride the flow; cooler ones start to fall.
    let lift = clamp((s.vel.w - 300.0) / 600.0, 0.0, 1.0);
    var v = s.vel.xyz;
    v += (flow + vec3<f32>(0.0, 0.35 * lift, 0.0) - v) * (1.0 - exp(-dt * 4.0));
    v += wob * 2.5 * dt;
    v.y -= 1.2 * (1.0 - lift) * dt;
    var p = s.pos.xyz + v * dt;
    // Bounce off the hearth and the firebox floor.
    if p.y < 0.002 && p.z > -0.46 {
        p.y = 0.002;
        v = vec3<f32>(v.x * 0.3, abs(v.y) * 0.15, v.z * 0.3);
    }
    if p.y < -0.118 {
        p.y = -0.118;
        v = vec3<f32>(v.x * 0.2, 0.0, v.z * 0.2);
    }
    s.pos = vec4<f32>(p, s.pos.w - dt);
    // Cooling: fast in the air, slow once landed.
    // Salt sparks (4000 and up) carry their hue there: they fade by lifetime instead.
    let rate = select(select(0.6, 0.25, length(v) < 0.05), 0.0, s.vel.w >= 4000.0);
    s.vel = vec4<f32>(v, s.vel.w - s.vel.w * rate * dt);
    if s.vel.w < 380.0 || p.y > 1.4 {
        s.pos.w = 0.0;
    }
    sparks[i] = s;
}

