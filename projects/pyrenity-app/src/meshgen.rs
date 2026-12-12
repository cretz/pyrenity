//! The room, made in code: walls, chimney breast, firebox, hearth, mantel, grate, rug and a
//! few things around the hearth. Surfaces carry a material number. Their look (bricks,
//! planks, wool) comes from the shader.

use bytemuck::{Pod, Zeroable};
use glam::{Vec2, Vec3};
use pyrenity_sim::hearth::*;

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct Vertex {
    pub pos: [f32; 3],
    pub normal: [f32; 3],
    pub uv: [f32; 2],
    pub mat: f32,
    /// How tucked in a spot is, 0 open to 1 deep in a corner. Darkens it a little.
    pub ao: f32,
}

/// Material numbers, shared with `scene.wgsl`.
pub mod mat {
    pub const PLASTER: f32 = 0.0;
    pub const FLOOR: f32 = 1.0;
    pub const BRICK: f32 = 2.0;
    pub const FIREBRICK: f32 = 3.0;
    pub const HEARTH: f32 = 4.0;
    pub const MANTEL: f32 = 5.0;
    pub const IRON: f32 = 6.0;
    pub const RUG: f32 = 7.0;
    pub const THROAT: f32 = 8.0;
    pub const WICKER: f32 = 9.0;
    pub const TRIM: f32 = 10.0;
    pub const BRASS: f32 = 11.0;
    /// A marshmallow: uv.x is how toasted, uv.y how much it is burning.
    pub const MARSHMALLOW: f32 = 12.0;
    /// A whittled stick.
    pub const STICK: f32 = 13.0;
    /// A plain color: uv.x is the hue, uv.y the brightness (over 1: grey, uv.y - 1).
    pub const TINT: f32 = 14.0;
    /// Bare ground round a campfire: ash, earth, then grass and needles.
    pub const GROUND: f32 = 15.0;
    /// Fieldstone, sooty on the side toward the fire.
    pub const STONE: f32 = 16.0;
    /// The night sky, with stars.
    pub const SKY: f32 = 17.0;
    /// Pine boughs, dark.
    pub const TREE: f32 = 18.0;
    /// Rough bark.
    pub const BARK: f32 = 19.0;
    /// Beach sand, pale and rippled.
    pub const SAND: f32 = 20.0;
    /// The sea at night: dark, moving, with a path of moonlight.
    pub const SEA: f32 = 21.0;
    /// Driftwood: silvered and smooth.
    pub const DRIFT: f32 = 22.0;
    /// Big dressed stone blocks, for a castle.
    pub const ASHLAR: f32 = 23.0;
    /// A firefly's glow: uv.x how bright.
    pub const FIREFLY: f32 = 24.0;
}

#[derive(Default)]
pub struct Mesh {
    pub verts: Vec<Vertex>,
    pub indices: Vec<u32>,
}

impl Mesh {
    pub fn vert(&mut self, p: Vec3, n: Vec3, uv: Vec2, m: f32, ao: f32) -> u32 {
        self.verts.push(Vertex {
            pos: p.into(),
            normal: n.into(),
            uv: uv.into(),
            mat: m,
            ao,
        });
        self.verts.len() as u32 - 1
    }

    /// A flat quad, corners in order around it. Its normal follows the winding.
    pub fn quad(&mut self, c: [Vec3; 4], m: f32) {
        self.quad_uv(c, [Vec2::ZERO, Vec2::X, Vec2::ONE, Vec2::Y], m);
    }

    pub fn quad_uv(&mut self, c: [Vec3; 4], uv: [Vec2; 4], m: f32) {
        let n = (c[1] - c[0]).cross(c[2] - c[0]).normalize_or(Vec3::Y);
        let i: Vec<u32> = (0..4).map(|k| self.vert(c[k], n, uv[k], m, 0.0)).collect();
        self.indices
            .extend_from_slice(&[i[0], i[1], i[2], i[0], i[2], i[3]]);
    }

    /// A box from `lo` to `hi`, all six faces looking out.
    pub fn cuboid(&mut self, lo: Vec3, hi: Vec3, m: f32) {
        let (a, b) = (lo, hi);
        let p = |x: f32, y: f32, z: f32| Vec3::new(x, y, z);
        // +z, -z, +x, -x, +y, -y
        self.quad(
            [
                p(a.x, a.y, b.z),
                p(b.x, a.y, b.z),
                p(b.x, b.y, b.z),
                p(a.x, b.y, b.z),
            ],
            m,
        );
        self.quad(
            [
                p(b.x, a.y, a.z),
                p(a.x, a.y, a.z),
                p(a.x, b.y, a.z),
                p(b.x, b.y, a.z),
            ],
            m,
        );
        self.quad(
            [
                p(b.x, a.y, b.z),
                p(b.x, a.y, a.z),
                p(b.x, b.y, a.z),
                p(b.x, b.y, b.z),
            ],
            m,
        );
        self.quad(
            [
                p(a.x, a.y, a.z),
                p(a.x, a.y, b.z),
                p(a.x, b.y, b.z),
                p(a.x, b.y, a.z),
            ],
            m,
        );
        self.quad(
            [
                p(a.x, b.y, b.z),
                p(b.x, b.y, b.z),
                p(b.x, b.y, a.z),
                p(a.x, b.y, a.z),
            ],
            m,
        );
        self.quad(
            [
                p(a.x, a.y, a.z),
                p(b.x, a.y, a.z),
                p(b.x, a.y, b.z),
                p(a.x, a.y, b.z),
            ],
            m,
        );
    }

