// The interface: soft rounded cards, round buttons with drawn icons, and text. Drawn over
// the finished picture, in screen pixels.

struct UiGlobals {
    // screen width, height in pixels, then unused
    screen: vec4<f32>,
};

@group(0) @binding(0) var<uniform> ug: UiGlobals;
@group(0) @binding(1) var glyphs: texture_2d<f32>;
@group(0) @binding(2) var samp: sampler;

struct Quad {
    // x, y, w, h in pixels
    @location(0) rect: vec4<f32>,
    @location(1) color: vec4<f32>,
    // corner radius, kind (0 box, 1 glyph, 2 icon), icon id or glyph flag, softness
    @location(2) style: vec4<f32>,
    // glyph atlas rect (u0, v0, u1, v1)
    @location(3) uv: vec4<f32>,
};

struct VsOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) local: vec2<f32>,
    @location(1) size: vec2<f32>,
    @location(2) color: vec4<f32>,
    @location(3) style: vec4<f32>,
    @location(4) uv: vec2<f32>,
};

@vertex
fn vs_main(@builtin(vertex_index) vi: u32, q: Quad) -> VsOut {
    let corner = array<vec2<f32>, 6>(
        vec2<f32>(0.0, 0.0), vec2<f32>(1.0, 0.0), vec2<f32>(1.0, 1.0),
        vec2<f32>(0.0, 0.0), vec2<f32>(1.0, 1.0), vec2<f32>(0.0, 1.0),
    )[vi];
    // A pixel of room for soft edges.
    let pad = select(1.5, 0.0, q.style.y > 0.5 && q.style.y < 1.5);
    let p = q.rect.xy - vec2<f32>(pad) + corner * (q.rect.zw + vec2<f32>(pad * 2.0));
    var o: VsOut;
    o.pos = vec4<f32>(p.x / ug.screen.x * 2.0 - 1.0, 1.0 - p.y / ug.screen.y * 2.0, 0.0, 1.0);
    o.local = p - q.rect.xy - q.rect.zw * 0.5;
    o.size = q.rect.zw;
    o.color = q.color;
    o.style = q.style;
    o.uv = mix(q.uv.xy, q.uv.zw, corner);
    return o;
}

fn sd_box(p: vec2<f32>, half: vec2<f32>, r: f32) -> f32 {
    let q = abs(p) - half + vec2<f32>(r);
    return length(max(q, vec2<f32>(0.0))) + min(max(q.x, q.y), 0.0) - r;
}

fn sd_segment(p: vec2<f32>, a: vec2<f32>, b: vec2<f32>) -> f32 {
    let pa = p - a;
    let ba = b - a;
    let h = clamp(dot(pa, ba) / dot(ba, ba), 0.0, 1.0);
    return length(pa - ba * h);
}

fn sd_circle(p: vec2<f32>, r: f32) -> f32 {
    return length(p) - r;
}

