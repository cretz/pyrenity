// Logs: shaped from the same outline numbers as the sim, burned back by its burn state,
// and painted bark, wood, char, glowing cracks and ash.

struct LogInst {
    @location(1) m0: vec4<f32>,
    @location(2) m1: vec4<f32>,
    @location(3) m2: vec4<f32>,
    @location(4) m3: vec4<f32>,
    // shape, radius, length, taper
    @location(5) dims: vec4<f32>,
    @location(6) lumps: vec4<f32>,
    // bend, wood, tile x, tile y
    @location(7) misc: vec4<f32>,
    // nu, nv, seed, highlight
    @location(8) grid: vec4<f32>,
};

@group(1) @binding(0) var burn_a: texture_2d<f32>;
@group(1) @binding(1) var burn_b: texture_2d<f32>;
@group(1) @binding(2) var burn_samp: sampler;

const TILE: f32 = 26.0;
const TAU: f32 = 6.2831853;

struct Outline {
    p: vec2<f32>,
    n: vec2<f32>,
    bark: f32,
};

fn arc_of(shape: u32) -> f32 {
    if shape == 0u {
        return TAU;
    }
    if shape == 1u {
        return PI;
    }
    return PI * 0.5;
}

fn bark_share(shape: u32) -> f32 {
    let arc = arc_of(shape);
    if shape == 0u {
        return 1.0;
    }
    return arc / (arc + 2.0);
}

fn radius_at(l: vec4<f32>, a: f32) -> f32 {
    return 1.0 + l.x * cos(2.0 * a + l.y) + l.z * cos(3.0 * a + l.w);
}

fn outline(shape: u32, l: vec4<f32>, u_in: f32) -> Outline {
    var o: Outline;
    let u = fract(u_in);
    let arc = arc_of(shape);
    let share = bark_share(shape);
    if shape == 0u || u < share {
        let a = u / share * arc;
        let r = radius_at(l, a);
        let dr = -2.0 * l.x * sin(2.0 * a + l.y) - 3.0 * l.z * sin(3.0 * a + l.w);
        let cs = vec2<f32>(cos(a), sin(a));
        o.p = cs * r;
        let t = vec2<f32>(-cs.y, cs.x) * r + cs * dr;
        o.n = normalize(vec2<f32>(t.y, -t.x));
        o.bark = 1.0;
        return o;
    }
    let f = (u - share) / (1.0 - share);
    let pe = vec2<f32>(cos(arc), sin(arc)) * radius_at(l, arc);
    let ps = vec2<f32>(1.0, 0.0) * radius_at(l, 0.0);
    o.bark = 0.0;
    if shape == 1u {
        o.p = mix(pe, ps, f);
        o.n = vec2<f32>(0.0, -1.0);
    } else if f < 0.5 {
        o.p = mix(pe, vec2<f32>(0.0), f * 2.0);
        o.n = vec2<f32>(-1.0, 0.0);
    } else {
        o.p = mix(vec2<f32>(0.0), ps, (f - 0.5) * 2.0);
        o.n = vec2<f32>(0.0, -1.0);
    }
    return o;
}

fn depth_capacity(shape: u32, r: f32) -> f32 {
    if shape == 0u {
        return r;
    }
    if shape == 1u {
        return r * 0.55;
    }
    return r * 0.45;
}

// Burn state at (u, v): a = (temp/1200, char/0.004, lost/capacity, flame),
// b = (bark, ash, water share, glow).
fn burn_uv(inst: LogInst, u: f32, v: f32) -> vec2<f32> {
    let nu = inst.grid.x;
    let nv = inst.grid.y;
    let tile = inst.misc.zw;
    let texel = tile * TILE + vec2<f32>(1.0) + vec2<f32>(fract(u) * nu, clamp(v, 0.0, 1.0) * nv);
    return texel / vec2<f32>(textureDimensions(burn_a));
}

fn burn_a_at(inst: LogInst, u: f32, v: f32) -> vec4<f32> {
    return textureSampleLevel(burn_a, burn_samp, burn_uv(inst, u, v), 0.0);
}

fn burn_b_at(inst: LogInst, u: f32, v: f32) -> vec4<f32> {
    return textureSampleLevel(burn_b, burn_samp, burn_uv(inst, u, v), 0.0);
}

