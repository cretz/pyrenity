//! Ready-made fire layouts.

use glam::{Quat, Vec3};

use crate::World;
use crate::hearth::{GRATE_BACK, GRATE_FRONT, GRATE_Y};
use crate::log::{Log, Shape};
use crate::tinder::TinderKind;
use crate::wood::Wood;

/// A way to build a fire. New ones only go at the end.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Layout {
    /// Two logs on the grate and one across them: the yule log look.
    Classic,
    Teepee,
    /// Logs stacked in a square, crossing each layer.
    Cabin,
    /// Sticks and splits leaning on a big back log.
    LeanTo,
    /// Logs pointing in to the middle like spokes.
    Star,
}

impl Layout {
    pub const ALL: [Layout; 5] = [
        Layout::Classic,
        Layout::Teepee,
        Layout::Cabin,
        Layout::LeanTo,
        Layout::Star,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Layout::Classic => "classic",
            Layout::Teepee => "teepee",
            Layout::Cabin => "cabin",
            Layout::LeanTo => "lean-to",
            Layout::Star => "star",
        }
    }

    pub fn from_name(s: &str) -> Option<Layout> {
        Layout::ALL.into_iter().find(|l| l.name() == s)
    }
}

/// Top of the grate bars.
const BAR: f32 = GRATE_Y + 0.012;
const MID_Z: f32 = (GRATE_FRONT + GRATE_BACK) * 0.5;

/// A log from point `a` to point `b`, turned `roll` around its length.
fn between(mut log: Log, a: Vec3, b: Vec3, roll: f32) -> Log {
    let d = (b - a).normalize();
    log.pos = (a + b) * 0.5;
    log.rot = Quat::from_rotation_arc(Vec3::X, d) * Quat::from_rotation_x(roll);
    log
}

/// A log lying level along direction `yaw` (0 is side to side), resting with its center
/// at `c`.
fn lying(mut log: Log, c: Vec3, yaw: f32, roll: f32) -> Log {
    log.pos = c;
    log.rot = Quat::from_rotation_y(yaw) * Quat::from_rotation_x(roll);
    log
}

impl World {
    fn new_log(&mut self, wood: Wood, shape: Shape, radius: f32, length: f32) -> Log {
        let id = self.take_id();
        let seed = self.rng.next_u64() as u32;
        let moisture = wood.params().moisture;
        Log::new(id, wood, shape, radius, length, seed, moisture)
    }

    /// Kindling is split softwood whatever the logs are, as people usually use.
    fn kindling(&mut self, wood: Wood, length: f32) -> Log {
        let wood = match wood {
            Wood::Pine | Wood::Cedar | Wood::Birch | Wood::Driftwood => wood,
            _ => Wood::Pine,
        };
        let r = self.rng.range(0.026, 0.036);
        let mut k = self.new_log(wood, Shape::Quarter, r, length);
        // Kindling is kept extra dry.
        let dry = 0.5;
        k.moisture *= dry;
        for c in &mut k.cells {
            c.water *= dry;
        }
        k
    }

    fn add_tinder(&mut self, kind: TinderKind, at: Vec3) {
        let id = self.take_id();
        let seed = self.rng.next_u64() as u32;
        self.tinder
            .push(crate::tinder::Tinder::new(id, kind, at, seed));
    }

