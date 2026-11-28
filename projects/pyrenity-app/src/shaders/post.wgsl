// Bloom and the final picture: glow spreading from bright things, then exposure, a warm
// filmic curve, a soft vignette and a whisper of grain.

struct PostParams {
    // x texel w, y texel h of the source, z bloom strength, w exposure
    a: vec4<f32>,
    // x time, y vignette, z grain, w frame
    b: vec4<f32>,
};

@group(0) @binding(0) var<uniform> pp: PostParams;
@group(0) @binding(1) var src: texture_2d<f32>;
@group(0) @binding(2) var samp: sampler;
@group(0) @binding(3) var bloom: texture_2d<f32>;
// The eye's adapted brightness, a 1 by 1 picture.
@group(0) @binding(4) var adapted: texture_2d<f32>;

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

fn s(uv: vec2<f32>) -> vec3<f32> {
    return textureSampleLevel(src, samp, uv, 0.0).rgb;
}

// 13 taps, as in Call of Duty's bloom: soft and stable.
fn down13(uv: vec2<f32>) -> vec3<f32> {
    let t = pp.a.xy;
    let a = s(uv + t * vec2<f32>(-2.0, -2.0));
    let b = s(uv + t * vec2<f32>(0.0, -2.0));
    let c = s(uv + t * vec2<f32>(2.0, -2.0));
    let d = s(uv + t * vec2<f32>(-2.0, 0.0));
    let e = s(uv);
    let f = s(uv + t * vec2<f32>(2.0, 0.0));
    let gg = s(uv + t * vec2<f32>(-2.0, 2.0));
    let h = s(uv + t * vec2<f32>(0.0, 2.0));
    let i = s(uv + t * vec2<f32>(2.0, 2.0));
    let j = s(uv + t * vec2<f32>(-1.0, -1.0));
    let k = s(uv + t * vec2<f32>(1.0, -1.0));
    let l = s(uv + t * vec2<f32>(-1.0, 1.0));
    let m = s(uv + t * vec2<f32>(1.0, 1.0));
    var o = e * 0.125 + (a + c + gg + i) * 0.03125 + (b + d + f + h) * 0.0625 + (j + k + l + m) * 0.125;
    // Keep single very bright pixels from flickering.
    o = min(o, vec3<f32>(60.0));
    return o;
}

@fragment
fn fs_down(in: FullOut) -> @location(0) vec4<f32> {
    return vec4<f32>(down13(in.uv), 1.0);
}

// The first step down also takes only what is bright enough to glow.
@fragment
fn fs_down_first(in: FullOut) -> @location(0) vec4<f32> {
    let c = down13(in.uv);
    let l = max(c.r, max(c.g, c.b));
    let knee = 0.6;
    let w = clamp((l - knee) / (l + 1e-4), 0.0, 1.0);
    return vec4<f32>(c * w, 1.0);
}

@fragment
fn fs_up(in: FullOut) -> @location(0) vec4<f32> {
    let t = pp.a.xy;
    let uv = in.uv;
    var o = s(uv) * 4.0;
    o += (s(uv + t * vec2<f32>(-1.0, 0.0)) + s(uv + t * vec2<f32>(1.0, 0.0)) + s(uv + t * vec2<f32>(0.0, -1.0)) + s(uv + t * vec2<f32>(0.0, 1.0))) * 2.0;
    o += s(uv + t * vec2<f32>(-1.0, -1.0)) + s(uv + t * vec2<f32>(1.0, -1.0)) + s(uv + t * vec2<f32>(-1.0, 1.0)) + s(uv + t * vec2<f32>(1.0, 1.0));
    return vec4<f32>(o / 16.0, 1.0);
}

fn aces(x: vec3<f32>) -> vec3<f32> {
    let a = 2.51;
    let b = 0.03;
    let c = 2.43;
    let d = 0.59;
    let e = 0.14;
    return clamp((x * (a * x + b)) / (x * (c * x + d) + e), vec3<f32>(0.0), vec3<f32>(1.0));
}

fn hash(p: vec2<f32>) -> f32 {
    var p3 = fract(vec3<f32>(p.xyx) * 0.1031);
    p3 += dot(p3, p3.yzx + 33.33);
    return fract((p3.x + p3.y) * p3.z);
}

// How bright the picture is overall: the mean of log luminance over a grid of samples,
// weighted to the middle, where people look.
@fragment
fn fs_lum(in: FullOut) -> @location(0) vec4<f32> {
    var sum = 0.0;
    var wsum = 0.0;
    for (var j = 0; j < 9; j++) {
        for (var i = 0; i < 12; i++) {
            let uv = vec2<f32>((f32(i) + 0.5) / 12.0, (f32(j) + 0.5) / 9.0);
            let c = textureSampleLevel(src, samp, uv, 0.0).rgb;
            let l = dot(c, vec3<f32>(0.2126, 0.7152, 0.0722));
            let d = uv - vec2<f32>(0.5);
            let w = 1.0 - 0.6 * dot(d, d) * 3.0;
            sum += log(max(l, 0.0005)) * w;
            wsum += w;
        }
    }
    return vec4<f32>(exp(sum / wsum), 0.0, 0.0, 1.0);
}

// Eases the adapted brightness toward what is seen now, as eyes do: `pp.a.x` is how far
// to go this frame.
@fragment
fn fs_adapt(in: FullOut) -> @location(0) vec4<f32> {
    let now = textureLoad(src, vec2<i32>(0, 0), 0).r;
    let before = textureLoad(bloom, vec2<i32>(0, 0), 0).r;
    var l = mix(before, now, pp.a.x);
    if before <= 0.0 {
        l = now;
    }
    return vec4<f32>(l, 0.0, 0.0, 1.0);
}

@fragment
fn fs_final(in: FullOut) -> @location(0) vec4<f32> {
    let hdr = textureSampleLevel(src, samp, in.uv, 0.0).rgb;
    let glow = textureSampleLevel(bloom, samp, in.uv, 0.0).rgb;
    var c = hdr + glow * pp.a.z;
    // Auto exposure: a bright view (up close to the flames) is brought down. Dark views
    // are only brightened a little, so a dying fire still looks like night.
    let seen = max(textureLoad(adapted, vec2<i32>(0, 0), 0).r, 0.0001);
    let adapt = clamp(0.055 / seen, 0.35, 1.15);
    c *= pp.a.w * adapt;
    // Warm the shadows a touch, then the filmic curve.
    c = aces(c * vec3<f32>(1.02, 1.0, 0.96));
    // Vignette.
    let d = in.uv - vec2<f32>(0.5);
    let vig = 1.0 - pp.b.y * smoothstep(0.25, 0.9, dot(d, d) * 2.2);
    c *= vig;
    // Grain and dither, so dark gradients stay smooth.
    let n = hash(in.pos.xy + vec2<f32>(pp.b.w * 13.1, pp.b.w * 7.7)) - 0.5;
    c += n * (pp.b.z + 1.0 / 255.0);
    return vec4<f32>(max(c, vec3<f32>(0.0)), 1.0);
}