// The section's middle, for capping the ends.
fn section_center(shape: u32) -> vec2<f32> {
    if shape == 0u {
        return vec2<f32>(0.0);
    }
    if shape == 1u {
        return vec2<f32>(0.0, 0.38);
    }
    return vec2<f32>(0.38, 0.38);
}

// Local position of the burned surface at (u, v).
fn side_point(inst: LogInst, u: f32, v: f32) -> vec3<f32> {
    let shape = u32(inst.dims.x + 0.5);
    let o = outline(shape, inst.lumps, u);
    let r = inst.dims.y * (1.0 + inst.dims.w * (v - 0.5));
    let x = (v - 0.5) * inst.dims.z;
    let vv = 2.0 * v - 1.0;
    let bow = inst.misc.x * inst.dims.y * (1.0 - vv * vv);
    let lost = burn_a_at(inst, u, v).z * depth_capacity(shape, inst.dims.y);
    let p2 = o.p * r - o.n * lost;
    return vec3<f32>(x, p2.x, p2.y + bow);
}

// Local position on an end cap: `rr` 0 at the middle to 1 at the rim.
fn cap_point(inst: LogInst, u: f32, rr: f32, end: f32) -> vec3<f32> {
    let shape = u32(inst.dims.x + 0.5);
    let edge = side_point(inst, u, end);
    let r = inst.dims.y * (1.0 + inst.dims.w * (end - 0.5));
    let vv = 2.0 * end - 1.0;
    let bow = inst.misc.x * inst.dims.y * (1.0 - vv * vv);
    let c2 = section_center(shape) * r;
    let center = vec3<f32>(edge.x, c2.x, c2.y + bow);
    var p = mix(center, edge, rr);
    // Burned ends round off: the rim goes back more than the middle.
    let lost = burn_a_at(inst, u, end).z * depth_capacity(shape, inst.dims.y);
    let back = lost * (0.35 + 0.65 * rr * rr);
    p.x -= sign(end - 0.5) * back;
    return p;
}

struct VsOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) world: vec3<f32>,
    @location(1) normal: vec3<f32>,
    // u, v, part, rr
    @location(2) param: vec4<f32>,
    @location(3) local: vec3<f32>,
    @location(4) @interpolate(flat) dims: vec4<f32>,
    @location(5) @interpolate(flat) misc: vec4<f32>,
    @location(6) @interpolate(flat) grid: vec4<f32>,
};

@vertex
fn vs_main(@location(0) param: vec4<f32>, inst: LogInst) -> VsOut {
    let model = mat4x4<f32>(inst.m0, inst.m1, inst.m2, inst.m3);
    let u = param.x;
    let v = param.y;
    let part = param.z;
    var p: vec3<f32>;
    var n: vec3<f32>;
    if part < 0.5 {
        let du = 0.004;
        let dv = 0.01;
        p = side_point(inst, u, v);
        let pu = side_point(inst, u + du, v) - side_point(inst, u - du, v);
        let pv = side_point(inst, u, min(v + dv, 1.0)) - side_point(inst, u, max(v - dv, 0.0));
        n = normalize(cross(pu, pv));
        let o = outline(u32(inst.dims.x + 0.5), inst.lumps, u);
        if dot(n.yz, o.n) < 0.0 {
            n = -n;
        }
    } else {
        let end = select(0.0, 1.0, part > 1.5);
        let rr = param.w;
        p = cap_point(inst, u, rr, end);
        let du = 0.004;
        let dr = 0.05;
        let pu = cap_point(inst, u + du, rr, end) - cap_point(inst, u - du, rr, end);
        let pr = cap_point(inst, u, min(rr + dr, 1.0), end) - cap_point(inst, u, max(rr - dr, 0.0), end);
        n = normalize(cross(pu, pr));
        let out = vec3<f32>(sign(end - 0.5), 0.0, 0.0);
        if dot(n, out) < 0.0 {
            n = -n;
        }
        if rr < 0.02 {
            n = out;
        }
    }
    var o: VsOut;
    let world = model * vec4<f32>(p, 1.0);
    o.world = world.xyz;
    o.clip = g.view_proj * world;
    o.normal = normalize((model * vec4<f32>(n, 0.0)).xyz);
    o.param = param;
    o.local = p;
    o.dims = inst.dims;
    o.misc = inst.misc;
    o.grid = inst.grid;
    return o;
}