    /// A box with its edges rounded off by `r`, for a soft, made-by-hand look.
    pub fn rounded_box(&mut self, lo: Vec3, hi: Vec3, r: f32, m: f32) {
        let c = (lo + hi) * 0.5;
        let h = (hi - lo) * 0.5;
        let r = r.min(h.min_element() * 0.95);
        let inner = h - Vec3::splat(r);
        // A cube sphere: each face a grid, points pushed out to the rounded shape.
        let n = 6;
        for face in 0..6 {
            let (ax, u, v) = match face {
                0 => (Vec3::X, Vec3::NEG_Z, Vec3::Y),
                1 => (Vec3::NEG_X, Vec3::Z, Vec3::Y),
                2 => (Vec3::Y, Vec3::X, Vec3::NEG_Z),
                3 => (Vec3::NEG_Y, Vec3::X, Vec3::Z),
                4 => (Vec3::Z, Vec3::X, Vec3::Y),
                _ => (Vec3::NEG_Z, Vec3::NEG_X, Vec3::Y),
            };
            let base = self.verts.len() as u32;
            for j in 0..=n {
                for i in 0..=n {
                    // Spread the grid so most of it is flat and the rows bunch at edges.
                    let f = |k: usize| {
                        let t = k as f32 / n as f32 * 2.0 - 1.0;
                        t.signum() * (t.abs().powf(3.0))
                    };
                    let q = ax + u * f(i) + v * f(j);
                    // Point on a unit cube, then rounded.
                    let cube = q.clamp(Vec3::splat(-1.0), Vec3::splat(1.0));
                    let core = cube * inner;
                    let dir = (cube * h - core).normalize_or(ax);
                    let p = c + core + dir * r;
                    self.vert(
                        p,
                        dir,
                        Vec2::new(i as f32 / n as f32, j as f32 / n as f32),
                        m,
                        0.0,
                    );
                }
            }
            for j in 0..n as u32 {
                for i in 0..n as u32 {
                    let a = base + j * (n as u32 + 1) + i;
                    let b = a + 1;
                    let d = a + n as u32 + 1;
                    let e = d + 1;
                    self.indices.extend_from_slice(&[a, b, e, a, e, d]);
                }
            }
        }
    }

    /// A round rod from `a` to `b`.
    pub fn rod(&mut self, a: Vec3, b: Vec3, r: f32, sides: u32, m: f32) {
        let axis = (b - a).normalize();
        let side = axis.any_orthonormal_vector();
        let up = axis.cross(side);
        let base = self.verts.len() as u32;
        for k in 0..=sides {
            let t = k as f32 / sides as f32 * std::f32::consts::TAU;
            let n = side * t.cos() + up * t.sin();
            self.vert(
                a + n * r,
                n,
                Vec2::new(k as f32 / sides as f32, 0.0),
                m,
                0.0,
            );
            self.vert(
                b + n * r,
                n,
                Vec2::new(k as f32 / sides as f32, 1.0),
                m,
                0.0,
            );
        }
        for k in 0..sides {
            let i = base + k * 2;
            self.indices
                .extend_from_slice(&[i, i + 2, i + 3, i, i + 3, i + 1]);
        }
        // Caps.
        for (p, n) in [(a, -axis), (b, axis)] {
            let c = self.vert(p, n, Vec2::ZERO, m, 0.0);
            let first = self.verts.len() as u32;
            for k in 0..sides {
                let t = k as f32 / sides as f32 * std::f32::consts::TAU;
                self.vert(
                    p + (side * t.cos() + up * t.sin()) * r,
                    n,
                    Vec2::ZERO,
                    m,
                    0.0,
                );
            }
            for k in 0..sides {
                let (i, j) = (first + k, first + (k + 1) % sides);
                if n.dot(axis) > 0.0 {
                    self.indices.extend_from_slice(&[c, i, j]);
                } else {
                    self.indices.extend_from_slice(&[c, j, i]);
                }
            }
        }
    }

    /// Every point marked as a spot that will not work (a ghost shows it red).
    pub fn mark_bad(&mut self) {
        for v in &mut self.verts {
            v.ao = 2.0;
        }
    }

    /// A ball of plain color: `hue` 0 to 1, `value` its brightness (over 1: grey).
    /// A small glowing ball (a firefly), `bright` 0 to 1.
    pub fn glow_sphere(&mut self, c: Vec3, r: f32, bright: f32) {
        let start = self.verts.len();
        self.tinted_sphere(c, r, 0.0, 0.0);
        for v in &mut self.verts[start..] {
            v.uv = [bright, 0.0];
            v.mat = mat::FIREFLY;
        }
    }

    pub fn tinted_sphere(&mut self, c: Vec3, r: f32, hue: f32, value: f32) {
        self.blob(c, Vec3::splat(r), glam::Quat::IDENTITY, 0.0, 0, hue, value);
    }

