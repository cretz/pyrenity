// Paper in the fire: a photo or a note, browning ahead of the flame, charring black,
// glowing along its burning edge and crumbling away in ragged holes.

struct VsIn {
    @location(0) pos: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
    // layer, picture u scale, picture v scale, kind (0 photo, 1 note)
    @location(3) info: vec4<f32>,
};

struct VsOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) world: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
    @location(3) @interpolate(flat) info: vec4<f32>,
};

@group(1) @binding(0) var pictures: texture_2d_array<f32>;
@group(1) @binding(1) var burns: texture_2d_array<f32>;
@group(1) @binding(2) var samp: sampler;

@vertex
fn vs_main(in: VsIn) -> VsOut {
    var o: VsOut;
    o.clip = g.view_proj * vec4<f32>(in.pos, 1.0);
    o.world = in.pos;
    o.normal = in.normal;
    o.uv = in.uv;
    o.info = in.info;
    return o;
}

// A photo or note about to be laid on: its picture, pale and see-through, with a soft
// glowing edge, like the other ghosts.
@fragment
fn fs_ghost(in: VsOut, @builtin(front_facing) front: bool) -> @location(0) vec4<f32> {
    let layer = i32(in.info.x + 0.5);
    var col = textureSampleLevel(pictures, samp, in.uv * in.info.yz, layer, 0.0).rgb;
    if !front {
        col = vec3<f32>(0.9);
    }
    let edge = min(min(in.uv.x, 1.0 - in.uv.x), min(in.uv.y, 1.0 - in.uv.y));
    let rim = 1.0 - smoothstep(0.0, 0.06, edge);
    let pulse = 0.8 + 0.2 * sin(g.eye.w * 3.5);
    let c = col * 0.55 + vec3<f32>(1.0, 0.9, 0.72) * (0.25 + 1.2 * rim) * pulse;
    return vec4<f32>(c, 0.5 + 0.4 * rim);
}

@fragment
fn fs_main(in: VsOut, @builtin(front_facing) front: bool) -> @location(0) vec4<f32> {
    let layer = i32(in.info.x + 0.5);
    let b = textureSampleLevel(burns, samp, in.uv, layer, 0.0);
    let scorch = b.r;
    let charred = b.g;
    let glow = b.b;
    let gone = b.a;
    // Ragged, frayed holes where it has crumbled.
    let fray = noise2(in.uv * vec2<f32>(70.0, 52.0) + vec2<f32>(in.info.x * 17.0)) * 0.6
        + noise2(in.uv * vec2<f32>(190.0, 140.0)) * 0.4;
    if gone > 0.32 + 0.4 * (fray - 0.5) {
        discard;
    }
    // As it heats, before it burns, the picture swims and warps and its colors run.
    let heat = smoothstep(0.12, 0.8, scorch) * (1.0 - smoothstep(0.0, 0.3, charred));
    let swim = vec2<f32>(
        noise2(in.uv * 5.0 + vec2<f32>(1.3, g.eye.w * 0.04)),
        noise2(in.uv * 5.0 + vec2<f32>(7.1, 2.2 - g.eye.w * 0.03)),
    ) - vec2<f32>(0.5);
    let puv = clamp(in.uv + swim * 0.06 * heat, vec2<f32>(0.0), vec2<f32>(1.0));
    // Bubbles in the coating: blisters that rise, catch the light and darken.
    let bub = noise2(in.uv * vec2<f32>(80.0, 62.0) + vec2<f32>(in.info.x * 5.0, 0.0));
    let blister = smoothstep(0.6, 0.72, bub) * heat;
    var col: vec3<f32>;
    if front {
        col = textureSampleLevel(pictures, samp, puv * in.info.yz, layer, 0.0).rgb;
        // The dyes go first: toward magenta and amber, more saturated, then dark.
        let run = heat * (1.0 - in.info.w);
        col = mix(col, vec3<f32>(col.r * 1.15 + 0.05, col.g * 0.7, col.b * 0.85 + 0.04 * col.r), run * 0.55);
        col *= 1.0 - blister * 0.45;
    } else {
        // The back: plain paper, with the faintest print showing through.
        col = vec3<f32>(0.86, 0.84, 0.78) * (0.95 + 0.05 * noise2(in.uv * 300.0));
    }
    // Browning ahead of the flame, blotchy.
    let blot = noise2(in.uv * vec2<f32>(18.0, 14.0) + vec2<f32>(3.1, in.info.x));
    let brown = smoothstep(0.1, 0.85, scorch + (blot - 0.5) * 0.25) * (1.0 - charred);
    col = mix(col, col * vec3<f32>(0.62, 0.40, 0.2) + vec3<f32>(0.08, 0.04, 0.0), brown * 0.85);
    col = mix(col, vec3<f32>(0.18, 0.09, 0.03), smoothstep(0.75, 1.0, scorch) * (1.0 - charred) * 0.6);
    // Char: black, a little silvery as ash where it has cooled.
    let ck = smoothstep(0.08, 0.5, charred + (fray - 0.5) * 0.25);
    let ash = vec3<f32>(0.22, 0.21, 0.2) * (0.7 + 0.6 * fray);
    let char_col = mix(vec3<f32>(0.02, 0.018, 0.017), ash, smoothstep(0.6, 1.0, charred) * (1.0 - glow) * 0.6);
    col = mix(col, char_col, ck);

    var n = normalize(in.normal);
    if !front {
        n = -n;
    }
    let v = normalize(g.eye.xyz - in.world);
    if dot(n, v) < 0.0 {
        n = -n;
    }
    let shine = select(10.0, 60.0, front && in.info.w < 0.5);
    let lit = fire_light(in.world, n, v, shine);
    let amb = room_ambient(in.world, n);
    var c = col * (lit.diffuse + amb) + lit.spec * select(0.03, 0.18, front && in.info.w < 0.5) * (1.0 - ck) * (1.0 + 3.0 * blister);

    // The burning edge: a thin bright line where flame meets paper, then embers that
    // wander along the charred rim.
    let edge = smoothstep(0.02, 0.18, charred) * (1.0 - smoothstep(0.25, 0.6, charred));
    c += glow_color(980.0) * edge * 0.9;
    let speck = smoothstep(0.55, 0.85, noise2(in.uv * vec2<f32>(160.0, 120.0) + vec2<f32>(g.eye.w * 0.7, 0.0)));
    c += glow_color(760.0 + 160.0 * speck) * glow * (0.25 + 0.75 * speck) * ck;
    // Ash edges about to fall away still glow.
    let rim = smoothstep(0.1, 0.32, gone - 0.0) * glow;
    c += glow_color(820.0) * rim;
    return vec4<f32>(c, 1.0);
}