fn ridged(x: f32) -> f32 {
    return 1.0 - abs(2.0 * x - 1.0);
}

// Bark color and height for a wood, at (around, along) in meters.
fn bark(wood: u32, s: f32, x: f32, seed: f32) -> vec4<f32> {
    let q = vec2<f32>(s, x) + vec2<f32>(seed * 13.7, seed * 5.1);
    switch wood {
        // Oak: grey-brown with deep furrows along the trunk.
        case 0u: {
            let f = ridged(noise2(vec2<f32>(q.x * 55.0, q.y * 7.0)));
            let k = fbm2(q * vec2<f32>(80.0, 20.0));
            let h = f * 0.7 + k * 0.3;
            let c = mix(vec3<f32>(0.08, 0.065, 0.05), vec3<f32>(0.33, 0.29, 0.24), smoothstep(0.2, 0.75, h));
            return vec4<f32>(c * (0.85 + 0.3 * k), h);
        }
        // Pine: reddish plates with dark gaps.
        case 1u: {
            let vo = voronoi_edge(q * vec2<f32>(28.0, 11.0));
            let gap = 1.0 - smoothstep(0.02, 0.12, vo.x);
            let plate = mix(vec3<f32>(0.40, 0.20, 0.11), vec3<f32>(0.52, 0.30, 0.17), vo.y);
            let c = mix(plate * (0.85 + 0.3 * noise2(q * 200.0)), vec3<f32>(0.10, 0.06, 0.04), gap);
            return vec4<f32>(c, 1.0 - gap);
        }
        // Birch: white with dark dashes across it and dark patches.
        case 2u: {
            let lent = smoothstep(0.78, 0.86, noise2(vec2<f32>(q.x * 9.0, q.y * 95.0)));
            let blot = smoothstep(0.62, 0.72, fbm2(q * vec2<f32>(6.0, 5.0)));
            var c = vec3<f32>(0.84, 0.82, 0.77) * (0.9 + 0.1 * noise2(q * 120.0));
            c = mix(c, vec3<f32>(0.66, 0.60, 0.52), smoothstep(0.4, 0.9, fbm2(q * 14.0)) * 0.4);
            c = mix(c, vec3<f32>(0.07, 0.06, 0.05), max(lent, blot * 0.85));
            return vec4<f32>(c, 1.0 - lent * 0.6);
        }
        // Cedar: stringy reddish strips.
        case 3u: {
            let f = noise2(vec2<f32>(q.x * 90.0, q.y * 2.5));
            let f2 = noise2(vec2<f32>(q.x * 190.0, q.y * 4.0));
            let h = f * 0.6 + f2 * 0.4;
            let c = mix(vec3<f32>(0.20, 0.10, 0.06), vec3<f32>(0.52, 0.30, 0.20), h);
            return vec4<f32>(c, h);
        }
        // Cherry: dark glossy red-brown with pale dashes across it.
        case 4u: {
            let lent = smoothstep(0.8, 0.88, noise2(vec2<f32>(q.x * 7.0, q.y * 120.0)));
            let k = fbm2(q * vec2<f32>(20.0, 30.0));
            var c = vec3<f32>(0.24, 0.11, 0.08) * (0.8 + 0.4 * k);
            c = mix(c, vec3<f32>(0.48, 0.36, 0.28), lent);
            return vec4<f32>(c, k * 0.5 + lent * 0.5);
        }
        // Driftwood: no bark, silver weathered grain.
        default: {
            let gr = noise2(vec2<f32>(q.x * 160.0, q.y * 6.0));
            let k = fbm2(q * 9.0);
            let c = vec3<f32>(0.60, 0.58, 0.54) * (0.75 + 0.25 * gr + 0.15 * k);
            return vec4<f32>(c, gr);
        }
    }
}