    /// A lumpy ball of plain color, stretched by `radii` and turned by `rot`.
    #[allow(clippy::too_many_arguments)]
    pub fn blob(
        &mut self,
        c: Vec3,
        radii: Vec3,
        rot: glam::Quat,
        lumpy: f32,
        seed: u32,
        hue: f32,
        value: f32,
    ) {
        let (rings, segs) = (8u32, 12u32);
        let base = self.verts.len() as u32;
        let h = |k: u32| pyrenity_sim::rng::hash01(seed, k);
        for i in 0..=rings {
            let phi = i as f32 / rings as f32 * std::f32::consts::PI;
            for j in 0..=segs {
                let th = j as f32 / segs as f32 * std::f32::consts::TAU;
                let n = Vec3::new(phi.sin() * th.cos(), phi.cos(), phi.sin() * th.sin());
                // Seam points match, so the ball stays closed.
                let jj = if j == segs { 0 } else { j };
                let ii = if i == 0 || i == rings { 0 } else { i * 31 + jj };
                let bump = 1.0 + lumpy * (h(ii) - 0.5);
                let p = c + rot * (n * radii * bump);
                let nn = rot * (n / radii).normalize();
                self.vert(p, nn, Vec2::new(hue, value), mat::TINT, 0.0);
            }
        }
        for i in 0..rings {
            for j in 0..segs {
                let a = base + i * (segs + 1) + j;
                let b = a + segs + 1;
                self.indices
                    .extend_from_slice(&[a, a + 1, b + 1, a, b + 1, b]);
            }
        }
    }

    /// A box of plain color, turned by `rot` about its center.
    pub fn tinted_box(&mut self, c: Vec3, half: Vec3, rot: glam::Quat, hue: f32, value: f32) {
        let base = self.verts.len();
        self.cuboid(-half, half, mat::TINT);
        for v in &mut self.verts[base..] {
            let p = c + rot * Vec3::from(v.pos);
            v.pos = p.into();
            v.normal = (rot * Vec3::from(v.normal)).into();
            v.uv = [hue, value];
        }
    }

    /// A cone standing on `base`, pointing up.
    pub fn cone(&mut self, base: Vec3, r: f32, h: f32, sides: u32, m: f32) {
        let tip = base + Vec3::Y * h;
        let start = self.verts.len() as u32;
        let slope = r / h;
        for k in 0..=sides {
            let t = k as f32 / sides as f32 * std::f32::consts::TAU;
            let out = Vec3::new(t.cos(), 0.0, t.sin());
            let n = (out + Vec3::Y * slope).normalize();
            self.vert(
                base + out * r,
                n,
                Vec2::new(k as f32 / sides as f32, 0.0),
                m,
                0.0,
            );
            self.vert(tip, n, Vec2::new(k as f32 / sides as f32, 1.0), m, 0.0);
        }
        for k in 0..sides {
            let i = start + k * 2;
            self.indices
                .extend_from_slice(&[i, i + 1, i + 2, i + 2, i + 1, i + 3]);
        }
    }

    pub fn sphere(&mut self, c: Vec3, r: f32, m: f32) {
        let (rings, segs) = (8u32, 12u32);
        let base = self.verts.len() as u32;
        for i in 0..=rings {
            let phi = i as f32 / rings as f32 * std::f32::consts::PI;
            for j in 0..=segs {
                let th = j as f32 / segs as f32 * std::f32::consts::TAU;
                let n = Vec3::new(phi.sin() * th.cos(), phi.cos(), phi.sin() * th.sin());
                self.vert(c + n * r, n, Vec2::ZERO, m, 0.0);
            }
        }
        for i in 0..rings {
            for j in 0..segs {
                let a = base + i * (segs + 1) + j;
                let b = a + segs + 1;
                self.indices
                    .extend_from_slice(&[a, a + 1, b + 1, a, b + 1, b]);
            }
        }
    }
}

/// Wall where the chimney breast stands.
pub const WALL_Z: f32 = -0.62;
const BREAST_HALF_W: f32 = 1.0;
const CEILING: f32 = 2.7;
const ROOM_HALF_W: f32 = 3.4;
const ROOM_FRONT: f32 = 5.0;
pub const MANTEL_Y: f32 = 1.04;
/// Firebox inside height, above the opening.
const BOX_TOP: f32 = 0.98;

