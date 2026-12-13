//! A piece of wood: its shape, where it is, and the burn state over its surface.
//!
//! A log's own frame has its length along +x, centered, and its cross section in the y z
//! plane. The surface is a grid of cells: `u` runs around the cross section's outline and
//! `v` along the length. The renderer draws the same outline from the same numbers.

use glam::{Quat, Vec2, Vec3};

use crate::rng::hash01;
use crate::wood::Wood;

/// A cross section.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Shape {
    /// A whole round of a trunk or branch.
    Round,
    /// A round split in half.
    Half,
    /// A round split in quarters.
    Quarter,
}

impl Shape {
    pub fn index(self) -> u32 {
        self as u32
    }

    pub fn name(self) -> &'static str {
        match self {
            Shape::Round => "round",
            Shape::Half => "half",
            Shape::Quarter => "quarter",
        }
    }

    pub fn from_name(s: &str) -> Option<Shape> {
        [Shape::Round, Shape::Half, Shape::Quarter]
            .into_iter()
            .find(|k| k.name() == s)
    }

    /// The bark arc's angle.
    pub fn arc(self) -> f32 {
        match self {
            Shape::Round => std::f32::consts::TAU,
            Shape::Half => std::f32::consts::PI,
            Shape::Quarter => std::f32::consts::FRAC_PI_2,
        }
    }

    /// The share of the outline (unit radius) that is bark.
    pub fn bark_share(self) -> f32 {
        let arc = self.arc();
        let flat = match self {
            Shape::Round => 0.0,
            Shape::Half => 2.0,
            Shape::Quarter => 2.0,
        };
        arc / (arc + flat)
    }
}

/// Per-log variety in the outline: a lumpy, slightly tapered, slightly bent trunk.
#[derive(Clone, Copy, Debug, serde::Serialize, serde::Deserialize)]
pub struct Form {
    /// Radius wobble: amplitude and phase of the 2nd and 3rd harmonics around.
    pub lumps: [f32; 4],
    /// Radius change from one end to the other, as a fraction.
    pub taper: f32,
    /// Sideways bow at the middle, in radii.
    pub bend: f32,
}

impl Form {
    pub fn from_seed(seed: u32) -> Form {
        let h = |k| hash01(seed, k);
        Form {
            lumps: [
                0.03 + 0.05 * h(1),
                h(2) * std::f32::consts::TAU,
                0.015 + 0.03 * h(3),
                h(4) * std::f32::consts::TAU,
            ],
            taper: (h(5) - 0.5) * 0.25,
            bend: (h(6) - 0.5) * 0.35,
        }
    }

    /// Bark radius multiplier at angle `a`.
    pub fn radius_at(&self, a: f32) -> f32 {
        1.0 + self.lumps[0] * (2.0 * a + self.lumps[1]).cos()
            + self.lumps[2] * (3.0 * a + self.lumps[3]).cos()
    }
}

/// A point on the unit outline at `u` in [0, 1): position, outward normal, and whether it
/// is bark. Splits have their flat faces after the bark arc.
pub fn outline(shape: Shape, form: &Form, u: f32) -> (Vec2, Vec2, bool) {
    let u = u.rem_euclid(1.0);
    let arc = shape.arc();
    let share = shape.bark_share();
    if shape == Shape::Round || u < share {
        let a = u / share * arc;
        let r = form.radius_at(a);
        // Normal from the lumpy radius: derivative of r along a.
        let dr = -2.0 * form.lumps[0] * (2.0 * a + form.lumps[1]).sin()
            - 3.0 * form.lumps[2] * (3.0 * a + form.lumps[3]).sin();
        let (s, c) = a.sin_cos();
        let p = Vec2::new(c, s) * r;
        let t = Vec2::new(-s, c) * r + Vec2::new(c, s) * dr;
        let n = Vec2::new(t.y, -t.x).normalize_or(Vec2::new(c, s));
        return (p, n, true);
    }
    // Flat faces, from the arc's end back to the start through the center.
    let f = (u - share) / (1.0 - share);
    let end_a = arc;
    let pe = Vec2::new(end_a.cos(), end_a.sin()) * form.radius_at(end_a);
    let ps = Vec2::new(1.0, 0.0) * form.radius_at(0.0);
    match shape {
        Shape::Half => {
            // One straight face from the end (-r, 0) to the start (r, 0), facing -y.
            let p = pe.lerp(ps, f);
            (p, Vec2::new(0.0, -1.0), false)
        }
        _ => {
            // Two faces: end to center facing -x, center to start facing -y.
            if f < 0.5 {
                let p = pe.lerp(Vec2::ZERO, f * 2.0);
                (p, Vec2::new(-1.0, 0.0), false)
            } else {
                let p = Vec2::ZERO.lerp(ps, (f - 0.5) * 2.0);
                (p, Vec2::new(0.0, -1.0), false)
            }
        }
    }
}

