// The room: walls, floor, firebox, hearth, mantel, grate, rug. Looks come from the
// material number, made from noise in world space.

struct VsIn {
    @location(0) pos: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
    @location(3) mat: f32,
    @location(4) ao: f32,
};

struct VsOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) pos: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
    @location(3) @interpolate(flat) mat: u32,
    @location(4) ao: f32,
};

@vertex
fn vs_main(in: VsIn) -> VsOut {
    var o: VsOut;
    o.clip = g.view_proj * vec4<f32>(in.pos, 1.0);
    o.pos = in.pos;
    o.normal = in.normal;
    o.uv = in.uv;
    o.mat = u32(in.mat + 0.5);
    o.ao = in.ao;
    return o;
}

struct Surface {
    albedo: vec3<f32>,
    shine: f32,
    spec: f32,
    height: f32,
    bump: f32,
    ao: f32,
    emit: vec3<f32>,
};

// Coordinates on the plane a face mostly lies in.
fn plane_uv(p: vec3<f32>, n: vec3<f32>) -> vec2<f32> {
    let a = abs(n);
    if a.y > a.x && a.y > a.z {
        return p.xz;
    }
    if a.x > a.z {
        return vec2<f32>(p.z, p.y);
    }
    return p.xy;
}

// Running bond bricks: (mortar mask 0..1, brick id hash, uv inside brick).
fn bricks(q: vec2<f32>, size: vec2<f32>, mortar: f32) -> vec3<f32> {
    var c = q / size;
    let row = floor(c.y);
    c.x += 0.5 * (row - 2.0 * floor(row * 0.5));
    let id = floor(c);
    let f = fract(c);
    let mx = mortar / size.x;
    let my = mortar / size.y;
    let edge = min(min(f.x, 1.0 - f.x) / mx, min(f.y, 1.0 - f.y) / my);
    return vec3<f32>(1.0 - smoothstep(0.6, 1.2, edge), hash21(id), f.x + f.y);
}

// Soot on the brick and plaster above the opening, where smoke has curled out.
fn soot_above(p: vec3<f32>) -> f32 {
    let over = smoothstep(OPENING_H - 0.02, OPENING_H + 0.02, p.y) * (1.0 - smoothstep(OPENING_H, OPENING_H + 0.32, p.y));
    let across = 1.0 - smoothstep(0.25, 0.55, abs(p.x));
    return over * across * (0.55 + 0.45 * noise2(p.xy * 9.0));
}