// Icons, drawn in a unit square (-1 to 1), as distance fields.
fn icon(id: u32, p: vec2<f32>) -> f32 {
    switch id {
        // Flame: a teardrop with a small inner lick.
        case 0u: {
            let q = vec2<f32>(p.x, p.y - 0.15);
            let body = sd_circle(q, 0.5);
            let tip = sd_segment(p, vec2<f32>(0.0, 0.15), vec2<f32>(0.12, -0.85)) - 0.08 - 0.32 * clamp((p.y + 0.85) / 1.0, 0.0, 1.0);
            let outer = min(body, tip);
            let inner = sd_circle(vec2<f32>(p.x + 0.05, p.y - 0.3), 0.18);
            return max(outer, -inner);
        }
        // Log: a round with rings on its end.
        case 1u: {
            let side = sd_box(p - vec2<f32>(-0.15, 0.0), vec2<f32>(0.65, 0.42), 0.1);
            let end = sd_circle(p - vec2<f32>(0.5, 0.0), 0.42);
            let ring = abs(sd_circle(p - vec2<f32>(0.5, 0.0), 0.22)) - 0.05;
            return max(min(side, end), -ring);
        }
        // Poker: a rod with a hooked point.
        case 2u: {
            let rod = sd_segment(p, vec2<f32>(-0.7, 0.75), vec2<f32>(0.55, -0.6)) - 0.09;
            let hook = sd_segment(p, vec2<f32>(0.55, -0.6), vec2<f32>(0.8, -0.3)) - 0.09;
            let handle = sd_circle(p - vec2<f32>(-0.72, 0.78), 0.2);
            return min(min(rod, hook), handle);
        }
        // Paper: a sheet with a folded corner.
        case 3u: {
            let sheet = sd_box(p, vec2<f32>(0.55, 0.75), 0.06);
            let fold = dot(p - vec2<f32>(0.55, -0.75), normalize(vec2<f32>(1.0, -1.0))) + 0.25;
            return max(sheet, fold);
        }
        // Music: two notes joined by a beam.
        case 4u: {
            let a = sd_circle(p - vec2<f32>(-0.4, 0.5), 0.22);
            let b = sd_circle(p - vec2<f32>(0.45, 0.35), 0.22);
            let sa = sd_segment(p, vec2<f32>(-0.2, 0.5), vec2<f32>(-0.2, -0.6)) - 0.06;
            let sb = sd_segment(p, vec2<f32>(0.65, 0.35), vec2<f32>(0.65, -0.75)) - 0.06;
            let beam = sd_segment(p, vec2<f32>(-0.2, -0.6), vec2<f32>(0.65, -0.75)) - 0.1;
            return min(min(min(a, b), min(sa, sb)), beam);
        }
        // Gear: a ring with teeth.
        case 5u: {
            let ang = atan2(p.y, p.x);
            let teeth = 0.62 + 0.14 * smoothstep(-0.2, 0.2, cos(ang * 8.0));
            let outer = length(p) - teeth;
            let hole = sd_circle(p, 0.25);
            return max(outer, -hole);
        }
        // Undo: most of a ring, with an arrowhead where it starts.
        case 6u: {
            let c = p - vec2<f32>(0.1, 0.1);
            var ring = abs(length(c) - 0.5) - 0.1;
            if c.x < 0.0 && c.y < 0.0 {
                ring = 1.0;
            }
            let t = p - vec2<f32>(-0.4, -0.1);
            let tri = max(max(-t.y - 0.4, t.y * 0.6 + t.x * 0.9 - 0.12), t.y * 0.6 - t.x * 0.9 - 0.12);
            return min(ring, tri);
        }
        // Close: an X.
        case 7u: {
            let a = sd_segment(p, vec2<f32>(-0.5, -0.5), vec2<f32>(0.5, 0.5));
            let b = sd_segment(p, vec2<f32>(-0.5, 0.5), vec2<f32>(0.5, -0.5));
            return min(a, b) - 0.11;
        }
        // Match: a stick with a round head.
        case 8u: {
            let stick = sd_segment(p, vec2<f32>(-0.55, 0.65), vec2<f32>(0.3, -0.35)) - 0.08;
            let head = sd_circle(p - vec2<f32>(0.38, -0.45), 0.22);
            return min(stick, head);
        }
        // Moon, for the sleep timer.
        case 9u: {
            let a = sd_circle(p, 0.65);
            let b = sd_circle(p - vec2<f32>(0.35, -0.25), 0.55);
            return max(a, -b);
        }
        // Sparkle, for colorful salts.
        case 10u: {
            let ax = abs(p);
            let star = (pow(ax.x, 0.5) + pow(ax.y, 0.5)) - 0.85;
            return star * 0.6;
        }
        // Turn: a ring with an arrowhead, going round.
        case 12u: {
            let c = p;
            var ring = abs(length(c) - 0.52) - 0.1;
            if c.x > 0.0 && c.y < 0.0 {
                ring = 1.0;
            }
            let t = p - vec2<f32>(0.52, 0.05);
            let tri = max(max(-t.y - 0.05, t.y * 0.7 + t.x * 0.9 - 0.3), t.y * 0.7 - t.x * 0.9 - 0.3);
            return min(ring, tri);
        }
        // Full screen: four corners.
        case 13u: {
            let a = abs(p);
            let h = sd_segment(a, vec2<f32>(0.3, 0.7), vec2<f32>(0.7, 0.7));
            let v = sd_segment(a, vec2<f32>(0.7, 0.3), vec2<f32>(0.7, 0.7));
            return min(h, v) - 0.1;
        }
        // Home: a little house, for the usual view.
        case 14u: {
            let roof = max(abs(p.x) * 0.8 + p.y * 0.8 + 0.05, -p.y - 0.75) - 0.0;
            let body = sd_box(p - vec2<f32>(0.0, 0.3), vec2<f32>(0.5, 0.42), 0.04);
            let door = sd_box(p - vec2<f32>(0.0, 0.48), vec2<f32>(0.13, 0.24), 0.02);
            return max(min(roof, body), -door);
        }
        // Move: arrows four ways.
        case 15u: {
            let a = abs(p);
            let bar = min(sd_segment(p, vec2<f32>(-0.7, 0.0), vec2<f32>(0.7, 0.0)), sd_segment(p, vec2<f32>(0.0, -0.7), vec2<f32>(0.0, 0.7))) - 0.07;
            let m = max(a.x, a.y);
            let n = min(a.x, a.y);
            let head = max(n - (0.85 - m) * 0.9, m - 0.85);
            return min(bar, max(head, 0.55 - m));
        }
        // Photo: a frame with a hill and a sun.
        case 16u: {
            let frame = abs(sd_box(p, vec2<f32>(0.75, 0.6), 0.06)) - 0.07;
            let hill = max(sd_circle(p - vec2<f32>(-0.15, 0.95), 0.75), sd_box(p, vec2<f32>(0.7, 0.55), 0.0));
            let sun = sd_circle(p - vec2<f32>(0.35, -0.22), 0.14);
            return min(min(frame, hill), sun);
        }
        // Marshmallow on a stick.
        case 17u: {
            let m = sd_box(p - vec2<f32>(-0.25, -0.25), vec2<f32>(0.32, 0.38), 0.18);
            let stick = sd_segment(p, vec2<f32>(-0.1, 0.0), vec2<f32>(0.75, 0.8)) - 0.06;
            return min(m, stick);
        }
        // Bellows: a body and a nozzle.
        case 18u: {
            let body = sd_circle(vec2<f32>(p.x * 0.8, p.y) - vec2<f32>(0.2, 0.0), 0.5);
            let nozzle = sd_segment(p, vec2<f32>(-0.2, 0.0), vec2<f32>(-0.85, 0.0)) - 0.1;
            let handle = sd_segment(p, vec2<f32>(0.6, -0.1), vec2<f32>(0.9, -0.45)) - 0.07;
            return min(min(body, nozzle), handle);
        }
        // Kindling: three sticks.
        case 19u: {
            let a = sd_segment(p, vec2<f32>(-0.7, 0.45), vec2<f32>(0.7, 0.15)) - 0.1;
            let b = sd_segment(p, vec2<f32>(-0.7, 0.0), vec2<f32>(0.7, -0.15)) - 0.1;
            let c = sd_segment(p, vec2<f32>(-0.6, -0.5), vec2<f32>(0.7, -0.4)) - 0.1;
            return min(min(a, b), c);
        }
        // Out: an arrow lifting up and away.
        case 20u: {
            let shaft = sd_segment(p, vec2<f32>(0.0, 0.7), vec2<f32>(0.0, -0.3)) - 0.09;
            let t = p - vec2<f32>(0.0, -0.75);
            let head = max(max(t.y - 0.45, -t.y * 0.6 + t.x * 0.9 - 0.0), -t.y * 0.6 - t.x * 0.9 - 0.0);
            return min(shaft, head);
        }
        // Tinder: a crumpled ball.
        case 21u: {
            let ang = atan2(p.y, p.x);
            let r = 0.58 + 0.08 * sin(ang * 5.0) + 0.05 * sin(ang * 9.0 + 1.0);
            let ball = length(p) - r;
            let crease = sd_segment(p, vec2<f32>(-0.3, -0.2), vec2<f32>(0.25, 0.15)) - 0.05;
            return max(ball, -crease);
        }
        // Building: logs stacked, two below and one on top.
        case 22u: {
            let a = sd_circle(p - vec2<f32>(-0.38, 0.35), 0.34);
            let b = sd_circle(p - vec2<f32>(0.38, 0.35), 0.34);
            let c = sd_circle(p - vec2<f32>(0.0, -0.3), 0.34);
            let rings = min(min(abs(sd_circle(p - vec2<f32>(-0.38, 0.35), 0.15)), abs(sd_circle(p - vec2<f32>(0.38, 0.35), 0.15))), abs(sd_circle(p - vec2<f32>(0.0, -0.3), 0.15))) - 0.05;
            return max(min(min(a, b), c), -rings);
        }
        // A question mark.
        case 23u: {
            var hook = abs(length(p - vec2<f32>(0.0, -0.3)) - 0.36) - 0.1;
            if p.y > -0.3 && p.x < 0.0 {
                hook = 1.0;
            }
            let stem = sd_segment(p, vec2<f32>(0.0, 0.06), vec2<f32>(0.0, 0.3)) - 0.1;
            let dot = sd_circle(p - vec2<f32>(0.0, 0.62), 0.12);
            return min(min(hook, stem), dot);
        }
        // Share: three dots, joined.
        case 24u: {
            let a = vec2<f32>(-0.5, 0.0);
            let b = vec2<f32>(0.45, -0.52);
            let c = vec2<f32>(0.45, 0.52);
            let dots = min(min(sd_circle(p - a, 0.22), sd_circle(p - b, 0.22)), sd_circle(p - c, 0.22));
            let lines = min(sd_segment(p, a, b), sd_segment(p, a, c)) - 0.07;
            return min(dots, lines);
        }
        // Check mark.
        default: {
            let a = sd_segment(p, vec2<f32>(-0.55, 0.0), vec2<f32>(-0.15, 0.45));
            let b = sd_segment(p, vec2<f32>(-0.15, 0.45), vec2<f32>(0.6, -0.45));
            return min(a, b) - 0.11;
        }
    }
}

@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    let kind = u32(in.style.y + 0.5);
    var a = 0.0;
    if kind == 1u {
        // Glyph coverage from the font atlas.
        a = textureSampleLevel(glyphs, samp, in.uv, 0.0).r;
    } else if kind == 2u {
        let s = min(in.size.x, in.size.y) * 0.5;
        let d = icon(u32(in.style.z + 0.5), in.local / s) * s;
        a = 1.0 - smoothstep(-0.75, 0.75, d);
    } else {
        let d = sd_box(in.local, in.size * 0.5, in.style.x);
        let soft = max(in.style.w, 0.75);
        a = 1.0 - smoothstep(-soft, soft, d);
    }
    // Colors are picked as sRGB; the target is an sRGB view, which wants linear.
    let c = in.color;
    let lin = pow(c.rgb, vec3<f32>(2.2));
    return vec4<f32>(lin * c.a * a, c.a * a);
}
