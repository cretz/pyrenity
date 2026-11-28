// The flames you see: a coarse grid of moving hot gas in the firebox, fed where the sim
// says wood is flaming. Velocity and heat in one texture, flame, smoke and color tint in
// another, moved along by their own velocity each step.

struct FireParams {
    // Grid size in cells, w = where the fire is (0 fireplace, 1 campfire).
    dims: vec4<u32>,
    // World box min (xyz), w = time.
    box_min: vec4<f32>,
    // World box max (xyz), w = dt.
    box_max: vec4<f32>,
    // x emitters count, y draft, z bellows power, w quality.
    misc: vec4<f32>,
    // Bellows nozzle: xyz position, w unused. Then direction.
    blow_at: vec4<f32>,
    blow_dir: vec4<f32>,
};

struct Emitter {
    // xyz position, w radius.
    pos: vec4<f32>,
    // flame rate, smoke rate, tint a, tint b.
    val: vec4<f32>,
};

@group(0) @binding(0) var<uniform> fp: FireParams;
@group(0) @binding(1) var<storage, read> emitters: array<Emitter>;
@group(0) @binding(2) var<storage, read_write> splat: array<atomic<u32>>;
@group(0) @binding(3) var vel_in: texture_3d<f32>;
@group(0) @binding(4) var sca_in: texture_3d<f32>;
@group(0) @binding(5) var samp: sampler;
@group(0) @binding(6) var vel_out: texture_storage_3d<rgba16float, write>;
@group(0) @binding(7) var sca_out: texture_storage_3d<rgba16float, write>;

const SPLAT_SCALE: f32 = 4096.0;
const FRONT_HALF_W: f32 = 0.50;
const BACK_HALF_W: f32 = 0.36;
const OPENING_H: f32 = 0.78;
const DEPTH: f32 = 0.46;

fn hash31(p: vec3<f32>) -> f32 {
    var p3 = fract(p * 0.1031);
    p3 += dot(p3, p3.zyx + 31.32);
    return fract((p3.x + p3.y) * p3.z);
}

fn noise3(p: vec3<f32>) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let u = f * f * (3.0 - 2.0 * f);
    return mix(
        mix(mix(hash31(i), hash31(i + vec3<f32>(1.0, 0.0, 0.0)), u.x),
            mix(hash31(i + vec3<f32>(0.0, 1.0, 0.0)), hash31(i + vec3<f32>(1.0, 1.0, 0.0)), u.x), u.y),
        mix(mix(hash31(i + vec3<f32>(0.0, 0.0, 1.0)), hash31(i + vec3<f32>(1.0, 0.0, 1.0)), u.x),
            mix(hash31(i + vec3<f32>(0.0, 1.0, 1.0)), hash31(i + vec3<f32>(1.0, 1.0, 1.0)), u.x), u.y),
        u.z,
    );
}

fn cell_size() -> vec3<f32> {
    return (fp.box_max.xyz - fp.box_min.xyz) / vec3<f32>(fp.dims.xyz);
}

fn cell_index(c: vec3<u32>) -> u32 {
    return (c.z * fp.dims.y + c.y) * fp.dims.x + c.x;
}

// Puts each emitter into the cells around it, spread by its radius.
@compute @workgroup_size(64)
fn splat_emitters(@builtin(global_invocation_id) id: vec3<u32>) {
    let i = id.x;
    if i >= u32(fp.misc.x) {
        return;
    }
    let e = emitters[i];
    let cs = cell_size();
    let g = (e.pos.xyz - fp.box_min.xyz) / cs - 0.5;
    let base = floor(g);
    let f = g - base;
    for (var k = 0u; k < 8u; k++) {
        let o = vec3<f32>(f32(k & 1u), f32((k >> 1u) & 1u), f32((k >> 2u) & 1u));
        let c = base + o;
        if any(c < vec3<f32>(0.0)) || any(c >= vec3<f32>(fp.dims.xyz)) {
            continue;
        }
        let w3 = mix(1.0 - f, f, o);
        let w = w3.x * w3.y * w3.z;
        let idx = cell_index(vec3<u32>(c)) * 4u;
        atomicAdd(&splat[idx + 0u], u32(e.val.x * w * SPLAT_SCALE));
        atomicAdd(&splat[idx + 1u], u32(e.val.y * w * SPLAT_SCALE));
        atomicAdd(&splat[idx + 2u], u32(max(e.val.z, 0.0) * e.val.x * w * SPLAT_SCALE));
        atomicAdd(&splat[idx + 3u], u32(max(e.val.w, 0.0) * e.val.x * w * SPLAT_SCALE));
    }
}