pub fn room() -> Mesh {
    let mut m = Mesh::default();
    let v = Vec3::new;
    let f = ROOM_FLOOR;

    // Floor, back wall and side walls.
    m.quad_uv(
        [
            v(-ROOM_HALF_W, f, ROOM_FRONT),
            v(ROOM_HALF_W, f, ROOM_FRONT),
            v(ROOM_HALF_W, f, WALL_Z),
            v(-ROOM_HALF_W, f, WALL_Z),
        ],
        [Vec2::ZERO; 4],
        mat::FLOOR,
    );
    m.quad(
        [
            v(-ROOM_HALF_W, f, WALL_Z),
            v(ROOM_HALF_W, f, WALL_Z),
            v(ROOM_HALF_W, CEILING, WALL_Z),
            v(-ROOM_HALF_W, CEILING, WALL_Z),
        ],
        mat::PLASTER,
    );
    for s in [-1.0f32, 1.0] {
        let x = s * ROOM_HALF_W;
        let mut c = [
            v(x, f, ROOM_FRONT),
            v(x, f, WALL_Z),
            v(x, CEILING, WALL_Z),
            v(x, CEILING, ROOM_FRONT),
        ];
        if s > 0.0 {
            c.reverse();
        }
        m.quad(c, mat::PLASTER);
    }
    // Skirting along the back wall either side of the breast.
    for s in [-1.0f32, 1.0] {
        let (x0, x1) = if s < 0.0 {
            (-ROOM_HALF_W, -BREAST_HALF_W)
        } else {
            (BREAST_HALF_W, ROOM_HALF_W)
        };
        m.cuboid(v(x0, f, WALL_Z), v(x1, f + 0.12, WALL_Z + 0.018), mat::TRIM);
    }

    // Chimney breast front, around the opening. Plaster, with a brick surround.
    let bw = BREAST_HALF_W;
    let ow = FRONT_HALF_W;
    let oh = OPENING_H;
    let sw = ow + 0.24;
    let st = MANTEL_Y;
    // Plaster outside the surround.
    m.quad(
        [
            v(-bw, f, 0.0),
            v(-sw, f, 0.0),
            v(-sw, CEILING, 0.0),
            v(-bw, CEILING, 0.0),
        ],
        mat::PLASTER,
    );
    m.quad(
        [
            v(sw, f, 0.0),
            v(bw, f, 0.0),
            v(bw, CEILING, 0.0),
            v(sw, CEILING, 0.0),
        ],
        mat::PLASTER,
    );
    m.quad(
        [
            v(-sw, st, 0.0),
            v(sw, st, 0.0),
            v(sw, CEILING, 0.0),
            v(-sw, CEILING, 0.0),
        ],
        mat::PLASTER,
    );
    // Fix the winding of those three to face +z.
    let n = m.verts.len();
    for vert in &mut m.verts[n - 12..] {
        vert.normal = [0.0, 0.0, 1.0];
    }
    fix_winding(&mut m, n - 12);
    // Brick surround: a little proud of the breast.
    let sz = 0.03;
    m.cuboid(v(-sw, 0.0, 0.0), v(-ow, st, sz), mat::BRICK);
    m.cuboid(v(ow, 0.0, 0.0), v(sw, st, sz), mat::BRICK);
    m.cuboid(v(-ow, oh, 0.0), v(ow, st, sz), mat::BRICK);
    // Breast sides.
    for s in [-1.0f32, 1.0] {
        let x = s * bw;
        let mut c = [
            v(x, f, 0.0),
            v(x, f, WALL_Z),
            v(x, CEILING, WALL_Z),
            v(x, CEILING, 0.0),
        ];
        if s < 0.0 {
            c.reverse();
        }
        m.quad(c, mat::PLASTER);
    }

    // Mantel shelf and its brackets.
    let mw = sw + 0.12;
    m.rounded_box(
        v(-mw, st, -0.02),
        v(mw, st + 0.085, 0.21),
        0.012,
        mat::MANTEL,
    );
    for s in [-1.0f32, 1.0] {
        let x = s * (sw - 0.06);
        m.rounded_box(
            v(x - 0.045, st - 0.16, sz),
            v(x + 0.045, st, 0.15),
            0.01,
            mat::MANTEL,
        );
    }

    // Raised hearth slab.
    m.rounded_box(
        v(-HEARTH_HALF_W, f - 0.01, -0.02),
        v(HEARTH_HALF_W, 0.0, HEARTH_REACH),
        0.008,
        mat::HEARTH,
    );

    // Firebox: floor, back, splayed sides, lintel underside and inside top.
    let bk = BACK_HALF_W;
    let d = DEPTH;
    m.quad(
        [
            v(-ow, 0.001, 0.0),
            v(ow, 0.001, 0.0),
            v(bk, 0.001, -d),
            v(-bk, 0.001, -d),
        ],
        mat::FIREBRICK,
    );
    m.quad(
        [
            v(-bk, 0.0, -d),
            v(bk, 0.0, -d),
            v(bk, BOX_TOP, -d),
            v(-bk, BOX_TOP, -d),
        ],
        mat::FIREBRICK,
    );
    // Left side faces +x into the box, right side faces -x.
    m.quad(
        [
            v(-ow, 0.0, 0.0),
            v(-bk, 0.0, -d),
            v(-bk, BOX_TOP, -d),
            v(-ow, BOX_TOP, 0.0),
        ],
        mat::FIREBRICK,
    );
    m.quad(
        [
            v(bk, 0.0, -d),
            v(ow, 0.0, 0.0),
            v(ow, BOX_TOP, 0.0),
            v(bk, BOX_TOP, -d),
        ],
        mat::FIREBRICK,
    );
    // Under the lintel and up into the throat.
    m.quad(
        [
            v(-ow, oh, 0.0),
            v(ow, oh, 0.0),
            v(ow, oh, -0.08),
            v(-ow, oh, -0.08),
        ],
        mat::BRICK,
    );
    m.quad(
        [
            v(-ow, oh, -0.08),
            v(ow, oh, -0.08),
            v(ow, BOX_TOP, -0.08),
            v(-ow, BOX_TOP, -0.08),
        ],
        mat::THROAT,
    );
    m.quad(
        [
            v(-ow, BOX_TOP, -0.08),
            v(ow, BOX_TOP, -0.08),
            v(bk, BOX_TOP, -d),
            v(-bk, BOX_TOP, -d),
        ],
        mat::THROAT,
    );

    grate(&mut m);
    tools(&mut m);
    basket(&mut m);
    rug(&mut m);
    m
}