fn surface(m: u32, p: vec3<f32>, n: vec3<f32>, uv: vec2<f32>) -> Surface {
    var s: Surface;
    s.albedo = vec3<f32>(0.5);
    s.shine = 8.0;
    s.spec = 0.03;
    s.height = 0.0;
    s.bump = 0.0;
    s.ao = 1.0;
    s.emit = vec3<f32>(0.0);
    let q = plane_uv(p, n);
    switch m {
        // Plaster: warm painted wall, gently uneven.
        case 0u: {
            let k = fbm2(q * 3.0);
            s.albedo = vec3<f32>(0.56, 0.47, 0.38) * (0.9 + 0.2 * k);
            s.height = fbm2(q * 40.0);
            s.bump = 0.0015;
            s.spec = 0.02;
            if p.z > -0.01 && abs(p.x) < 1.01 {
                s.albedo *= 1.0 - 0.5 * soot_above(p);
            }
        }
        // Floor: honey colored planks along z, varnished.
        case 1u: {
            let w = 0.145;
            let col = floor(p.x / w);
            let shift = hash11(col) * 3.0;
            let len = 1.4;
            let seg = floor((p.z + shift) / len);
            let id = col * 7.3 + seg * 1.7;
            let fx = fract(p.x / w);
            let fz = fract((p.z + shift) / len);
            let seam = 1.0 - smoothstep(0.0, 0.035, min(fx, 1.0 - fx)) * smoothstep(0.0, 0.004, min(fz, 1.0 - fz));
            let grain = fbm2(vec2<f32>(p.x * 60.0 + hash11(id) * 50.0, p.z * 4.0));
            let tone = 0.75 + 0.5 * hash11(id + 3.1);
            s.albedo = vec3<f32>(0.42, 0.25, 0.13) * tone * (0.78 + 0.4 * grain);
            s.albedo *= 1.0 - 0.6 * seam;
            s.shine = 48.0;
            s.spec = 0.16;
            s.height = grain * 0.4 - seam;
            s.bump = 0.0008;
        }
        // Brick surround.
        case 2u: {
            let b = bricks(q, vec2<f32>(0.215, 0.07), 0.011);
            let id = b.y;
            let base = mix(vec3<f32>(0.42, 0.16, 0.10), vec3<f32>(0.55, 0.27, 0.16), id);
            let speck = noise2(q * 90.0);
            var brick = base * (0.8 + 0.35 * speck) * (0.85 + 0.3 * fbm2(q * 12.0 + id * 9.0));
            let mortar = vec3<f32>(0.46, 0.42, 0.36) * (0.8 + 0.3 * noise2(q * 70.0));
            s.albedo = mix(brick, mortar, b.x);
            s.albedo *= 1.0 - 0.75 * soot_above(p);
            s.height = -b.x + 0.15 * speck;
            s.bump = 0.004;
            s.ao = 1.0 - 0.35 * b.x;
        }
        // Firebrick inside: buff bricks, blackened by years of fires.
        case 3u: {
            var bq = q;
            var size = vec2<f32>(0.23, 0.076);
            if abs(n.y) > 0.5 {
                bq = p.xz;
                size = vec2<f32>(0.23, 0.115);
            }
            let b = bricks(bq, size, 0.008);
            let id = b.y;
            let base = mix(vec3<f32>(0.50, 0.36, 0.24), vec3<f32>(0.60, 0.46, 0.32), id);
            let mortar = vec3<f32>(0.30, 0.28, 0.25);
            var c = mix(base * (0.8 + 0.3 * noise2(bq * 60.0)), mortar, b.x);
            // Soot: years of fires have blackened it, most up high and at the back, in
            // drifts and streaks, with the odd paler brick near the floor.
            let soot_h = smoothstep(0.0, 0.45, p.y);
            let blot = fbm2(bq * vec2<f32>(4.0, 2.5) + vec2<f32>(id * 3.0));
            let streak = noise2(vec2<f32>(bq.x * 18.0, bq.y * 1.5));
            let soot = clamp(0.55 + 0.45 * soot_h + 0.45 * (blot - 0.5) + 0.15 * (streak - 0.5)
                + 0.2 * smoothstep(-0.2, -0.45, p.z), 0.0, 0.98);
            c = mix(c, vec3<f32>(0.03, 0.026, 0.024), soot);
            // Brick faces keep a little sheen of glaze from the heat.
            s.shine = 20.0;
            s.spec = 0.05 * (1.0 - b.x);
            s.albedo = c;
            s.height = -b.x + 0.2 * noise2(bq * 80.0);
            s.bump = 0.003;
            s.ao = 1.0 - 0.3 * b.x;
            s.spec = 0.015;
            // The floor is mostly under a soft bed of old ash.
            if n.y > 0.5 {
                let ash = smoothstep(0.3, 0.7, fbm2(p.xz * 7.0)) * 0.6 + 0.35;
                s.albedo = mix(s.albedo, vec3<f32>(0.20, 0.19, 0.18) * (0.7 + 0.5 * noise2(p.xz * 140.0)), ash);
                s.height = mix(s.height, noise2(p.xz * 140.0) * 0.3, ash);
                let near = 1.0 - smoothstep(0.08, 0.32, length(vec2<f32>(p.x, (p.z + 0.21) * 1.4)));
                s.emit = glow_color(380.0 + 300.0 * near * g.misc.y) * 0.08 * near;
            }
        }
        // Hearth: a slab of slate.
        case 4u: {
            // One long slab of dark slate, honed on top, its edge left a little rougher.
            // Slate splits in thin layers along its length, so its markings run long.
            let top = n.y > 0.5;
            let layers = fbm2(vec2<f32>(q.x * 1.2, q.y * 9.0));
            let cloud = fbm2(q * 2.2 + vec2<f32>(7.0, 3.0));
            let fine = noise2(q * 160.0);
            let vein = smoothstep(0.035, 0.0, abs(noise2(vec2<f32>(q.x * 2.0, q.y * 14.0)) - 0.5));
            var c = vec3<f32>(0.19, 0.195, 0.205) * (0.75 + 0.5 * cloud) * (0.85 + 0.3 * layers);
            c *= 0.94 + 0.12 * fine;
            // Faint rusty and paler seams, as real slate has.
            c = mix(c, vec3<f32>(0.30, 0.27, 0.23), 0.35 * vein);
            if top {
                // Soot and a dusting of fine ash near the opening, from years of use.
                let near = (1.0 - smoothstep(0.0, 0.3, p.z)) * (1.0 - smoothstep(0.35, 0.7, abs(p.x)));
                let dust = near * smoothstep(0.35, 0.75, fbm2(p.xz * 9.0));
                c *= 1.0 - 0.3 * near;
                c = mix(c, vec3<f32>(0.42, 0.40, 0.38), 0.45 * dust);
                s.shine = 48.0;
                s.spec = 0.16 * (1.0 - 0.7 * dust);
            } else {
                // The cut edge: lighter and rougher, its top corner eased and catching
                // the light.
                c *= 1.2;
                c += vec3<f32>(0.1) * smoothstep(-0.014, -0.002, p.y);
                s.shine = 20.0;
                s.spec = 0.06;
            }
            s.albedo = c;
            s.height = layers * 0.5 + fine * 0.2;
            s.bump = select(0.003, 0.0012, top);
        }
        // Mantel: an old dark oak beam.
        case 5u: {
            let along = p.x;
            let grain = fbm2(vec2<f32>(along * 3.0, (p.y + p.z) * 70.0));
            let rays = noise2(vec2<f32>(along * 1.5, (p.y + p.z) * 260.0));
            s.albedo = vec3<f32>(0.25, 0.15, 0.085) * (0.7 + 0.55 * grain) * (0.9 + 0.15 * rays);
            s.shine = 36.0;
            s.spec = 0.1;
            s.height = grain;
            s.bump = 0.0012;
        }
        // Black iron.
        case 6u: {
            let k = noise3(p * 140.0);
            s.albedo = vec3<f32>(0.035, 0.033, 0.032) * (0.8 + 0.4 * k);
            s.shine = 26.0;
            s.spec = 0.35;
            s.height = k;
            s.bump = 0.0004;
            // Grate bars glow where the fire sits on them.
            if p.z < 0.0 && p.y < 0.3 && abs(p.x) < 0.35 {
                let heat = (1.0 - smoothstep(0.0, 0.25, length(vec2<f32>(p.x, (p.z + 0.21)) * 1.2))) * g.misc.y;
                s.emit = glow_color(420.0 + 330.0 * heat) * 0.5;
            }
        }
        // Rug: a cozy wool rug with borders and a center medallion.
        case 7u: {
            let c = uv - vec2<f32>(0.5);
            let e = length(c * vec2<f32>(1.0, 1.0));
            // Rounded rectangle shape, fringe-free.
            let corner = vec2<f32>(0.5) - abs(c);
            let shape = min(corner.x, corner.y);
            if shape < 0.0 {
                discard;
            }
            let border = shape;
            var col = vec3<f32>(0.42, 0.075, 0.06);
            let cream = vec3<f32>(0.68, 0.58, 0.43);
            let navy = vec3<f32>(0.08, 0.10, 0.20);
            let gold = vec3<f32>(0.62, 0.42, 0.14);
            if border < 0.035 {
                col = navy;
            } else if border < 0.05 {
                col = cream;
            } else if border < 0.075 {
                // Little diamonds round the border.
                let t = fract((c.x + c.y * 1.3) * 28.0);
                col = select(navy, gold, abs(t - 0.5) < 0.2);
            } else if border < 0.09 {
                col = cream;
            }
            // Medallion.
            let r = length(c * vec2<f32>(1.0, 1.3));
            let ang = atan2(c.y, c.x);
            let petal = 0.17 + 0.03 * cos(ang * 8.0);
            if r < petal {
                col = mix(navy, gold, step(r, petal - 0.025));
                if r < 0.07 + 0.015 * cos(ang * 6.0) {
                    col = cream;
                }
                if r < 0.035 {
                    col = vec3<f32>(0.42, 0.075, 0.06);
                }
            }
            // Wool: fuzz and knots.
            let fuzz = noise2(uv * 900.0) * 0.5 + noise2(uv * 340.0) * 0.5;
            s.albedo = col * (0.78 + 0.35 * fuzz);
            s.spec = 0.0;
            s.height = fuzz;
            s.bump = 0.0012;
            let _e = e;
        }
        // The throat, up into the chimney: black.
        case 8u: {
            s.albedo = vec3<f32>(0.012, 0.011, 0.01);
            s.spec = 0.0;
        }
        // Wicker.
        case 9u: {
            let w = uv * vec2<f32>(4.0, 8.0);
            let weave = abs(sin(w.x * PI)) * abs(sin(w.y * PI * 2.0 + step(0.5, fract(w.x * 0.5)) * PI));
            s.albedo = vec3<f32>(0.46, 0.33, 0.18) * (0.6 + 0.5 * weave);
            s.height = weave;
            s.bump = 0.004;
            s.spec = 0.05;
        }
        // Painted trim.
        case 10u: {
            s.albedo = vec3<f32>(0.62, 0.56, 0.47);
            s.shine = 40.0;
            s.spec = 0.1;
        }
        // A marshmallow: white, golden, brown, then charred, puffy and a bit glossy.
        case 12u: {
            let t = uv.x;
            var c = vec3<f32>(0.96, 0.94, 0.89);
            c = mix(c, vec3<f32>(0.88, 0.64, 0.32), smoothstep(0.1, 0.38, t));
            c = mix(c, vec3<f32>(0.52, 0.28, 0.11), smoothstep(0.38, 0.65, t));
            c = mix(c, vec3<f32>(0.14, 0.07, 0.03), smoothstep(0.65, 0.9, t));
            c = mix(c, vec3<f32>(0.03, 0.025, 0.02), smoothstep(0.9, 1.0, t));
            let puff = noise3(p * 220.0);
            // Toasting is blotchy at first.
            let blot = smoothstep(0.3, 0.7, noise3(p * 90.0 + vec3<f32>(3.0)));
            s.albedo = c * (0.9 + 0.15 * puff) * mix(1.0, 0.8 + 0.4 * blot, smoothstep(0.05, 0.5, t) * (1.0 - t));
            s.shine = 30.0;
            s.spec = 0.08 + 0.15 * smoothstep(0.3, 0.7, t);
            s.height = puff;
            s.bump = 0.0005;
            s.emit = glow_color(650.0 + 250.0 * puff) * uv.y * 0.6 * smoothstep(0.85, 1.0, t);
        }
        // A whittled green stick.
        case 13u: {
            let grain = noise2(vec2<f32>(p.x * 30.0, (p.y + p.z) * 300.0));
            s.albedo = vec3<f32>(0.42, 0.30, 0.18) * (0.8 + 0.3 * grain);
            s.spec = 0.03;
        }
        // A plain color: uv.x hue, uv.y brightness (over 1: grey).
        case 14u: {
            if uv.y > 1.0 {
                s.albedo = vec3<f32>(uv.y - 1.0) * vec3<f32>(1.0, 0.97, 0.9);
            } else {
                let h = fract(uv.x) * 6.0;
                let hue = clamp(vec3<f32>(abs(h - 3.0) - 1.0, 2.0 - abs(h - 2.0), 2.0 - abs(h - 4.0)), vec3<f32>(0.0), vec3<f32>(1.0));
                s.albedo = mix(vec3<f32>(1.0), hue, 0.7) * uv.y;
            }
            s.height = noise3(p * 300.0);
            s.bump = 0.0003;
            s.spec = 0.04;
        }
        // Ground round a campfire: a bed of ash and charcoal in the ring, trodden earth,
        // then grass and pine needles further out.
        case 15u: {
            let d = length(p.xz - vec2<f32>(0.0, -0.215));
            let k = fbm2(p.xz * 3.0);
            let fine = noise2(p.xz * 45.0);
            let ash = vec3<f32>(0.13, 0.125, 0.12) * (0.7 + 0.4 * noise2(p.xz * 25.0));
            let earth = vec3<f32>(0.15, 0.105, 0.07) * (0.75 + 0.4 * k) * (0.92 + 0.16 * fine);
            let grass = mix(vec3<f32>(0.06, 0.08, 0.04), vec3<f32>(0.13, 0.09, 0.05), smoothstep(0.35, 0.65, fbm2(p.xz * 1.3 + vec2<f32>(4.0))));
            var c = mix(ash, earth, smoothstep(0.42, 0.62, d + 0.05 * (k - 0.5)));
            c = mix(c, grass * (0.8 + 0.4 * fine), smoothstep(1.0, 2.2, d + 0.6 * (k - 0.5)));
            // Charcoal bits in the ash.
            let bits = smoothstep(0.8, 0.86, noise2(p.xz * 55.0)) * (1.0 - smoothstep(0.3, 0.45, d));
            c = mix(c, vec3<f32>(0.03), bits * 0.7);
            s.albedo = c;
            s.height = fine * 0.5 + k;
            s.bump = 0.0005;
            s.spec = 0.01;
            // The ash glows faintly near a hot fire.
            let near = 1.0 - smoothstep(0.1, 0.4, d);
            s.emit = glow_color(380.0 + 300.0 * near * g.misc.y) * 0.05 * near;
        }
        // Fieldstone: grey, speckled and lichened, sooted on the side facing the fire.
        case 16u: {
            let k = fbm2(vec2<f32>(p.x + p.y, p.z - p.y) * 18.0);
            let speck = noise3(p * 160.0);
            var c = mix(vec3<f32>(0.33, 0.31, 0.29), vec3<f32>(0.46, 0.43, 0.38), k) * (0.85 + 0.3 * speck);
            let lichen = smoothstep(0.7, 0.8, noise3(p * 30.0)) * smoothstep(0.0, 0.5, n.y);
            c = mix(c, vec3<f32>(0.35, 0.38, 0.22), lichen * 0.6);
            let to_fire = normalize(vec3<f32>(0.0, 0.1, -0.215) - p);
            let soot = smoothstep(0.0, 0.8, dot(n, to_fire));
            c = mix(c, vec3<f32>(0.04, 0.035, 0.03), soot * 0.75);
            s.albedo = c;
            s.height = k + speck * 0.2;
            s.bump = 0.0012;
            s.shine = 18.0;
            s.spec = 0.05;
        }
        // The sky. At night deep blue fading to black overhead, a moonlit haze low down,
        // and stars. By day (and at sunrise and dusk) its colors from overhead to the
        // horizon, brightest toward the sun, with the sun itself.
        case 17u: {
            let dir = normalize(p);
            let up = clamp(dir.y, 0.0, 1.0);
            let day = g.sky_top.w;
            let night = 1.0 - day;
            var c = mix(vec3<f32>(0.005, 0.007, 0.014), vec3<f32>(0.0015, 0.002, 0.005), smoothstep(0.0, 0.5, up)) * night;
            let moon_dir = normalize(vec3<f32>(-0.5, 0.45, -0.7));
            let m = max(dot(dir, moon_dir), 0.0);
            c += vec3<f32>(0.03, 0.035, 0.05) * pow(m, 18.0) * night;
            c += vec3<f32>(0.9, 0.9, 0.85) * smoothstep(0.9993, 0.9996, m) * night * night;
            let cell = floor(dir * 420.0);
            let h = hash21(cell.xy + cell.z * 17.0);
            let star = smoothstep(0.9965, 1.0, h) * smoothstep(0.05, 0.25, up);
            let twinkle = 0.7 + 0.3 * sin(g.eye.w * (1.0 + 3.0 * h) + h * 50.0);
            c += vec3<f32>(0.6, 0.65, 0.8) * star * twinkle * pow(night, 4.0);
            // Day: the horizon glows most around the sun, as at sunrise and dusk.
            let sd = g.sun.xyz;
            let toward = max(dot(normalize(vec3<f32>(dir.x, 0.0, dir.z) + vec3<f32>(0.0, 1e-4, 0.0)), normalize(vec3<f32>(sd.x, 0.0, sd.z) + vec3<f32>(0.0, 1e-4, 0.0))), 0.0);
            let low = g.sky_low.rgb * (0.55 + 0.45 * toward * toward);
            c += mix(low, g.sky_top.rgb, smoothstep(0.0, 0.45, up));
            let sm = max(dot(dir, sd), 0.0);
            c += g.sun_col.rgb * (0.25 * pow(sm, 12.0) + 0.6 * pow(sm, 200.0));
            c += g.sun_col.rgb * 6.0 * smoothstep(0.9994, 0.9997, sm);
            s.albedo = vec3<f32>(0.0);
            s.spec = 0.0;
            s.emit = c;
        }
        // Pine boughs.
        case 18u: {
            let k = noise3(p * 6.0);
            s.albedo = vec3<f32>(0.035, 0.05, 0.035) * (0.7 + 0.6 * k);
            s.spec = 0.0;
            s.height = noise3(p * 40.0);
            s.bump = 0.01;
        }
        // Bark: grey-brown and deeply furrowed.
        case 19u: {
            let furrow = noise2(vec2<f32>(atan2(p.z, p.x) * 8.0 + p.x * 20.0, p.y * 4.0 + p.z * 5.0));
            let k = noise3(p * 50.0);
            s.albedo = vec3<f32>(0.20, 0.15, 0.11) * (0.6 + 0.5 * furrow) * (0.85 + 0.3 * k);
            s.height = furrow;
            s.bump = 0.006;
            s.spec = 0.02;
        }
        // Beach sand: pale, rippled by the wind, darker and finer near the water.
        case 20u: {
            let ripple = sin(p.x * 22.0 + 3.0 * noise2(p.xz * 2.0)) * 0.5 + 0.5;
            let grain = noise2(p.xz * 160.0);
            let k = fbm2(p.xz * 1.5);
            var c = vec3<f32>(0.52, 0.46, 0.36) * (0.85 + 0.25 * k) * (0.92 + 0.1 * grain);
            let d = length(p.xz - vec2<f32>(0.0, -0.215));
            let ash = 1.0 - smoothstep(0.35, 0.55, d + 0.05 * (k - 0.5));
            c = mix(c, vec3<f32>(0.16, 0.15, 0.14) * (0.7 + 0.5 * grain), ash);
            let wet = smoothstep(-3.5, -5.6, p.z);
            c = mix(c, vec3<f32>(0.2, 0.19, 0.17), wet);
            // The wash: after a wave breaks, a sheet of foamy water runs up the sand and
            // slips back, leaving it shining.
            let ph = g.site.z;
            let wk = clamp((ph - 0.6) / 0.4, 0.0, 1.0);
            let run = 0.9 * sin(3.14159 * min(wk * 1.4, 1.0)) * (0.85 + 0.15 * sin(p.x * 0.8 + g.eye.w * 0.3));
            let edge = -5.6 + run;
            let under = smoothstep(edge + 0.03, edge - 0.05, p.z) * step(-5.65, p.z);
            let foam = (1.0 - smoothstep(0.0, 0.12, abs(p.z - edge))) * step(0.001, run);
            c = mix(c, vec3<f32>(0.08, 0.09, 0.1), under * 0.6);
            c += vec3<f32>(0.25, 0.26, 0.27) * foam * (0.5 + 0.5 * noise2(p.xz * 30.0 + vec2<f32>(g.eye.w)));
            s.spec = 0.02 + 0.2 * wet + 0.5 * under;
            s.albedo = c;
            s.height = ripple * 0.6 + grain * 0.4;
            s.bump = 0.0008;
            s.shine = 40.0;
            let near = 1.0 - smoothstep(0.1, 0.4, d);
            s.emit = glow_color(380.0 + 300.0 * near * g.misc.y) * 0.05 * near;
        }
        // The sea at night: near black blue, gently moving, a path of moonlight on it and a
        // pale line of surf at the shore.
        case 21u: {
            let t = g.eye.w;
            let w1 = noise2(vec2<f32>(p.x * 0.6 + t * 0.05, p.z * 1.4 - t * 0.3));
            let w2 = noise2(vec2<f32>(p.x * 2.3 - t * 0.1, p.z * 4.0 - t * 0.7));
            let wave = w1 * 0.6 + w2 * 0.4;
            let day = g.sky_top.w;
            // By day the sea is the sky's colors, darker and deeper blue-green.
            let sea_day = mix(g.sky_low.rgb, g.sky_top.rgb, 0.6) * vec3<f32>(0.35, 0.5, 0.55);
            var c = mix(vec3<f32>(0.004, 0.008, 0.016), sea_day, day) * (0.7 + 0.6 * wave);
            // Waves rolling in to the shore: a crest travels in, breaks into white water
            // near the sand, then another behind it. In time with the sound.
            let d = -5.6 - p.z;
            let ph = g.site.z;
            let wob = 0.35 * sin(p.x * 0.25 + t * 0.2) + 0.2 * sin(p.x * 0.7 - t * 0.3);
            var crest = 0.0;
            for (var k = 0; k < 3; k++) {
                let pk = fract(ph + f32(k) * 0.37);
                let at = 7.0 * (1.0 - min(pk / 0.6, 1.0)) + wob;
                let band = exp(-pow((d - at) / (0.18 + 0.25 * at / 7.0), 2.0));
                let size = select(0.45, 1.0, k == 0) * smoothstep(7.5, 2.0, at);
                crest += band * size * (1.0 - smoothstep(0.6, 0.66, pk));
            }
            let white = (1.0 - smoothstep(0.0, 1.0, d)) * (smoothstep(0.52, 0.6, ph) - smoothstep(0.75, 0.95, ph));
            // White water is far brighter by day.
            let foam_light = 1.0 + 4.0 * day;
            c += vec3<f32>(0.05, 0.06, 0.07) * foam_light * (crest * (0.5 + 0.5 * w2) + white * (0.6 + 0.4 * w1));
            // Moonlight glitter in a path toward the moon, or sunlight toward the sun.
            let moon_x = -0.5 / 0.7 * (-p.z);
            let path = 1.0 - smoothstep(0.0, 2.0 + 0.04 * (-p.z), abs(p.x - moon_x));
            let glint = smoothstep(0.62, 0.8, w2 * 0.7 + w1 * 0.5);
            c += vec3<f32>(0.25, 0.27, 0.3) * path * glint * 0.4 * (1.0 - day);
            let sd = g.sun.xyz;
            let sun_x = sd.x / max(-sd.z, 0.2) * (-p.z);
            let sun_path = 1.0 - smoothstep(0.0, 1.5 + 0.08 * (-p.z), abs(p.x - sun_x));
            let low_sun = 1.0 - smoothstep(0.1, 0.6, sd.y);
            c += g.sun_col.rgb * sun_path * glint * (0.15 + 0.45 * low_sun) * step(0.0, -sd.z);
            let surf = (1.0 - smoothstep(0.0, 0.5, p.z + 5.6 - 0.25 * sin(t * 0.6 + p.x * 0.4))) * smoothstep(-6.4, -5.6, p.z);
            c += vec3<f32>(0.05, 0.055, 0.06) * foam_light * surf * (0.6 + 0.4 * w2);
            s.albedo = vec3<f32>(0.0);
            s.spec = 0.0;
            s.emit = c;
        }
        // Driftwood: silvered grey, smooth, with fine cracks along it.
        case 22u: {
            let along = noise2(vec2<f32>((p.x + p.z) * 3.0, p.y * 60.0));
            let k = noise3(p * 40.0);
            s.albedo = vec3<f32>(0.42, 0.40, 0.37) * (0.75 + 0.3 * along) * (0.9 + 0.15 * k);
            s.height = along;
            s.bump = 0.002;
            s.spec = 0.04;
        }
        // Dressed stone blocks: big, pale and warm, each its own shade, fine mortar
        // joints, smoke-darkened above the great fireplace.
        case 23u: {
            let b = bricks(q, vec2<f32>(0.46, 0.24), 0.012);
            let id = b.y;
            let k = fbm2(q * 4.0 + vec2<f32>(id * 11.0));
            let tone = mix(vec3<f32>(0.46, 0.42, 0.36), vec3<f32>(0.58, 0.53, 0.45), id);
            var c = tone * (0.8 + 0.3 * k) * (0.93 + 0.1 * noise2(q * 80.0));
            c = mix(c, vec3<f32>(0.3, 0.28, 0.25), b.x);
            // Soot over the opening of the great fireplace.
            let over = smoothstep(0.95, 1.05, p.y) * (1.0 - smoothstep(1.2, 2.6, p.y));
            let across = 1.0 - smoothstep(0.4, 1.0, abs(p.x));
            if p.z > -0.05 && p.z < 0.45 {
                c *= 1.0 - 0.7 * over * across * (0.6 + 0.4 * noise2(p.xy * 6.0));
            }
            s.albedo = c;
            s.height = -b.x + 0.3 * k;
            s.bump = 0.004;
            s.ao = 1.0 - 0.3 * b.x;
            s.spec = 0.03;
        }
        // A firefly: a yellow-green glow, uv.x how bright.
        case 24u: {
            s.albedo = vec3<f32>(0.0);
            s.spec = 0.0;
            s.emit = vec3<f32>(0.55, 1.0, 0.2) * uv.x * 6.0;
        }
        // Brass.
        default: {
            s.albedo = vec3<f32>(0.5, 0.36, 0.14);
            s.shine = 60.0;
            s.spec = 0.9;
        }
    }
    return s;
}