/// Burn state of one patch of a log's surface.
#[derive(Clone, Copy, Debug, Default, serde::Serialize, serde::Deserialize)]
pub struct Cell {
    /// Surface temperature, degrees C.
    pub t: f32,
    /// Water near the surface, kg per square meter.
    pub water: f32,
    /// Char layer thickness, meters.
    pub char_: f32,
    /// How far the surface has burned back, meters.
    pub lost: f32,
    /// Bark left, 0 to 1. Bark cells only.
    pub bark: f32,
    /// Burnable gas given off, kg per square meter per sim second.
    pub gas: f32,
    /// Whether that gas is burning as flame here, 0 to 1.
    pub flame: f32,
    /// Char burning as embers, kg per square meter per sim second.
    pub glow: f32,
    /// Ash on the surface, 0 to 1 (cooled, burned out char).
    pub ash: f32,
}

/// One piece of wood.
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct Log {
    pub id: u32,
    pub wood: Wood,
    pub shape: Shape,
    pub radius: f32,
    pub length: f32,
    pub form: Form,
    pub seed: u32,
    pub pos: Vec3,
    pub rot: Quat,
    /// Starting moisture as a fraction of dry mass.
    pub moisture: f32,
    pub nu: usize,
    pub nv: usize,
    pub cells: Vec<Cell>,
    /// Temperature deep inside, degrees C.
    pub core_t: f32,
    /// Which part of the original log this is: the v range it covers, for a log that
    /// broke in two. (0, 1) for a whole one.
    pub span: (f32, f32),
    /// Just set down somewhere new: its body should move there.
    pub placed: bool,
    /// Being carried: moved by hand, not by physics.
    pub held: bool,
}

/// Cells around a log.
pub const NU: usize = 24;
/// Cells along a log, at most.
pub const NV_MAX: usize = 24;
/// Cell length along a log, roughly.
pub const CELL_LEN: f32 = 0.035;

impl Log {
    pub fn new(
        id: u32,
        wood: Wood,
        shape: Shape,
        radius: f32,
        length: f32,
        seed: u32,
        moisture: f32,
    ) -> Log {
        // Kindling is thin, so fewer cells around and along do.
        let thin = radius < 0.04;
        let nu = if thin { 8 } else { NU };
        let nv = ((length / if thin { CELL_LEN * 2.0 } else { CELL_LEN }).round() as usize)
            .clamp(4, NV_MAX);
        let params = wood.params();
        let water = moisture * params.density * wet_depth(shape, radius);
        let share = shape.bark_share();
        let cells = (0..nu * nv)
            .map(|i| {
                let u = ((i % nu) as f32 + 0.5) / nu as f32;
                Cell {
                    t: crate::hearth::AMBIENT_C,
                    water,
                    bark: if shape == Shape::Round || u < share {
                        1.0
                    } else {
                        0.0
                    },
                    ..Default::default()
                }
            })
            .collect();
        Log {
            id,
            wood,
            shape,
            radius,
            length,
            form: Form::from_seed(seed),
            seed,
            pos: Vec3::ZERO,
            rot: Quat::IDENTITY,
            moisture,
            nu,
            nv,
            cells,
            core_t: crate::hearth::AMBIENT_C,
            span: (0.0, 1.0),
            placed: false,
            held: false,
        }
    }

    pub fn cell(&self, iu: usize, iv: usize) -> &Cell {
        &self.cells[iv * self.nu + iu]
    }

    /// The radius multiplier along the log from taper, at `v` in [0, 1].
    pub fn taper_at(&self, v: f32) -> f32 {
        1.0 + self.form.taper * (v - 0.5)
    }

    /// Local position and normal of the original (unburned) surface at (u, v).
    pub fn local_surface(&self, u: f32, v: f32) -> (Vec3, Vec3) {
        let (p, n, _) = outline(self.shape, &self.form, u);
        let r = self.radius * self.taper_at(v);
        let x = (v - 0.5) * self.length;
        // Bow: a gentle arc in local z, most at the middle.
        let bow = self.form.bend * self.radius * (1.0 - (2.0 * v - 1.0).powi(2));
        (
            Vec3::new(x, p.x * r, p.y * r + bow),
            Vec3::new(0.0, n.x, n.y),
        )
    }