/// Rewinds the quads from vertex `from` so each faces the way its stored normal says.
fn fix_winding(m: &mut Mesh, from: usize) {
    let start = m.indices.len() - (m.verts.len() - from) / 4 * 6;
    for tri in m.indices[start..].chunks_mut(3) {
        let a = Vec3::from(m.verts[tri[0] as usize].pos);
        let b = Vec3::from(m.verts[tri[1] as usize].pos);
        let c = Vec3::from(m.verts[tri[2] as usize].pos);
        let n = Vec3::from(m.verts[tri[0] as usize].normal);
        if (b - a).cross(c - a).dot(n) < 0.0 {
            tri.swap(1, 2);
        }
    }
}

fn grate(m: &mut Mesh) {
    let v = Vec3::new;
    let y = GRATE_Y;
    let r = 0.011;
    let n = 9;
    for i in 0..n {
        let x = -GRATE_HALF_W + i as f32 / (n - 1) as f32 * GRATE_HALF_W * 2.0;
        // Bars run front to back, then turn up at the back.
        m.rod(
            v(x, y, GRATE_FRONT + 0.015),
            v(x, y, GRATE_BACK),
            r,
            6,
            mat::IRON,
        );
        m.rod(
            v(x, y, GRATE_BACK),
            v(x, y + 0.16, GRATE_BACK - 0.05),
            r,
            6,
            mat::IRON,
        );
    }
    m.rod(
        v(-GRATE_HALF_W - 0.02, GRATE_RAIL_Y, GRATE_FRONT),
        v(GRATE_HALF_W + 0.02, GRATE_RAIL_Y, GRATE_FRONT),
        0.014,
        8,
        mat::IRON,
    );
    m.rod(
        v(-GRATE_HALF_W - 0.02, y + 0.16, GRATE_BACK - 0.05),
        v(GRATE_HALF_W + 0.02, y + 0.16, GRATE_BACK - 0.05),
        0.012,
        8,
        mat::IRON,
    );
    // The iron lip under the front, keeping ash and sticks in.
    m.rounded_box(
        v(-GRATE_HALF_W - 0.02, 0.0, GRATE_FRONT + 0.016),
        v(GRATE_HALF_W + 0.02, y, GRATE_FRONT + 0.024),
        0.003,
        mat::IRON,
    );
    for z in [GRATE_FRONT - 0.09, GRATE_BACK + 0.09, GRATE_FRONT] {
        m.rod(
            v(-GRATE_HALF_W, y + 0.004, z),
            v(GRATE_HALF_W, y + 0.004, z),
            0.009,
            6,
            mat::IRON,
        );
    }
    for x in [-GRATE_HALF_W * 0.5, 0.0, GRATE_HALF_W * 0.5] {
        m.rod(
            v(x, y, GRATE_FRONT),
            v(x, GRATE_RAIL_Y, GRATE_FRONT),
            0.008,
            6,
            mat::IRON,
        );
    }
    for x in [-GRATE_HALF_W, GRATE_HALF_W] {
        m.rod(
            v(x, y, GRATE_FRONT),
            v(x, GRATE_RAIL_Y, GRATE_FRONT),
            0.01,
            6,
            mat::IRON,
        );
        for z in [GRATE_FRONT, GRATE_BACK] {
            m.rod(v(x, 0.0, z), v(x, y, z), 0.012, 6, mat::IRON);
        }
    }
    // Andirons: front posts with round tops.
    for s in [-1.0f32, 1.0] {
        let x = s * (GRATE_HALF_W + 0.05);
        let z = GRATE_FRONT + 0.04;
        m.rod(v(x, 0.0, z), v(x, 0.2, z), 0.016, 8, mat::IRON);
        m.sphere(v(x, 0.225, z), 0.032, mat::BRASS);
        m.rod(v(x - 0.04, 0.0, z), v(x + 0.04, 0.0, z), 0.02, 6, mat::IRON);
        m.rod(v(x, y, z), v(x, y, GRATE_BACK), 0.013, 6, mat::IRON);
    }
}

/// A stand of fire tools to the left of the hearth.
fn tools(m: &mut Mesh) {
    let v = Vec3::new;
    let base = v(-1.24, ROOM_FLOOR, 0.22);
    m.rod(base, base + v(0.0, 0.012, 0.0), 0.11, 16, mat::IRON);
    m.rod(base, base + v(0.0, 0.72, 0.0), 0.012, 8, mat::IRON);
    m.sphere(base + v(0.0, 0.74, 0.0), 0.025, mat::BRASS);
    m.rod(
        base + v(-0.08, 0.62, 0.0),
        base + v(0.08, 0.62, 0.0),
        0.008,
        6,
        mat::IRON,
    );
    for (i, x) in [-0.065f32, 0.0, 0.065].into_iter().enumerate() {
        let top = base + v(x, 0.62, 0.0);
        let bottom = base + v(x * 1.3, 0.06, 0.02);
        m.rod(bottom, top, 0.007, 6, mat::IRON);
        m.sphere(top + v(0.0, 0.03, 0.0), 0.016, mat::BRASS);
        match i {
            // Brush.
            0 => m.rounded_box(
                bottom - v(0.03, 0.04, 0.012),
                bottom + v(0.03, 0.04, 0.012),
                0.01,
                mat::WICKER,
            ),
            // Shovel.
            1 => m.rounded_box(
                bottom - v(0.045, 0.05, 0.004),
                bottom + v(0.045, 0.02, 0.004),
                0.003,
                mat::IRON,
            ),
            // Poker hook.
            _ => m.rod(bottom, bottom + v(0.03, -0.03, 0.0), 0.007, 6, mat::IRON),
        }
    }
}