@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    var n = normalize(in.normal);
    let s = surface(in.mat, in.pos, n, in.uv);
    // Always called, so derivatives stay in uniform control flow.
    n = bump(n, in.pos, s.height, s.bump * 6.0);
    let v = normalize(g.eye.xyz - in.pos);
    let lit = fire_light(in.pos, n, v, s.shine);
    let amb = room_ambient(in.pos, n);
    let ao = s.ao * (1.0 - 0.6 * in.ao);
    var c = s.albedo * (lit.diffuse + amb) * ao + lit.spec * s.spec + s.emit;
    // Outdoors, things far from the fire fade into the night.
    if g.site.x > 0.5 && g.site.x < 2.5 && in.mat != 17u && in.mat != 21u && in.mat != 24u {
        let far = length(in.pos - g.eye.xyz);
        // By day the haze is the color low in the sky, and lighter.
        let day = g.sky_top.w;
        let haze = mix(vec3<f32>(0.003, 0.004, 0.008), g.sky_low.rgb * 0.8, day);
        c = mix(c, haze, smoothstep(2.5 + 6.0 * day, 11.0 + 30.0 * day, far) * mix(0.85, 0.6, day));
    }
    return vec4<f32>(c, 1.0);
}

// A preview of something being placed: its own look, faintly, with a soft pale rim so it
// reads as "not here yet" against fire and wood alike. An ao over 1.5 marks a spot that
// will not work (tinted red).
@fragment
fn fs_ghost(in: VsOut) -> @location(0) vec4<f32> {
    let n = normalize(in.normal);
    let s = surface(in.mat, in.pos, n, in.uv);
    let v = normalize(g.eye.xyz - in.pos);
    let lit = fire_light(in.pos, n, v, s.shine);
    let amb = room_ambient(in.pos, n);
    let rim = pow(1.0 - abs(dot(n, v)), 2.0);
    var tint = vec3<f32>(1.0, 0.93, 0.8);
    if in.ao > 1.5 {
        tint = vec3<f32>(1.0, 0.35, 0.3);
    }
    let c = s.albedo * (lit.diffuse + amb + vec3<f32>(0.25)) + tint * (0.25 + 0.9 * rim);
    let pulse = 0.85 + 0.15 * sin(g.eye.w * 4.0);
    return vec4<f32>(c * pulse, 0.42 + 0.35 * rim);
}
