// Draws sparks as tiny glowing streaks along their motion.

struct Spark {
    // xyz position, w life left (seconds)
    pos: vec4<f32>,
    // xyz velocity, w temperature (C)
    vel: vec4<f32>,
};

struct SparkOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) color: vec3<f32>,
    @location(1) uv: vec2<f32>,
};

@group(1) @binding(0) var<storage, read> sparks_ro: array<Spark>;

@vertex
fn vs_spark(@builtin(vertex_index) vi: u32, @builtin(instance_index) ii: u32) -> SparkOut {
    var o: SparkOut;
    let s = sparks_ro[ii];
    if s.pos.w <= 0.0 {
        o.clip = vec4<f32>(2.0, 2.0, 2.0, 1.0);
        return o;
    }
    let corner = array<vec2<f32>, 6>(
        vec2<f32>(-1.0, -1.0), vec2<f32>(1.0, -1.0), vec2<f32>(1.0, 1.0),
        vec2<f32>(-1.0, -1.0), vec2<f32>(1.0, 1.0), vec2<f32>(-1.0, 1.0),
    )[vi];
    let c0 = g.view_proj * vec4<f32>(s.pos.xyz, 1.0);
    let c1 = g.view_proj * vec4<f32>(s.pos.xyz - s.vel.xyz * 0.022, 1.0);
    let a = c0.xy / c0.w;
    let b = c1.xy / c1.w;
    var dir = a - b;
    let aspect = g.screen.x / g.screen.y;
    dir.x *= aspect;
    let len = length(dir);
    var along = vec2<f32>(1.0, 0.0);
    if len > 1e-5 {
        along = dir / len;
    }
    let side = vec2<f32>(-along.y, along.x);
    let size = 0.0026 / c0.w * 2.0;
    let stretch = max(len * 0.5, size);
    var off = along * corner.x * stretch + side * corner.y * size;
    off.x /= aspect;
    let mid = (a + b) * 0.5;
    o.clip = vec4<f32>((mid + off) * c0.w, c0.z, c0.w);
    let fade = clamp(s.pos.w * 2.0, 0.0, 1.0);
    // 4000 and over: a colored spark (salt), its hue in the thousands.
    if s.vel.w >= 4000.0 {
        let h = fract((s.vel.w - 4000.0) / 1000.0) * 6.0;
        let hue = clamp(vec3<f32>(abs(h - 3.0) - 1.0, 2.0 - abs(h - 2.0), 2.0 - abs(h - 4.0)), vec3<f32>(0.0), vec3<f32>(1.0));
        o.color = mix(vec3<f32>(1.0), hue, 0.85) * 3.0 * fade;
    } else {
        o.color = glow_color(s.vel.w + 120.0) * 2.2 * fade;
    }
    o.uv = corner;
    return o;
}

@fragment
fn fs_spark(in: SparkOut) -> @location(0) vec4<f32> {
    let r = length(in.uv);
    let a = 1.0 - smoothstep(0.2, 1.0, r);
    return vec4<f32>(in.color * a, 0.0);
}