/// A wicker basket to the right of the hearth (its logs are drawn as logs).
fn basket(m: &mut Mesh) {
    let c = BASKET;
    let (rx, rz, h) = (0.26, 0.19, 0.27);
    let sides = 28;
    let base = m.verts.len() as u32;
    let rings = 6;
    for i in 0..=rings {
        let t = i as f32 / rings as f32;
        let y = ROOM_FLOOR + t * h;
        let flare = 1.0 + 0.12 * t;
        for k in 0..=sides {
            let a = k as f32 / sides as f32 * std::f32::consts::TAU;
            let n = Vec3::new(a.cos() / rx, 0.0, a.sin() / rz).normalize();
            let p = Vec3::new(c.x + a.cos() * rx * flare, y, c.z + a.sin() * rz * flare);
            m.vert(
                p,
                n,
                Vec2::new(k as f32 / sides as f32 * 8.0, t * 3.0),
                mat::WICKER,
                0.0,
            );
        }
    }
    for i in 0..rings {
        for k in 0..sides {
            let a = base + i * (sides + 1) + k;
            let b = a + sides + 1;
            m.indices.extend_from_slice(&[a, b + 1, a + 1, a, b, b + 1]);
        }
    }
    // Inside wall, darker, and a floor.
    let inner = m.verts.len() as u32;
    for i in 0..=1 {
        let y = ROOM_FLOOR + 0.01 + i as f32 * (h - 0.01);
        let flare = 1.0 + 0.12 * i as f32;
        for k in 0..=sides {
            let a = k as f32 / sides as f32 * std::f32::consts::TAU;
            let n = -Vec3::new(a.cos(), 0.0, a.sin());
            let p = Vec3::new(
                c.x + a.cos() * (rx - 0.012) * flare,
                y,
                c.z + a.sin() * (rz - 0.012) * flare,
            );
            m.vert(
                p,
                n,
                Vec2::new(k as f32 / sides as f32 * 8.0, i as f32 * 3.0),
                mat::WICKER,
                0.6,
            );
        }
    }
    for k in 0..sides {
        let a = inner + k;
        let b = a + sides + 1;
        m.indices.extend_from_slice(&[a, a + 1, b + 1, a, b + 1, b]);
    }
    // Rim.
    m.rod(
        Vec3::new(c.x - rx * 1.12, ROOM_FLOOR + h, c.z),
        Vec3::new(c.x + rx * 1.12, ROOM_FLOOR + h, c.z),
        0.0,
        4,
        mat::WICKER,
    );
}

/// Where the log basket stands.
pub const BASKET: Vec3 = Vec3::new(1.36, ROOM_FLOOR, 0.3);

fn rug(m: &mut Mesh) {
    let y = ROOM_FLOOR + 0.008;
    let (x0, x1, z0, z1) = (-1.15, 1.15, 0.72, 2.5);
    let n = 24;
    let base = m.verts.len() as u32;
    // A slightly lumpy oval, flat on top with a soft edge.
    for i in 0..=n {
        for j in 0..=n {
            let u = i as f32 / n as f32;
            let w = j as f32 / n as f32;
            let p = Vec3::new(x0 + (x1 - x0) * u, y, z0 + (z1 - z0) * w);
            m.vert(p, Vec3::Y, Vec2::new(u, w), mat::RUG, 0.0);
        }
    }
    for i in 0..n {
        for j in 0..n {
            let a = base + i * (n + 1) + j;
            let b = a + n + 1;
            m.indices.extend_from_slice(&[a, a + 1, b + 1, a, b + 1, b]);
        }
    }
}

/// A marshmallow on a stick: the marshmallow at `at`, toasted `toast` and burning
/// `burning`, turned `turn` on the stick, which reaches back out to the viewer.
pub fn marshmallow(at: Vec3, toast: f32, burning: f32, turn: f32) -> Mesh {
    let mut m = Mesh::default();
    let dir = Vec3::new(0.18, 0.55, 1.0).normalize();
    m.rod(at - dir * 0.01, at + dir * 0.7, 0.0045, 6, mat::STICK);
    // The marshmallow: a soft puffy cylinder across the stick end, turning as it toasts.
    let start = m.verts.len();
    let side = dir.cross(Vec3::Y).normalize();
    let up = side.cross(dir).normalize();
    let spin = glam::Quat::from_axis_angle(dir, turn);
    let r = 0.016;
    let h = 0.032;
    let rings = 6;
    let segs = 14;
    for i in 0..=rings {
        let t = i as f32 / rings as f32;
        let a = (t - 0.5) * h;
        // Rounded ends.
        let squash = 1.0 - (2.0 * t - 1.0).powi(6) * 0.35;
        for j in 0..=segs {
            let th = j as f32 / segs as f32 * std::f32::consts::TAU;
            let radial = spin * (side * th.cos() + up * th.sin());
            let p = at + dir * a + radial * r * squash;
            let n = (radial + dir * (2.0 * t - 1.0) * 0.6).normalize();
            m.vert(p, n, Vec2::new(toast, burning), mat::MARSHMALLOW, 0.0);
        }
    }
    for i in 0..rings {
        for j in 0..segs {
            let a = (start + i * (segs + 1) + j) as u32;
            let b = a + segs as u32 + 1;
            m.indices.extend_from_slice(&[a, a + 1, b + 1, a, b + 1, b]);
        }
    }
    m
}

