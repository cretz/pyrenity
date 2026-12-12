// Draws the flame grid: marches each pixel's ray through the firebox, adding the glow of
// the flames it passes and dimming by smoke, stopping at whatever is solid in front.

struct DrawParams {
    box_min: vec4<f32>,
    // w = steps
    box_max: vec4<f32>,
    // x brightness, y 1 + style (0 soft, 1 lively), z frame, w fire res scale
    misc: vec4<f32>,
    // Paper lying on the fire, up to four sheets: middle and radius. The flames under it
    // are held down.
    cover: array<vec4<f32>, 4>,
    // How much of each is still whole, 0 for none.
    cover_k: vec4<f32>,
};

@group(1) @binding(0) var<uniform> dp: DrawParams;
@group(1) @binding(1) var vel_tex: texture_3d<f32>;
@group(1) @binding(2) var sca_tex: texture_3d<f32>;
@group(1) @binding(3) var samp: sampler;
@group(1) @binding(4) var depth_tex: texture_depth_2d;

struct FullOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs_full(@builtin(vertex_index) i: u32) -> FullOut {
    let x = f32((i << 1u) & 2u);
    let y = f32(i & 2u);
    var o: FullOut;
    o.pos = vec4<f32>(x * 2.0 - 1.0, 1.0 - y * 2.0, 0.0, 1.0);
    o.uv = vec2<f32>(x, y);
    return o;
}

// Flame color by intensity 0 to 1: deep red at the tips, orange, then a yellow core.
fn flame_ramp(x: f32, tint: vec2<f32>) -> vec3<f32> {
    let red = vec3<f32>(0.75, 0.08, 0.01);
    let orange = vec3<f32>(1.0, 0.36, 0.05);
    let yellow = vec3<f32>(1.0, 0.68, 0.24);
    let pale = vec3<f32>(1.0, 0.86, 0.6);
    var c = mix(red, orange, smoothstep(0.05, 0.4, x));
    c = mix(c, yellow, smoothstep(0.35, 0.8, x));
    c = mix(c, pale, smoothstep(0.85, 1.0, x));
    // Salts and sea salt tint the flames: a toward blue-green, b toward pinks and reds.
    let ta = clamp(tint.x, 0.0, 1.0);
    let tb = clamp(tint.y, 0.0, 1.0);
    let blue_green = mix(vec3<f32>(0.1, 0.8, 0.5), vec3<f32>(0.3, 0.6, 1.0), smoothstep(0.3, 0.9, x));
    c = mix(c, blue_green * (0.5 + 0.5 * x), ta);
    c = mix(c, vec3<f32>(1.0, 0.1, 0.16) * (0.5 + 0.5 * x), tb);
    // Colored flames are kept below white-hot, so the color shows.
    return c * (x * x * 2.2 + x * 0.3) * (1.0 - 0.6 * max(ta, tb));
}

fn ign(p: vec2<f32>) -> f32 {
    return fract(52.9829189 * fract(dot(p, vec2<f32>(0.06711056, 0.00583715))));
}

struct FireOut {
    @location(0) color: vec4<f32>,
};