// Inside wood color, with growth rings `d` meters from the pith.
fn heartwood(wood: u32, d: f32, x: f32, seed: f32) -> vec4<f32> {
    var light = vec3<f32>(0.75, 0.60, 0.42);
    var dark = vec3<f32>(0.58, 0.42, 0.26);
    var ring_w = 0.004;
    switch wood {
        case 1u: {
            light = vec3<f32>(0.86, 0.72, 0.50);
            dark = vec3<f32>(0.70, 0.50, 0.28);
            ring_w = 0.006;
        }
        case 2u: {
            light = vec3<f32>(0.88, 0.80, 0.64);
            dark = vec3<f32>(0.78, 0.66, 0.48);
            ring_w = 0.005;
        }
        case 3u: {
            light = vec3<f32>(0.78, 0.48, 0.34);
            dark = vec3<f32>(0.56, 0.28, 0.18);
            ring_w = 0.005;
        }
        case 4u: {
            light = vec3<f32>(0.78, 0.53, 0.38);
            dark = vec3<f32>(0.56, 0.32, 0.22);
            ring_w = 0.0045;
        }
        case 5u: {
            light = vec3<f32>(0.64, 0.61, 0.56);
            dark = vec3<f32>(0.46, 0.43, 0.39);
            ring_w = 0.005;
        }
        default: {}
    }
    let wob = 0.0015 * noise2(vec2<f32>(x * 9.0, d * 300.0 + seed));
    let ring = fract((d + wob) / ring_w);
    let late = smoothstep(0.55, 0.95, ring);
    let grain = noise2(vec2<f32>(d * 900.0, x * 25.0));
    let c = mix(light, dark, late * 0.8) * (0.9 + 0.15 * grain);
    return vec4<f32>(c, late);
}