    /// World position and normal of a cell's center, after burning back.
    pub fn cell_world(&self, iu: usize, iv: usize) -> (Vec3, Vec3) {
        let u = (iu as f32 + 0.5) / self.nu as f32;
        let v = (iv as f32 + 0.5) / self.nv as f32;
        let (p, n) = self.local_surface(u, v);
        let lost = self.cell(iu, iv).lost;
        let p = p - n * lost;
        (self.pos + self.rot * p, self.rot * n)
    }

    /// Area of one cell, square meters (original surface).
    pub fn cell_area(&self) -> f32 {
        let perimeter = self.radius
            * match self.shape {
                Shape::Round => std::f32::consts::TAU,
                Shape::Half => std::f32::consts::PI + 2.0,
                Shape::Quarter => std::f32::consts::FRAC_PI_2 + 2.0,
            };
        perimeter / self.nu as f32 * self.length / self.nv as f32
    }

    /// How deep a cell can burn before reaching the far side, meters.
    pub fn depth_capacity(&self) -> f32 {
        match self.shape {
            Shape::Round => self.radius,
            Shape::Half => self.radius * 0.55,
            Shape::Quarter => self.radius * 0.45,
        }
    }

    /// Fraction of the wood still there, 0 to 1.
    pub fn remaining(&self) -> f32 {
        let cap = self.depth_capacity();
        let lost: f32 = self.cells.iter().map(|c| c.lost).sum::<f32>() / self.cells.len() as f32;
        (1.0 - lost / cap).clamp(0.0, 1.0)
    }

    /// Dry mass in kg, roughly.
    pub fn mass(&self) -> f32 {
        let area = match self.shape {
            Shape::Round => std::f32::consts::PI,
            Shape::Half => std::f32::consts::FRAC_PI_2,
            Shape::Quarter => std::f32::consts::FRAC_PI_4,
        } * self.radius
            * self.radius;
        let r = self.remaining();
        area * self.length * self.wood.params().density * r * r.max(0.2)
    }

    /// The log's center of its axis in world space.
    pub fn center(&self) -> Vec3 {
        self.pos
    }

    /// If `p` is within `pad` of the log's (burned back) surface or inside it, where to
    /// push it to sit `pad` off the surface, and the surface's outward normal there.
    pub fn push_out(&self, p: Vec3, pad: f32) -> Option<(Vec3, Vec3)> {
        let inv = self.rot.inverse();
        let local = inv * (p - self.pos);
        let half = self.length * 0.5;
        if local.x.abs() > half + pad {
            return None;
        }
        let rough = self.radius * 1.4 + pad;
        if local.y * local.y + local.z * local.z > rough * rough * 4.0 {
            return None;
        }
        let v = (local.x / self.length + 0.5).clamp(0.0, 1.0);
        let vv = 2.0 * v - 1.0;
        let bow = self.form.bend * self.radius * (1.0 - vv * vv);
        let q = Vec2::new(local.y, local.z - bow);
        let r = self.radius * self.taper_at(v) * (0.55 + 0.45 * self.remaining());
        // The outline as a convex polygon, going round so outward is to the right.
        const N: usize = 18;
        let mut best_pen = f32::MAX;
        let mut best_n = Vec2::ZERO;
        let pt = |k: usize| outline(self.shape, &self.form, k as f32 / N as f32).0 * r;
        for k in 0..N {
            let a = pt(k);
            let b = pt((k + 1) % N);
            let e = b - a;
            if e.length_squared() < 1e-12 {
                continue;
            }
            let n = Vec2::new(e.y, -e.x).normalize();
            let dist = (q - a).dot(n);
            if dist > pad {
                return None;
            }
            let pen = pad - dist;
            if pen < best_pen {
                best_pen = pen;
                best_n = n;
            }
        }
        // Through an end instead, if that is the shorter way out.
        let end_pen = half + pad - local.x.abs();
        if end_pen < best_pen {
            let n = Vec3::new(local.x.signum(), 0.0, 0.0);
            let out = local + n * end_pen;
            return Some((self.pos + self.rot * out, self.rot * n));
        }
        let q2 = q + best_n * best_pen;
        let out = Vec3::new(local.x, q2.x, q2.y + bow);
        Some((
            self.pos + self.rot * out,
            self.rot * Vec3::new(0.0, best_n.x, best_n.y),
        ))
    }

    /// World direction of the log's length.
    pub fn axis(&self) -> Vec3 {
        self.rot * Vec3::X
    }
}

/// How deep the surface's water reservoir reaches, meters. Thin wood holds less.
pub fn wet_depth(shape: Shape, radius: f32) -> f32 {
    let cap = match shape {
        Shape::Round => radius,
        Shape::Half => radius * 0.55,
        Shape::Quarter => radius * 0.45,
    };
    (cap * 0.2).min(0.006)
}
