// Shared by every scene shader: frame values, noise and fire light.

struct Globals {
    view_proj: mat4x4<f32>,
    inv_view_proj: mat4x4<f32>,
    // xyz eye, w time in seconds.
    eye: vec4<f32>,
    // Render size: w, h, 1/w, 1/h.
    screen: vec4<f32>,
    // Fire lights: xyz position, w softness.
    light_pos: array<vec4<f32>, 4>,
    // rgb color times strength.
    light_col: array<vec4<f32>, 4>,
    // rgb room ambient, w warm bounce from the fire.
    ambient: vec4<f32>,
    // x exposure, y fire power 0 to 1ish, z quality tier, w frame count.
    misc: vec4<f32>,
    // x where the fire is: 0 fireplace, 1 campfire; y how many occluders.
    site: vec4<f32>,
    // The sky outdoors: rgb overhead, w how much day it is (0 night, 1 full day).
    sky_top: vec4<f32>,
    // rgb at the horizon (also the haze far off).
    sky_low: vec4<f32>,
    // xyz toward the sun.
    sun: vec4<f32>,
    // rgb sunlight (black at night, and indoors).
    sun_col: vec4<f32>,
    // Logs casting shadows: (end a, radius), (end b, 0) pairs.
    occluders: array<vec4<f32>, 32>,
};

@group(0) @binding(0) var<uniform> g: Globals;

const PI: f32 = 3.14159265;

// Fireplace shape, matching pyrenity_sim::hearth.
const FRONT_HALF_W: f32 = 0.50;
const BACK_HALF_W: f32 = 0.36;
const OPENING_H: f32 = 0.78;
const DEPTH: f32 = 0.46;

fn hash11(p: f32) -> f32 {
    var x = fract(p * 0.1031);
    x *= x + 33.33;
    x *= x + x;
    return fract(x);
}

fn hash21(p: vec2<f32>) -> f32 {
    var p3 = fract(vec3<f32>(p.xyx) * 0.1031);
    p3 += dot(p3, p3.yzx + 33.33);
    return fract((p3.x + p3.y) * p3.z);
}

fn hash22(p: vec2<f32>) -> vec2<f32> {
    var p3 = fract(vec3<f32>(p.xyx) * vec3<f32>(0.1031, 0.1030, 0.0973));
    p3 += dot(p3, p3.yzx + 33.33);
    return fract((p3.xx + p3.yz) * p3.zy);
}

fn hash31(p: vec3<f32>) -> f32 {
    var p3 = fract(p * 0.1031);
    p3 += dot(p3, p3.zyx + 31.32);
    return fract((p3.x + p3.y) * p3.z);
}

fn noise2(p: vec2<f32>) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let u = f * f * (3.0 - 2.0 * f);
    let a = hash21(i);
    let b = hash21(i + vec2<f32>(1.0, 0.0));
    let c = hash21(i + vec2<f32>(0.0, 1.0));
    let d = hash21(i + vec2<f32>(1.0, 1.0));
    return mix(mix(a, b, u.x), mix(c, d, u.x), u.y);
}

fn noise3(p: vec3<f32>) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let u = f * f * (3.0 - 2.0 * f);
    let n000 = hash31(i);
    let n100 = hash31(i + vec3<f32>(1.0, 0.0, 0.0));
    let n010 = hash31(i + vec3<f32>(0.0, 1.0, 0.0));
    let n110 = hash31(i + vec3<f32>(1.0, 1.0, 0.0));
    let n001 = hash31(i + vec3<f32>(0.0, 0.0, 1.0));
    let n101 = hash31(i + vec3<f32>(1.0, 0.0, 1.0));
    let n011 = hash31(i + vec3<f32>(0.0, 1.0, 1.0));
    let n111 = hash31(i + vec3<f32>(1.0, 1.0, 1.0));
    return mix(
        mix(mix(n000, n100, u.x), mix(n010, n110, u.x), u.y),
        mix(mix(n001, n101, u.x), mix(n011, n111, u.x), u.y),
        u.z,
    );
}

fn fbm2(p: vec2<f32>) -> f32 {
    var s = 0.0;
    var a = 0.5;
    var q = p;
    for (var i = 0; i < 4; i++) {
        s += a * noise2(q);
        q = q * 2.03 + vec2<f32>(17.1, 3.7);
        a *= 0.5;
    }
    return s;
}