@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    let shape = u32(in.dims.x + 0.5);
    let wood = u32(in.misc.y + 0.5);
    let radius = in.dims.y;
    let log_len = in.dims.z;
    let seed = fract(in.grid.z * 0.000123);
    let u = in.param.x;
    let part = in.param.z;
    var v = in.param.y;
    if part > 0.5 {
        v = select(0.0, 1.0, part > 1.5);
    }
    // Burn state, re-sampled here for detail.
    var inst: LogInst;
    inst.dims = in.dims;
    inst.misc = in.misc;
    inst.grid = in.grid;
    let ba = burn_a_at(inst, u, v);
    let bb = burn_b_at(inst, u, v);
    let temp = ba.x * 1200.0;
    let charred = clamp(ba.y, 0.0, 1.0);
    let bark_left = bb.x;
    let ash = bb.y;
    let wet = bb.z;

    let perim = radius * (arc_of(shape) + select(2.0, 0.0, shape == 0u));
    let s_m = u * perim;
    let x_m = (v - 0.5) * log_len;

    var albedo: vec3<f32>;
    var height = 0.0;
    var shine = 10.0;
    var spec = 0.04;
    let is_side = part < 0.5;
    let on_bark = is_side && (shape == 0u || u < bark_share(shape));
    if on_bark && bark_left > 0.02 {
        let b = bark(wood, s_m, x_m, seed);
        albedo = b.rgb;
        height = b.a;
        if wood == 4u {
            shine = 40.0;
            spec = 0.12;
        }
    } else {
        // Split face or end grain: rings by distance from the pith.
        let d = length(in.local.yz);
        let h = heartwood(wood, d, in.local.x, seed);
        albedo = h.rgb;
        height = h.a * 0.4;
        if !is_side {
            // End grain: checks (drying cracks) out from the middle.
            let ang = atan2(in.local.z, in.local.y);
            let check = smoothstep(0.985, 1.0, noise2(vec2<f32>(ang * 3.0 + seed * 40.0, 0.5)) * 0.5 + 0.5 * abs(sin(ang * 2.0 + seed * 9.0)));
            albedo *= 1.0 - 0.6 * check * in.param.w;
            // Bark rim on rounds.
            if shape == 0u && in.param.w > 0.93 && bark_left > 0.02 {
                albedo = bark(wood, ang * radius, 0.0, seed).rgb;
            }
        }
    }

    // Heat browns wood before it chars.
    let toast = smoothstep(140.0, 300.0, temp) * (1.0 - charred);
    albedo = mix(albedo, albedo * vec3<f32>(0.45, 0.32, 0.22), toast * 0.8);

    // Char: black, cracked into blocks.
    var cq = vec2<f32>(s_m, x_m * 0.85);
    if !is_side {
        cq = in.local.yz * 1.1;
    }
    // Char splits into blocks, longer across the grain, with uneven cracks.
    let warp = vec2<f32>(noise2(cq * 90.0), noise2(cq * 90.0 + vec2<f32>(5.2, 1.3))) - 0.5;
    let vo = voronoi_edge(cq / vec2<f32>(0.016, 0.024) + warp * 0.6 + vec2<f32>(seed * 31.0));
    let char_k = smoothstep(0.03, 0.25, charred + (1.0 - bark_left) * 0.15 * select(1.0, 0.0, wood == 5u));
    let crack_w = 0.02 + 0.07 * charred;
    let broken = smoothstep(0.25, 0.55, noise2(cq * 140.0 + vec2<f32>(seed * 7.0)));
    let crack = (1.0 - smoothstep(0.0, crack_w, vo.x)) * char_k * broken;
    let block = vo.y;
    let char_col = vec3<f32>(0.035, 0.032, 0.03) * (0.7 + 0.6 * block);
    albedo = mix(albedo, char_col, char_k);
    height = mix(height, 1.0 - crack, char_k);
    shine = mix(shine, 22.0, char_k);
    spec = mix(spec, 0.06 + 0.06 * block, char_k);

    // Ash settles on cooling char.
    let ash_k = smoothstep(0.15, 0.7, ash) * char_k * (1.0 - smoothstep(550.0, 800.0, temp) * 0.5);
    albedo = mix(albedo, vec3<f32>(0.50, 0.48, 0.45) * (0.8 + 0.3 * block), ash_k * (1.0 - crack));

    // Wet wood is darker and shinier.
    albedo *= 1.0 - 0.25 * wet * (1.0 - char_k);
    spec += 0.15 * wet * (1.0 - char_k);
    shine += 30.0 * wet;

    var n = normalize(in.normal);
    n = bump(n, in.world, height, 0.0025 + 0.003 * char_k);

    let view = normalize(g.eye.xyz - in.world);
    let lit = fire_light(in.world, n, view, shine);
    let amb = room_ambient(in.world, n);
    var c = albedo * (lit.diffuse + amb) + lit.spec * spec;

    // Glow: cracks hottest, block faces dimmer and uneven, flickering slowly.
    let t = g.eye.w;
    let flick = 0.82 + 0.3 * noise3(vec3<f32>(cq * 70.0, t * 0.6 + block * 10.0));
    // Only deep char glows through its cracks; the surface under flame is black.
    let deep = smoothstep(0.3, 0.9, charred);
    let glow_crack = glow_color(temp - 40.0 + 80.0 * block) * crack * (0.25 + 0.5 * deep);
    let glow_face = glow_color(temp * (0.8 + 0.14 * block)) * (1.0 - crack) * (0.02 + 0.05 * (1.0 - ash_k));
    c += (glow_crack + glow_face) * flick * char_k;
    // Bark curling off in flame flares bright at its edges.
    if on_bark && bark_left > 0.02 && bark_left < 0.98 && temp > 300.0 {
        c += glow_color(temp + 150.0) * (1.0 - bark_left) * 0.5;
    }

    // Selection highlight: a soft warm rim.
    if in.grid.w > 1.5 {
        // A ghost: where something will settle, pale and see-through.
        let rim = pow(1.0 - max(dot(n, view), 0.0), 2.0);
        let pulse = 0.75 + 0.25 * sin(g.eye.w * 3.0);
        // Over 2.5: a spot that will not work, tinted red.
        let tint = select(vec3<f32>(1.0, 0.8, 0.55), vec3<f32>(1.0, 0.3, 0.25), in.grid.w > 2.5);
        return vec4<f32>(tint * (0.12 + rim * 0.45) * pulse, 0.3 + 0.4 * rim);
    }
    if in.grid.w > 0.0 {
        let rim = pow(1.0 - max(dot(n, view), 0.0), 2.5);
        let pulse = 0.8 + 0.2 * sin(g.eye.w * 4.0);
        c += vec3<f32>(1.0, 0.75, 0.4) * rim * in.grid.w * 0.9 * pulse;
    }
    return vec4<f32>(c, 1.0);
}