    /// Builds a layout of `wood` on the grate (or the ground, outdoors), with tinder and
    /// kindling under it.
    fn build_on_grate(&mut self, layout: Layout, wood: Wood) {
        let c = Vec3::new(0.0, BAR, MID_Z);
        let roll = |w: &mut World| w.rng.range(0.0, std::f32::consts::TAU);
        match layout {
            Layout::Classic => {
                self.add_tinder(TinderKind::Paper, c + Vec3::new(-0.08, 0.035, 0.0));
                self.add_tinder(TinderKind::Paper, c + Vec3::new(0.07, 0.035, 0.02));
                self.add_tinder(TinderKind::Pinecone, c + Vec3::new(0.0, 0.03, -0.03));
                for i in 0..7 {
                    let x = -0.15 + i as f32 * 0.05;
                    let k = self.kindling(wood, 0.30);
                    let r = roll(self);
                    let a = Vec3::new(x, BAR + 0.01, GRATE_FRONT - 0.01);
                    let b = Vec3::new(x + 0.03, BAR + 0.09, GRATE_BACK + 0.03);
                    let k = between(k, a, b, r);
                    self.logs.push(k);
                }
                let r0 = 0.062;
                let r1 = 0.056;
                let r2 = 0.052;
                let front = self.new_log(wood, Shape::Round, r0, 0.46);
                let back = self.new_log(wood, Shape::Round, r1, 0.48);
                let top = self.new_log(wood, Shape::Half, r2 * 1.25, 0.42);
                let zf = GRATE_FRONT - 0.075;
                let zb = GRATE_BACK + 0.04;
                let rr = roll(self);
                self.logs
                    .push(lying(front, Vec3::new(0.0, BAR + r0, zf), 0.04, rr));
                let rr = roll(self);
                self.logs
                    .push(lying(back, Vec3::new(0.01, BAR + r1, zb), -0.05, rr));
                let d = (zf - zb) * 0.5;
                let up = ((r0 + r2).powi(2) - d * d).max(0.0).sqrt();
                // Bark up, flat side down, resting across the two.
                self.logs.push(lying(
                    top,
                    Vec3::new(0.0, BAR + (r0 + r1) * 0.5 + up - r2 * 0.25, (zf + zb) * 0.5),
                    0.08,
                    -std::f32::consts::FRAC_PI_2,
                ));
            }
            Layout::Teepee => {
                self.add_tinder(TinderKind::Paper, c + Vec3::new(0.0, 0.04, 0.0));
                self.add_tinder(TinderKind::BirchBark, c + Vec3::new(0.03, 0.02, 0.03));
                let apex = c + Vec3::new(0.0, 0.30, 0.0);
                for i in 0..8 {
                    let a = i as f32 / 8.0 * std::f32::consts::TAU;
                    let base = c + Vec3::new(a.cos() * 0.10, 0.0, a.sin() * 0.075);
                    let k = self.kindling(wood, 0.30);
                    let r = roll(self);
                    self.logs.push(between(k, base, apex - Vec3::Y * 0.02, r));
                }
                for i in 0..4 {
                    let a = (i as f32 + 0.5) / 4.0 * std::f32::consts::TAU;
                    let base = c + Vec3::new(a.cos() * 0.17, 0.02, a.sin() * 0.12);
                    let s = self.new_log(wood, Shape::Quarter, 0.075, 0.38);
                    let r = roll(self);
                    self.logs.push(between(s, base, apex + Vec3::Y * 0.04, r));
                }
            }
            Layout::Cabin => {
                self.add_tinder(TinderKind::Paper, c + Vec3::new(0.0, 0.04, 0.0));
                self.add_tinder(TinderKind::Pinecone, c + Vec3::new(0.04, 0.03, 0.02));
                for i in 0..4 {
                    let x = -0.05 + i as f32 * 0.033;
                    let k = self.kindling(wood, 0.24);
                    let r = roll(self);
                    let a = Vec3::new(x, BAR + 0.075, c.z + 0.11);
                    let b = Vec3::new(x + 0.01, BAR + 0.12, c.z - 0.11);
                    self.logs.push(between(k, a, b, r));
                }
                let r = 0.045;
                let mut y = BAR + r;
                for layer in 0..3 {
                    for side in [-1.0f32, 1.0] {
                        let log = self.new_log(wood, Shape::Round, r, 0.34);
                        let rr = roll(self);
                        let (pos, yaw) = if layer % 2 == 0 {
                            (Vec3::new(0.0, y, c.z + side * 0.10), 0.0)
                        } else {
                            (Vec3::new(side * 0.12, y, c.z), std::f32::consts::FRAC_PI_2)
                        };
                        self.logs.push(lying(log, pos, yaw, rr));
                    }
                    y += r * 1.9;
                }
            }
            Layout::LeanTo => {
                let back_r = 0.075;
                let back_z = GRATE_BACK + 0.06;
                let back = self.new_log(wood, Shape::Round, back_r, 0.52);
                let rr = roll(self);
                self.logs
                    .push(lying(back, Vec3::new(0.0, BAR + back_r, back_z), 0.0, rr));
                self.add_tinder(
                    TinderKind::Paper,
                    Vec3::new(-0.04, BAR + 0.035, back_z + 0.1),
                );
                self.add_tinder(
                    TinderKind::BirchBark,
                    Vec3::new(0.06, BAR + 0.025, back_z + 0.09),
                );
                let top = BAR + back_r * 2.0;
                for i in 0..6 {
                    let x = -0.15 + i as f32 * 0.06;
                    let k = self.kindling(wood, 0.26);
                    let r = roll(self);
                    let a = Vec3::new(x, BAR + 0.01, GRATE_FRONT - 0.02);
                    let b = Vec3::new(x, top + 0.01, back_z - 0.01);
                    self.logs.push(between(k, a, b, r));
                }
                for i in 0..3 {
                    let x = -0.12 + i as f32 * 0.12;
                    let s = self.new_log(wood, Shape::Half, 0.06, 0.30);
                    let r = roll(self);
                    let a = Vec3::new(x, BAR + 0.03, GRATE_FRONT - 0.01);
                    let b = Vec3::new(x, top + 0.05, back_z - 0.02);
                    self.logs.push(between(s, a, b, r));
                }
            }
            Layout::Star => {
                self.add_tinder(TinderKind::Paper, c + Vec3::new(0.0, 0.03, 0.0));
                self.add_tinder(TinderKind::Pinecone, c + Vec3::new(0.03, 0.03, 0.02));
                self.add_tinder(TinderKind::BirchBark, c + Vec3::new(-0.03, 0.02, -0.01));
                // Spokes from the sides and back, none toward the room.
                for i in 0..5 {
                    let a = std::f32::consts::PI * (1.15 + 0.175 * i as f32);
                    let dir = Vec3::new(a.cos(), 0.0, a.sin() * 0.55);
                    let r = 0.045;
                    let log = self.new_log(wood, Shape::Round, r, 0.26);
                    let inner = c + dir * 0.05 + Vec3::Y * (r + 0.02);
                    let outer = c + dir * 0.27 + Vec3::Y * r;
                    let rr = roll(self);
                    self.logs.push(between(log, outer, inner, rr));
                }
            }
        }
    }

    /// Builds a layout of `wood` where the fire is.
    pub fn build(&mut self, layout: Layout, wood: Wood) {
        let (logs, tinder) = (self.logs.len(), self.tinder.len());
        self.build_on_grate(layout, wood);
        if let Some(fb) = self.site.firebox()
            && self.site != crate::site::Site::Hearth
        {
            let dz = fb.center_z() - MID_Z;
            let dy = fb.grate_y - GRATE_Y;
            for l in &mut self.logs[logs..] {
                l.pos += Vec3::new(0.0, dy, dz);
            }
            for t in &mut self.tinder[tinder..] {
                t.pos += Vec3::new(0.0, dy, dz);
            }
        }
        if self.site.outdoors() {
            // No grate outdoors: the same layout, down on the ground.
            let drop = GRATE_Y + 0.012 - self.site.bed_y();
            for l in &mut self.logs[logs..] {
                l.pos.y -= drop;
            }
            for t in &mut self.tinder[tinder..] {
                t.pos.y -= drop;
            }
        }
    }
}