fn fbm3(p: vec3<f32>) -> f32 {
    var s = 0.0;
    var a = 0.5;
    var q = p;
    for (var i = 0; i < 3; i++) {
        s += a * noise3(q);
        q = q * 2.07 + vec3<f32>(5.3, 1.7, 9.1);
        a *= 0.5;
    }
    return s;
}

// Distance to the nearest cell edge of a 2D Voronoi pattern (x) and the nearest cell's
// random value (y).
fn voronoi_edge(p: vec2<f32>) -> vec2<f32> {
    let n = floor(p);
    let f = fract(p);
    var mg = vec2<f32>(0.0);
    var mr = vec2<f32>(0.0);
    var md = 8.0;
    for (var j = -1; j <= 1; j++) {
        for (var i = -1; i <= 1; i++) {
            let gp = vec2<f32>(f32(i), f32(j));
            let o = hash22(n + gp);
            let r = gp + o - f;
            let d = dot(r, r);
            if d < md {
                md = d;
                mr = r;
                mg = gp;
            }
        }
    }
    var edge = 8.0;
    for (var j = -2; j <= 2; j++) {
        for (var i = -2; i <= 2; i++) {
            let gp = mg + vec2<f32>(f32(i), f32(j));
            let o = hash22(n + gp);
            let r = gp + o - f;
            if dot(mr - r, mr - r) > 0.00001 {
                edge = min(edge, dot(0.5 * (mr + r), normalize(r - mr)));
            }
        }
    }
    return vec2<f32>(edge, hash21(n + mg));
}

// Light from a glowing body at temperature `t` in degrees C: color times strength.
// Tuned for looks: dull red from about 480, cherry, orange, yellow near 1100.
fn glow_color(t: f32) -> vec3<f32> {
    let x = clamp((t - 450.0) / 700.0, 0.0, 1.4);
    let col = vec3<f32>(
        1.0,
        clamp(0.16 + 0.95 * x * x, 0.0, 1.0) * 0.82,
        clamp(0.02 + 0.6 * x * x * x, 0.0, 1.0) * 0.55,
    );
    let strength = pow(x, 2.3) * 9.0;
    return col * strength;
}

// How much of a fire light at `lp` reaches a point at `p`: fully inside the firebox, only
// through the opening in front of it, and not at all behind the chimney breast.
fn aperture(p: vec3<f32>, lp: vec3<f32>) -> f32 {
    // Outdoors nothing is in the way.
    if g.site.x > 0.5 && g.site.x < 2.5 {
        return 1.0;
    }
    // The castle's great firebox, or the cozy one.
    var depth = DEPTH;
    var back = BACK_HALF_W;
    var front = FRONT_HALF_W;
    var opening = OPENING_H;
    if g.site.x > 2.5 {
        depth = 0.6;
        back = 0.48;
        front = 0.58;
        opening = 1.0;
    }
    let hw = mix(back, front, clamp((p.z + depth) / depth, 0.0, 1.0));
    if p.z < 0.02 && p.z > -depth - 0.02 && abs(p.x) < hw + 0.02 && p.y < opening + 0.25 && p.y > -0.02 {
        return 1.0;
    }
    if p.z < 0.0 {
        return 0.0;
    }
    let t = (0.0 - p.z) / (lp.z - p.z);
    let hit = mix(p, lp, t);
    let dx = front - abs(hit.x);
    let dy = min(hit.y - 0.0, opening - hit.y);
    let soft = 0.015 + 0.06 * (1.0 - t);
    return smoothstep(-soft, soft, min(dx, dy));
}

// Closest distance between segments p0-p1 and q0-q1.
fn seg_seg(p0: vec3<f32>, p1: vec3<f32>, q0: vec3<f32>, q1: vec3<f32>) -> f32 {
    let d1 = p1 - p0;
    let d2 = q1 - q0;
    let r = p0 - q0;
    let a = dot(d1, d1);
    let e = dot(d2, d2);
    let f = dot(d2, r);
    let c = dot(d1, r);
    let b = dot(d1, d2);
    let den = a * e - b * b;
    var s = 0.0;
    if den > 1e-8 {
        s = clamp((b * f - c * e) / den, 0.0, 1.0);
    }
    var t = (b * s + f) / max(e, 1e-8);
    if t < 0.0 {
        t = 0.0;
        s = clamp(-c / max(a, 1e-8), 0.0, 1.0);
    } else if t > 1.0 {
        t = 1.0;
        s = clamp((b - c) / max(a, 1e-8), 0.0, 1.0);
    }
    return length((p0 + d1 * s) - (q0 + d2 * t));
}