// Whether a world point is solid (outside the firebox, or the lintel).
fn solid(p: vec3<f32>) -> bool {
    // Outdoors: only the ground.
    if fp.dims.w == 1u || fp.dims.w == 2u {
        return p.y < 0.0;
    }
    // The castle's great firebox, or the cozy one.
    var depth = DEPTH;
    var back = BACK_HALF_W;
    var front = FRONT_HALF_W;
    var opening = OPENING_H;
    if fp.dims.w == 3u {
        depth = 0.6;
        back = 0.48;
        front = 0.58;
        opening = 1.0;
    }
    if p.y < 0.0 || p.z < -depth {
        return true;
    }
    let t = clamp((p.z + depth) / depth, 0.0, 1.0);
    let hw = mix(back, front, t);
    if abs(p.x) > hw {
        return true;
    }
    if p.y > opening && p.z > -0.08 {
        return true;
    }
    return false;
}

@compute @workgroup_size(4, 4, 4)
fn step(@builtin(global_invocation_id) id: vec3<u32>) {
    if any(id >= fp.dims.xyz) {
        return;
    }
    let dt = fp.box_max.w;
    let time = fp.box_min.w;
    let cs = cell_size();
    let dims = vec3<f32>(fp.dims.xyz);
    let p = fp.box_min.xyz + (vec3<f32>(id) + 0.5) * cs;
    let uvw = (vec3<f32>(id) + 0.5) / dims;

    if solid(p) {
        textureStore(vel_out, id, vec4<f32>(0.0));
        textureStore(sca_out, id, vec4<f32>(0.0));
        let idx = cell_index(id) * 4u;
        for (var k = 0u; k < 4u; k++) {
            atomicStore(&splat[idx + k], 0u);
        }
        return;
    }

    // There is no pressure solve, so neighbors share their motion a little (as a
    // pressure solve would make them) and the chimney's draw keeps air rising everywhere.
    let du = 1.0 / dims;
    let v0c = textureSampleLevel(vel_in, samp, uvw, 0.0);
    let vn = (textureSampleLevel(vel_in, samp, uvw + vec3<f32>(du.x, 0.0, 0.0), 0.0)
        + textureSampleLevel(vel_in, samp, uvw - vec3<f32>(du.x, 0.0, 0.0), 0.0)
        + textureSampleLevel(vel_in, samp, uvw + vec3<f32>(0.0, du.y, 0.0), 0.0)
        + textureSampleLevel(vel_in, samp, uvw - vec3<f32>(0.0, du.y, 0.0), 0.0)
        + textureSampleLevel(vel_in, samp, uvw + vec3<f32>(0.0, 0.0, du.z), 0.0)
        + textureSampleLevel(vel_in, samp, uvw - vec3<f32>(0.0, 0.0, du.z), 0.0)) / 6.0;
    let v0 = mix(v0c, vn, 0.35);
    let base_up = (0.25 + 0.35 * fp.misc.y) * smoothstep(0.0, 0.06, p.y);
    // Follow the flow back to where this cell's gas came from.
    let back = p - (v0.xyz + vec3<f32>(0.0, base_up, 0.0)) * dt;
    let buvw = (back - fp.box_min.xyz) / (fp.box_max.xyz - fp.box_min.xyz);
    var vel = mix(textureSampleLevel(vel_in, samp, buvw, 0.0), v0, 0.15);
    var sca = textureSampleLevel(sca_in, samp, buvw, 0.0);

    // New flame and smoke from the wood.
    let idx = cell_index(id) * 4u;
    let add_f = f32(atomicExchange(&splat[idx + 0u], 0u)) / SPLAT_SCALE;
    let add_s = f32(atomicExchange(&splat[idx + 1u], 0u)) / SPLAT_SCALE;
    let add_ta = f32(atomicExchange(&splat[idx + 2u], 0u)) / SPLAT_SCALE;
    let add_tb = f32(atomicExchange(&splat[idx + 3u], 0u)) / SPLAT_SCALE;
    let vol = cs.x * cs.y * cs.z * 1.0e5;
    let df = add_f * dt / vol;
    let new_f = sca.x + df;
    if new_f > 1e-5 {
        // Tint is carried weighted by flame.
        sca.z = (sca.z * sca.x + add_ta * dt / vol) / new_f;
        sca.w = (sca.w * sca.x + add_tb * dt / vol) / new_f;
    }
    sca.x = new_f;
    sca.y += add_s * dt / vol;
    vel.w += df * 1.4;

    // Hot gas rises; turbulence makes it lick and curl.
    let heat = vel.w;
    let up = 9.0 * min(heat, 1.2) * fp.blow_dir.w;
    vel.y += up * dt;
    let q = p * vec3<f32>(9.0, 6.0, 9.0) - vec3<f32>(0.0, time * 2.6, 0.0);
    let q2 = p * vec3<f32>(21.0, 14.0, 21.0) - vec3<f32>(0.0, time * 4.5, 0.0);
    let turb = vec3<f32>(
        noise3(q + vec3<f32>(11.3, 0.0, 0.0)) - 0.5 + 0.5 * (noise3(q2 + vec3<f32>(1.0, 7.0, 0.0)) - 0.5),
        (noise3(q + vec3<f32>(0.0, 23.1, 0.0)) - 0.5) * 0.6,
        noise3(q + vec3<f32>(0.0, 0.0, 37.7)) - 0.5 + 0.5 * (noise3(q2 + vec3<f32>(0.0, 3.0, 5.0)) - 0.5),
    );
    let stir = clamp(sca.x * 3.0 + heat * 2.0, 0.0, 1.5);
    vel = vec4<f32>(vel.xyz + turb * (9.0 * stir) * dt, vel.w);

    // The chimney draws gas up and toward the back.
    let draft = fp.misc.y;
    let pull = vec3<f32>(-p.x * 0.6, 0.25, -0.35) * draft * smoothstep(0.35, 0.9, p.y);
    vel = vec4<f32>(vel.xyz + pull * dt, vel.w);

    // Bellows: a jet of air from the nozzle.
    if fp.misc.z > 0.0 {
        let d = p - fp.blow_at.xyz;
        let along = dot(d, fp.blow_dir.xyz);
        let off = length(d - fp.blow_dir.xyz * along);
        if along > 0.0 && along < 0.4 && off < 0.03 + along * 0.25 {
            vel = vec4<f32>(vel.xyz + fp.blow_dir.xyz * (fp.misc.z * 18.0 * (1.0 - along / 0.4)) * dt, vel.w);
        }
    }

    // Drag keeps speeds sensible, and everything fades.
    let speed = length(vel.xyz);
    let max_speed = 2.2;
    if speed > max_speed {
        vel = vec4<f32>(vel.xyz * (max_speed / speed), vel.w);
    }
    vel = vec4<f32>(vel.xyz * exp(-dt * 1.6), vel.w * exp(-dt * 1.3));
    sca.x *= exp(-dt * 12.0 * fp.blow_at.w);
    sca.y *= exp(-dt * 0.7);

    // Walls: no flow into them.
    let ahead = p + normalize(vel.xyz + vec3<f32>(1e-6)) * cs * 1.2;
    if solid(ahead) {
        vel = vec4<f32>(vel.xyz * 0.3, vel.w);
    }
    // Leaving the top of the box goes up the chimney.
    if p.y > fp.box_max.y - cs.y * 2.0 {
        sca.x *= 0.7;
        sca.y *= 0.8;
    }

    textureStore(vel_out, id, vel);
    textureStore(sca_out, id, sca);
}