/// A bit of tinder at `pos`: crumpled newspaper, a pinecone, a curl of birch bark, torn
/// cardboard or a fire starter. `burnt` darkens it as it goes.
pub fn tinder(
    m: &mut Mesh,
    kind: pyrenity_sim::tinder::TinderKind,
    pos: Vec3,
    rot: glam::Quat,
    burnt: f32,
    seed: u32,
    scale: f32,
) {
    use pyrenity_sim::tinder::TinderKind as K;
    let s = kind.size() * scale;
    let dark = (1.0 - burnt * 0.9).max(0.05);
    match kind {
        K::Paper => m.blob(
            pos,
            Vec3::new(s * 0.5, s * 0.36, s * 0.45),
            rot,
            0.7,
            seed,
            0.1,
            1.0 + 0.82 * dark,
        ),
        K::Pinecone => {
            let r = rot * glam::Quat::from_rotation_z(1.4);
            m.blob(
                pos,
                Vec3::new(s * 0.36, s * 0.62, s * 0.36),
                r,
                0.5,
                seed,
                0.07,
                0.32 * dark,
            );
            for k in 0..10 {
                let a = k as f32 * 2.4;
                let y = (k as f32 / 9.0 - 0.5) * s * 0.9;
                let p = Vec3::new(a.cos() * s * 0.33, y, a.sin() * s * 0.33);
                m.blob(
                    pos + r * p,
                    Vec3::new(s * 0.12, s * 0.06, s * 0.12),
                    r,
                    0.3,
                    seed + k,
                    0.06,
                    0.38 * dark,
                );
            }
        }
        K::BirchBark => {
            // A curl: a few flattened pieces round a hollow.
            for k in 0..6 {
                let a = k as f32 / 6.0 * 4.6;
                let p = Vec3::new(0.0, a.sin() * s * 0.25, a.cos() * s * 0.25);
                let piece = glam::Quat::from_rotation_x(-a);
                m.tinted_box(
                    pos + rot * p,
                    Vec3::new(s * 0.5, s * 0.012, s * 0.15),
                    rot * piece,
                    0.1,
                    1.0 + 0.85 * dark,
                );
            }
        }
        K::Cardboard => {
            let tilt =
                glam::Quat::from_rotation_z(0.25 * (pyrenity_sim::rng::hash01(seed, 3) - 0.5));
            m.tinted_box(
                pos,
                Vec3::new(s * 0.55, s * 0.05, s * 0.4),
                rot * tilt,
                0.08,
                0.5 * dark,
            );
        }
        K::Starter => {
            m.tinted_box(pos, Vec3::splat(s * 0.45), rot, 0.06, 0.38 * dark);
        }
    }
}

/// The scene around the fire for a site.
pub fn scene(site: pyrenity_sim::site::Site) -> Mesh {
    match site {
        pyrenity_sim::site::Site::Hearth => room(),
        pyrenity_sim::site::Site::Castle => crate::castle::hall(),
        pyrenity_sim::site::Site::Campfire => outdoors(false),
        pyrenity_sim::site::Site::Beach => outdoors(true),
    }
}

/// Where spare wood waits at a site.
pub fn woodpile(site: pyrenity_sim::site::Site) -> Vec3 {
    match site {
        pyrenity_sim::site::Site::Hearth => BASKET,
        pyrenity_sim::site::Site::Castle => Vec3::new(2.1, -0.12, 0.5),
        pyrenity_sim::site::Site::Campfire | pyrenity_sim::site::Site::Beach => {
            Vec3::new(1.3, -0.06, -0.15)
        }
    }
}