// How much of a fire light at `lp` reaches `p` past the logs: soft shadows, wider the
// farther the shadowed spot is from the log.
fn log_shadow(p: vec3<f32>, lp: vec3<f32>) -> f32 {
    let n = i32(g.site.y);
    var vis = 1.0;
    for (var k = 0; k < n; k++) {
        let a = g.occluders[k * 2];
        let b = g.occluders[k * 2 + 1];
        let r = a.w;
        // A point on (or in) this log does not shadow itself.
        let to_p = seg_seg(p, p, a.xyz, b.xyz);
        if to_p < r * 1.3 {
            continue;
        }
        let d = seg_seg(p, lp, a.xyz, b.xyz);
        let soft = r * 0.4 + 0.08 * to_p;
        vis *= smoothstep(r - soft * 0.5, r + soft, d);
    }
    return vis;
}

// Fire light at a surface point: (diffuse, specular) for a surface with normal `n`,
// view direction `v` and shininess `shine`.
struct Lit {
    diffuse: vec3<f32>,
    spec: vec3<f32>,
};

fn fire_light(p: vec3<f32>, n: vec3<f32>, v: vec3<f32>, shine: f32) -> Lit {
    var out: Lit;
    out.diffuse = vec3<f32>(0.0);
    out.spec = vec3<f32>(0.0);
    for (var i = 0; i < 4; i++) {
        let col = g.light_col[i].rgb;
        if dot(col, col) <= 0.0 {
            continue;
        }
        let lp = g.light_pos[i].xyz;
        let l = lp - p;
        let d2 = dot(l, l);
        let ld = l * inverseSqrt(d2);
        let soft = g.light_pos[i].w;
        let atten = 1.0 / (d2 + soft * soft);
        let vis = aperture(p, lp) * log_shadow(p, lp);
        // A little wrap: firelight is broad and soft.
        let ndl = max((dot(n, ld) + 0.15) / 1.15, 0.0);
        out.diffuse += col * (ndl * atten * vis);
        let h = normalize(ld + v);
        let s = pow(max(dot(n, h), 0.0), shine) * (shine + 8.0) / 25.0;
        out.spec += col * (s * atten * vis * ndl);
    }
    // Sunlight outdoors by day.
    let sc = g.sun_col.rgb;
    if dot(sc, sc) > 0.0 {
        let sd = g.sun.xyz;
        let ndl = max(dot(n, sd), 0.0);
        out.diffuse += sc * ndl;
        let h = normalize(sd + v);
        out.spec += sc * (pow(max(dot(n, h), 0.0), shine) * (shine + 8.0) / 25.0 * ndl);
    }
    return out;
}

// Room light that is not straight from the fire: a dim night ambient plus firelight
// bounced around the room, strongest near the hearth.
fn room_ambient(p: vec3<f32>, n: vec3<f32>) -> vec3<f32> {
    let d = p - vec3<f32>(0.0, 0.35, 0.6);
    let near = 1.0 / (1.0 + 0.35 * dot(d, d));
    let bounce = vec3<f32>(1.0, 0.58, 0.34) * g.ambient.w * near;
    let sky = mix(0.6, 1.0, n.y * 0.5 + 0.5);
    return g.ambient.rgb * sky + bounce * (0.55 + 0.45 * max(n.z, 0.0));
}

// Bump mapping without tangents (Mikkelsen): perturbs `n` by the screen-space slope of
// height `h` at surface position `p`.
fn bump(n: vec3<f32>, p: vec3<f32>, h: f32, scale: f32) -> vec3<f32> {
    let dpx = dpdx(p);
    let dpy = dpdy(p);
    let dhx = dpdx(h) * scale;
    let dhy = dpdy(h) * scale;
    let r1 = cross(dpy, n);
    let r2 = cross(n, dpx);
    let det = dot(dpx, r1);
    if abs(det) < 1e-12 {
        return n;
    }
    let grad = sign(det) * (dhx * r1 + dhy * r2);
    return normalize(abs(det) * n - grad);
}

fn luminance(c: vec3<f32>) -> f32 {
    return dot(c, vec3<f32>(0.2126, 0.7152, 0.0722));
}