@fragment
fn fs_fire(in: FullOut) -> FireOut {
    var out: FireOut;
    let ndc = vec2<f32>(in.uv.x * 2.0 - 1.0, 1.0 - in.uv.y * 2.0);
    let near_h = g.inv_view_proj * vec4<f32>(ndc, 1.0, 1.0);
    let far_h = g.inv_view_proj * vec4<f32>(ndc, 0.001, 1.0);
    let ro = near_h.xyz / near_h.w;
    let rd = normalize(far_h.xyz / far_h.w - ro);

    // Solid scene depth at this pixel: the ray stops there.
    let dsize = vec2<f32>(textureDimensions(depth_tex));
    let dpix = vec2<i32>(clamp(in.uv * dsize, vec2<f32>(0.0), dsize - 1.0));
    let d = textureLoad(depth_tex, dpix, 0);
    var t_scene = 1e9;
    if d > 0.0 {
        let sh = g.inv_view_proj * vec4<f32>(ndc, d, 1.0);
        t_scene = length(sh.xyz / sh.w - ro);
    }

    // Through the fire box.
    let bmin = dp.box_min.xyz;
    let bmax = dp.box_max.xyz;
    let inv = 1.0 / rd;
    let t0 = (bmin - ro) * inv;
    let t1 = (bmax - ro) * inv;
    let tmin = max(max(min(t0.x, t1.x), min(t0.y, t1.y)), min(t0.z, t1.z));
    let tmax = min(min(max(t0.x, t1.x), max(t0.y, t1.y)), max(t0.z, t1.z));
    let start = max(tmin, 0.0);
    let end = min(tmax, t_scene);
    if end <= start {
        out.color = vec4<f32>(0.0, 0.0, 0.0, 1.0);
        return out;
    }
    let steps = dp.box_max.w;
    let len = end - start;
    let dt = len / steps;
    let jitter = ign(in.pos.xy + vec2<f32>(dp.misc.z * 5.588238, dp.misc.z * 3.1));
    var light = vec3<f32>(0.0);
    var trans = 1.0;
    let time = g.eye.w;
    // Style: 0 soft and smooth, 1 lively, with separate licking tongues.
    let lively = clamp(dp.misc.y - 1.0, 0.0, 1.0);
    let size = bmax - bmin;
    let freq = vec3<f32>(mix(24.0, 28.0, lively), mix(9.0, 5.5, lively), mix(24.0, 28.0, lively));
    let rise = time * mix(1.7, 2.3, lively);
    for (var i = 0; i < 96; i++) {
        if f32(i) >= steps || trans < 0.02 {
            break;
        }
        let t = start + (f32(i) + jitter) * dt;
        let p = ro + rd * t;
        let uvw = (p - bmin) / size;
        let s = textureSampleLevel(sca_tex, samp, uvw, 0.0);
        // Flames right at the eye fade away, so a view in close is not a wall of glow.
        let near = max(dp.box_min.w, 0.22);
        // Over paper still whole, little flame comes through.
        var held = 1.0;
        for (var i = 0; i < 4; i++) {
            let k = dp.cover_k[i];
            if k > 0.0 {
                let cv = dp.cover[i];
                let over = (1.0 - smoothstep(cv.w * 0.55, cv.w * 1.05, length(p.xz - cv.xz)))
                    * smoothstep(cv.y - 0.015, cv.y + 0.01, p.y);
                held *= 1.0 - 0.9 * k * over;
            }
        }
        let f = s.x * smoothstep(near * 0.15, near, t) * held;
        if f > 0.004 || s.y > 0.004 {
            // Fine flicker on top of the grid's flow: rising, swirling noise stretched up
            // breaks the flame into tongues with dark gaps between.
            let q = p * freq - vec3<f32>(0.0, rise * freq.y, 0.0);
            let warp = vec3<f32>(noise3(q * 0.5 + vec3<f32>(7.1, 0.0, 1.3)), 0.0, noise3(q * 0.5 + vec3<f32>(3.3, 5.0, 0.0))) - 0.5;
            let n1 = noise3(q + warp * mix(2.5, 3.5, lively));
            let n2 = noise3(p * vec3<f32>(64.0, 26.0, 64.0) - vec3<f32>(0.0, rise * 26.0, 0.0));
            let n = n1 * 0.72 + n2 * 0.28;
            // Thick flame at the base stays whole; thinner flame splits into tongues,
            // sharply edged when lively.
            let tongue = smoothstep(mix(0.3, 0.5, lively), mix(0.68, 0.6, lively), n);
            let whole = smoothstep(mix(1.5, 10.0, lively), mix(4.0, 26.0, lively), f);
            let mask = mix(tongue, 0.6 + 0.4 * tongue, whole);
            let shaped = max(f * mask * mix(1.6, 2.0, lively) - 0.04, 0.0);
            let fe = 1.0 - exp(-shaped * 2.2 * dp.misc.x);
            let e = flame_ramp(fe, s.zw);
            light += e * trans * dt * 11.0;
            let smoke = s.y * 6.0 + fe * 0.4;
            trans *= exp(-smoke * dt * 10.0);
        }
    }
    out.color = vec4<f32>(light, trans);
    return out;
}

// Puts the half-size fire picture over the scene.
@group(2) @binding(0) var fire_tex: texture_2d<f32>;

@fragment
fn fs_composite(in: FullOut) -> @location(0) vec4<f32> {
    let c = textureSampleLevel(fire_tex, samp, in.uv, 0.0);
    return c;
}