/// Outdoors at night: a ring of stones on bare ground in a clearing (a log to sit on, a
/// stump, dark trees all around), or on the sand by the sea (driftwood, the water and a
/// far headland). The stars above.
pub fn outdoors(beach: bool) -> Mesh {
    use pyrenity_sim::rng::hash01;
    use pyrenity_sim::site::{BED_CENTER, RING_RADIUS};
    let mut m = Mesh::default();
    // Ground: rings out from the fire, gently rolling far off.
    let rings = 40u32;
    let segs = 48u32;
    let base = m.verts.len() as u32;
    for i in 0..=rings {
        let r = 12.0 * (i as f32 / rings as f32).powf(1.8);
        for j in 0..=segs {
            let a = j as f32 / segs as f32 * std::f32::consts::TAU;
            let x = BED_CENTER.x + a.cos() * r;
            let z = BED_CENTER.z + a.sin() * r;
            let roll = if r > 2.0 {
                ((x * 0.7).sin() * (z * 0.5).cos()) * 0.12 * ((r - 2.0) / 4.0).min(1.0)
            } else {
                0.0
            };
            // The beach slopes gently down to the water, behind the fire.
            let shore = if beach {
                ((-(z + 0.2) - 2.0) * 0.08).max(0.0)
            } else {
                0.0
            };
            m.vert(
                Vec3::new(
                    x,
                    roll * if beach { 0.4 } else { 1.0 } - shore - 0.0005
                        + pyrenity_sim::site::Site::Campfire.ground_y(x, z),
                    z,
                ),
                Vec3::Y,
                Vec2::new(x, z),
                if beach { mat::SAND } else { mat::GROUND },
                0.0,
            );
        }
    }
    for i in 0..rings {
        for j in 0..segs {
            let a = base + i * (segs + 1) + j;
            let b = a + segs + 1;
            m.indices.extend_from_slice(&[a, b, b + 1, a, b + 1, a + 1]);
        }
    }
    // The ring of stones.
    let n = 16;
    for k in 0..n {
        let a = k as f32 / n as f32 * std::f32::consts::TAU + 0.1 * hash01(k, 1);
        let d = Vec3::new(a.cos(), 0.0, a.sin());
        let size = 0.065 + 0.03 * hash01(k, 2);
        let c = BED_CENTER + d * (RING_RADIUS + 0.01 * hash01(k, 3)) + Vec3::Y * size * 0.45;
        let rot = glam::Quat::from_rotation_y(a + hash01(k, 4))
            * glam::Quat::from_rotation_x(0.3 * (hash01(k, 5) - 0.5));
        let start = m.verts.len();
        m.blob(
            c,
            Vec3::new(size * 1.25, size * 0.8, size),
            rot,
            0.12,
            k + 40,
            0.0,
            0.0,
        );
        for v in &mut m.verts[start..] {
            v.mat = mat::STONE;
        }
    }
    if beach {
        beach_things(&mut m);
        sky(&mut m);
        return m;
    }
    // A fallen log to sit on, to the left, and a stump to the right.
    m.rod(
        Vec3::new(-1.55, 0.13, -0.75),
        Vec3::new(-1.15, 0.13, 0.45),
        0.13,
        14,
        mat::BARK,
    );
    m.rod(
        Vec3::new(1.05, -0.02, 0.55),
        Vec3::new(1.05, 0.32, 0.55),
        0.17,
        14,
        mat::BARK,
    );
    // Trees all around, dark against the stars.
    for k in 0..80u32 {
        let a = k as f32 / 80.0 * std::f32::consts::TAU + 0.08 * hash01(k, 7);
        // Thinner in front, where the view looks out; thicker behind the fire.
        let r = 3.6 + 5.5 * hash01(k, 8) + if a.sin() > 0.3 { 2.0 } else { 0.0 };
        let p = Vec3::new(BED_CENTER.x + a.cos() * r, 0.0, BED_CENTER.z + a.sin() * r);
        let h = 4.5 + 4.0 * hash01(k, 9);
        let w = h * (0.22 + 0.06 * hash01(k, 10));
        m.rod(p - Vec3::Y * 0.1, p + Vec3::Y * h * 0.3, 0.12, 6, mat::BARK);
        for t in 0..3 {
            let y = h * (0.18 + 0.27 * t as f32);
            let wt = w * (1.0 - 0.27 * t as f32);
            m.cone(p + Vec3::Y * y, wt, h * 0.42, 9, mat::TREE);
        }
    }
    sky(&mut m);
    m
}

/// Driftwood to sit on, the sea behind the fire with a far headland.
fn beach_things(m: &mut Mesh) {
    m.rod(
        Vec3::new(-1.6, 0.1, -0.55),
        Vec3::new(-1.05, 0.12, 0.5),
        0.11,
        12,
        mat::DRIFT,
    );
    m.rod(
        Vec3::new(1.2, 0.06, 0.7),
        Vec3::new(1.75, 0.08, -0.1),
        0.07,
        10,
        mat::DRIFT,
    );
    // The sea: a wide plane out to the horizon, the shore line along its edge.
    let base = m.verts.len() as u32;
    let (near, far) = (-5.6f32, -60.0f32);
    for (x, z) in [(-60.0, near), (60.0, near), (60.0, far), (-60.0, far)] {
        m.vert(
            Vec3::new(x, -0.3, z),
            Vec3::Y,
            Vec2::new(x, z),
            mat::SEA,
            0.0,
        );
    }
    m.indices
        .extend_from_slice(&[base, base + 2, base + 1, base, base + 3, base + 2]);
    // A headland far off, dark against the sky.
    for k in 0..7 {
        let x = -26.0 + k as f32 * 3.2;
        m.cone(
            Vec3::new(x, -0.3, -45.0 + k as f32 * 1.5),
            5.0,
            2.5 + (k % 3) as f32,
            10,
            mat::TREE,
        );
    }
}

/// The sky: a dome of night, with stars and the moon.
fn sky(m: &mut Mesh) {
    let rings = 12u32;
    let segs = 32u32;
    let base = m.verts.len() as u32;
    for i in 0..=rings {
        let phi = i as f32 / rings as f32 * std::f32::consts::FRAC_PI_2 * 1.08;
        for j in 0..=segs {
            let th = j as f32 / segs as f32 * std::f32::consts::TAU;
            let dir = Vec3::new(phi.sin() * th.cos(), phi.cos(), phi.sin() * th.sin());
            m.vert(dir * 40.0, -dir, Vec2::ZERO, mat::SKY, 0.0);
        }
    }
    for i in 0..rings {
        for j in 0..segs {
            let a = base + i * (segs + 1) + j;
            let b = a + segs + 1;
            m.indices.extend_from_slice(&[a, a + 1, b + 1, a, b + 1, b]);
        }
    }
}
