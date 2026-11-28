//! A sheet of paper in the fire: a photo or a note. It drapes over the logs like thin
//! card, browns ahead of the flame, burns with a creeping front, curls as it chars, glows
//! at its edges and crumbles away into floating ash.

use glam::{Quat, Vec2, Vec3};

use crate::air::Air;
use crate::burn::Event;
use crate::hearth::{AMBIENT_C, GRATE_Y};
use crate::log::Log;
use crate::rng::{Rng, hash01};

/// Particles across and down the sheet.
pub const PX: usize = 13;
pub const PY: usize = 10;
/// Burn cells across and down (finer than the particles, for a detailed front).
pub const BX: usize = 48;
pub const BY: usize = 36;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SheetKind {
    /// A photo, picture side up. `image` names which uploaded picture it shows.
    Photo { image: u32 },
    /// A handwritten note. `note` names which text it shows.
    Note { note: u32 },
}

/// Burn state of one patch of paper.
#[derive(Clone, Copy, Debug, Default)]
pub struct Patch {
    /// Temperature, degrees C.
    pub t: f32,
    /// 0 fresh, rising through scorched (browning) to 1 burning.
    pub scorch: f32,
    /// Seconds spent burning so far; flames pass quickly.
    pub burning: f32,
    /// 0 to 1: how far it has gone to black char.
    pub char_: f32,
    /// Ember glow at its edges, 0 to 1.
    pub glow: f32,
    /// Gone: crumbled into ash flakes.
    pub gone: bool,
}

#[derive(Clone, Debug)]
pub struct Sheet {
    pub id: u32,
    pub kind: SheetKind,
    /// Size in meters (width, height).
    pub size: Vec2,
    pub pos: Vec<Vec3>,
    prev: Vec<Vec3>,
    /// Each point's last place outside all wood.
    ok: Vec<Vec3>,
    /// Share of the sheet resting on something, remembered a while.
    resting: f32,
    rest: f32,
    rest_y: f32,
    pub patches: Vec<Patch>,
    /// Per patch, a little randomness in how readily it catches, for a ragged front.
    grain: Vec<f32>,
    pub seed: u32,
    /// Seconds in the fire.
    pub age: f32,
}

const PAPER_LIGHTS: f32 = 240.0;
/// How long a patch flames, seconds.
const FLAME_SECS: f32 = 2.2;

impl Sheet {
    /// A sheet held level at `center`, turned `yaw` and tipped by `tilt`.
    pub fn new(id: u32, kind: SheetKind, size: Vec2, center: Vec3, rot: Quat, seed: u32) -> Sheet {
        let mut pos = Vec::with_capacity(PX * PY);
        for j in 0..PY {
            for i in 0..PX {
                let u = i as f32 / (PX - 1) as f32 - 0.5;
                let v = j as f32 / (PY - 1) as f32 - 0.5;
                pos.push(center + rot * Vec3::new(u * size.x, 0.0, v * size.y));
            }
        }
        let grain = (0..BX * BY)
            .map(|k| {
                let (x, y) = (k % BX, k / BX);
                // Coarse and fine variety, so the front wanders and frays.
                let coarse = hash01(seed ^ ((x / 6) as u32 * 7919 + (y / 6) as u32 * 104_729), 3);
                let fine = hash01(seed, k as u32);
                0.6 * coarse + 0.4 * fine
            })
            .collect();
        Sheet {
            id,
            kind,
            size,
            prev: pos.clone(),
            ok: pos.clone(),
            resting: 0.0,
            pos,
            rest: size.x / (PX - 1) as f32,
            rest_y: size.y / (PY - 1) as f32,
            patches: vec![
                Patch {
                    t: AMBIENT_C,
                    ..Default::default()
                };
                BX * BY
            ],
            grain,
            seed,
            age: 0.0,
        }
    }

    pub fn center(&self) -> Vec3 {
        self.pos.iter().copied().sum::<Vec3>() / self.pos.len() as f32
    }

    /// The sheet's surface point at (u, v) in [0, 1].
    pub fn point(&self, u: f32, v: f32) -> Vec3 {
        let fx = u.clamp(0.0, 1.0) * (PX - 1) as f32;
        let fy = v.clamp(0.0, 1.0) * (PY - 1) as f32;
        let (x0, y0) = ((fx as usize).min(PX - 2), (fy as usize).min(PY - 2));
        let (tx, ty) = (fx - x0 as f32, fy - y0 as f32);
        let p = |i: usize, j: usize| self.pos[j * PX + i];
        let a = p(x0, y0).lerp(p(x0 + 1, y0), tx);
        let b = p(x0, y0 + 1).lerp(p(x0 + 1, y0 + 1), tx);
        a.lerp(b, ty)
    }

    /// Whether every patch has crumbled.
    pub fn done(&self) -> bool {
        self.patches.iter().all(|p| p.gone)
    }

    /// How much of the sheet is gone, 0 to 1.
    pub fn gone_share(&self) -> f32 {
        self.patches.iter().filter(|p| p.gone).count() as f32 / self.patches.len() as f32
    }

    /// Lights a sheet at its nearest patch to `at`.
    pub fn light(&mut self, at: Vec3) {
        let mut best = (f32::MAX, 0);
        for k in 0..BX * BY {
            let (x, y) = (k % BX, k / BX);
            let p = self.point((x as f32 + 0.5) / BX as f32, (y as f32 + 0.5) / BY as f32);
            let d = (p - at).length_squared();
            if d < best.0 {
                best = (d, k);
            }
        }
        let p = &mut self.patches[best.1];
        p.t = 400.0;
        p.scorch = 1.0;
    }

    /// Moves the sheet: gravity, its stiffness, hot air lifting burned bits, and resting on
    /// logs and the grate. `dt` is real seconds.
    // Index loops read clearest here: each point is looked up in several arrays.
    #[allow(clippy::needless_range_loop)]
    pub fn step_motion(&mut self, support: &Support, air: &Air, dt: f32) {
        let g = Vec3::new(0.0, -9.8, 0.0);
        // How burned each particle's area is: char shrinks and lifts.
        let mut charred = vec![0.0f32; PX * PY];
        let mut heated = vec![0.0f32; PX * PY];
        let mut alive = [false; PX * PY];
        for j in 0..PY {
            for i in 0..PX {
                let bx = ((i as f32 / (PX - 1) as f32) * (BX - 1) as f32) as usize;
                let by = ((j as f32 / (PY - 1) as f32) * (BY - 1) as f32) as usize;
                let p = &self.patches[by * BX + bx];
                charred[j * PX + i] = p.char_;
                heated[j * PX + i] = if p.burning > 0.0 { 0.0 } else { p.scorch };
                alive[j * PX + i] = !p.gone;
            }
        }
        // Once mostly resting on something, paper settles: light, held by the air and the
        // rough wood, it drapes slowly instead of sliding off.
        let settled = self.resting > 0.3;
        let (keep, weight) = if settled { (0.6, 0.25) } else { (0.985, 1.0) };
        for k in 0..PX * PY {
            let p = self.pos[k];
            let v = (p - self.prev[k]) * keep;
            // Hot air under paper lifts it, burned paper most (it is light).
            let lift =
                ((air.temp_at(p) - 120.0) / 700.0).clamp(0.0, 1.0) * (1.0 + 2.8 * charred[k]);
            // Heated paper buckles: some spots push up, bubbling and warping before it
            // burns.
            let buckle = (hash01(self.seed, k as u32 + 500) - 0.35) * heated[k] * 1.5;
            let a = g * (1.0 - 0.5 * charred[k]) * weight + Vec3::Y * (lift + buckle) * weight;
            self.prev[k] = p;
            self.pos[k] = p + v + a * dt * dt;
        }
        let mut touching: Vec<Option<Vec3>> = vec![None; PX * PY];
        let mut resting = 0usize;
        let start = self.pos.clone();
        // Stiffness: keep neighbors at their (shrinking as it chars) spacing.
        for _ in 0..10 {
            for j in 0..PY {
                for i in 0..PX {
                    let k = j * PX + i;
                    for (di, dj, rest, stiff) in [
                        (1usize, 0usize, self.rest, 1.0f32),
                        (0, 1, self.rest_y, 1.0),
                        (
                            1,
                            1,
                            (self.rest * self.rest + self.rest_y * self.rest_y).sqrt(),
                            0.6,
                        ),
                        (2, 0, self.rest * 2.0, 0.25),
                        (0, 2, self.rest_y * 2.0, 0.25),
                    ] {
                        let (ni, nj) = (i + di, j + dj);
                        if ni >= PX || nj >= PY {
                            continue;
                        }
                        let n = nj * PX + ni;
                        if !alive[k] || !alive[n] {
                            continue;
                        }
                        let shrink = 1.0 - 0.18 * (charred[k] + charred[n]) * 0.5;
                        let d = self.pos[n] - self.pos[k];
                        let len = d.length().max(1e-6);
                        let diff = (len - rest * shrink) / len * 0.5 * stiff;
                        self.pos[k] += d * diff;
                        self.pos[n] -= d * diff;
                    }
                    // Diagonal the other way, for shear.
                    if i > 0 && j + 1 < PY {
                        let n = (j + 1) * PX + i - 1;
                        if alive[k] && alive[n] {
                            let rest = (self.rest * self.rest + self.rest_y * self.rest_y).sqrt();
                            let d = self.pos[n] - self.pos[k];
                            let len = d.length().max(1e-6);
                            let diff = (len - rest) / len * 0.3;
                            self.pos[k] += d * diff;
                            self.pos[n] -= d * diff;
                        }
                    }
                }
            }
            for k in 0..PX * PY {
                let (p, hit) = collide(self.pos[k], support);
                self.pos[k] = p;
                if hit.is_some() {
                    touching[k] = hit;
                }
            }
        }
        for k in 0..PX * PY {
            // Where logs meet, pushing out of one can push into the other: a point that
            // ended up inside wood goes back to where it was, so nothing passes through.
            self.ok[k] = self.pos[k];
            if touching[k].is_some() {
                resting += 1;
            }
            // Paper sticks where it touches: rough char and bark hold it. What it moved
            // along the surface this step is undone (friction), and it keeps no speed.
            if let Some(n) = touching[k] {
                let d = self.pos[k] - start[k];
                let along = d - n * d.dot(n);
                self.pos[k] -= along;
                self.prev[k] = self.pos[k];
            }
            // Never faster than a gentle fall.
            let v = self.pos[k] - self.prev[k];
            let most = 1.6 * dt;
            if v.length() > most {
                self.prev[k] = self.pos[k] - v.normalize() * most;
            }
        }
        let share = resting as f32 / (PX * PY) as f32;
        self.resting = if share > self.resting {
            share
        } else {
            self.resting * 0.98 + share * 0.02
        };
    }

    /// Heats, scorches, burns and crumbles the paper by `dt` sim seconds.
    pub fn step_burn(
        &mut self,
        air: &Air,
        dt: f32,
        rng: &mut Rng,
        events: &mut Vec<Event>,
        flakes: &mut Vec<Vec3>,
    ) {
        self.age += dt;
        let old: Vec<Patch> = self.patches.clone();
        for y in 0..BY {
            for x in 0..BX {
                let k = y * BX + x;
                if old[k].gone {
                    continue;
                }
                let u = (x as f32 + 0.5) / BX as f32;
                let v = (y as f32 + 0.5) / BY as f32;
                let at = self.point(u, v);
                let t_air = air.temp_at(at - Vec3::Y * 0.01);
                // Neighbors burning heat it fast: the front creeps across.
                let mut near = 0.0f32;
                for (dx, dy) in [
                    (-1i32, 0i32),
                    (1, 0),
                    (0, -1),
                    (0, 1),
                    (-1, -1),
                    (1, 1),
                    (-1, 1),
                    (1, -1),
                ] {
                    let (nx, ny) = (x as i32 + dx, y as i32 + dy);
                    if nx < 0 || ny < 0 || nx >= BX as i32 || ny >= BY as i32 {
                        continue;
                    }
                    let n = &old[ny as usize * BX + nx as usize];
                    if n.burning > 0.0 && n.burning < FLAME_SECS * 1.5 {
                        near += if dx != 0 && dy != 0 { 0.7 } else { 1.0 };
                    }
                    if n.glow > 0.3 {
                        near += 0.25 * n.glow;
                    }
                }
                let grain = self.grain[k];
                // Edges are thin and out in the flames: they catch first, and the fire
                // eats inward while the middle browns, bubbles and buckles.
                let in_from_edge = x.min(BX - 1 - x).min(y).min(BY - 1 - y) as f32;
                let edge = (1.0 - in_from_edge / 7.0).clamp(0.0, 1.0);
                let p = &mut self.patches[k];
                // The air warms paper slowly (it lies flat, picture side away from the
                // heat). Burning neighbors heat it fast, so a front creeps across.
                let target = t_air.max(AMBIENT_C) * (0.62 + 0.3 * edge);
                let rate = (0.045 + 0.055 * grain) * (0.4 + 0.6 * edge);
                p.t += (target - p.t) * (dt * rate).min(1.0) + near * (45.0 + 45.0 * grain) * dt;
                p.t = p.t.min(900.0);
                if p.burning <= 0.0 {
                    // Browning ahead of the flame, slowly, from well below burning.
                    p.scorch = (p.scorch + dt * ((p.t - 115.0) / 140.0).max(0.0) * 0.35).min(1.0);
                    if p.t > PAPER_LIGHTS + 40.0 * grain - 40.0 * edge || p.scorch >= 1.0 {
                        p.burning = dt;
                        p.scorch = 1.0;
                        if rng.chance(0.02) {
                            events.push(Event::Catch { at });
                        }
                    }
                } else {
                    p.burning += dt;
                    p.char_ = (p.burning / (FLAME_SECS * 1.2)).min(1.0);
                    // Embers creep along charred edges for a while, then die.
                    let since = p.burning - FLAME_SECS;
                    p.glow = if since < 0.0 {
                        0.8
                    } else {
                        (1.0 - since / (3.5 + 5.0 * grain)).max(0.0) * (0.4 + 0.6 * grain)
                    };
                    // Ash crumbles away a little after.
                    if since > 5.0 + 14.0 * grain && rng.chance(dt * 0.5) {
                        p.gone = true;
                        if rng.chance(0.35) {
                            flakes.push(at);
                        }
                    }
                }
            }
        }
    }

    /// Flame power of the paper burning now, watts, and where (one point per patch that
    /// is in flame).
    pub fn flames(&self) -> Vec<(Vec3, f32)> {
        let area = self.size.x * self.size.y / (BX * BY) as f32;
        let mut out = Vec::new();
        for y in 0..BY {
            for x in 0..BX {
                let p = &self.patches[y * BX + x];
                if p.burning > 0.0 && p.burning < FLAME_SECS && !p.gone {
                    let u = (x as f32 + 0.5) / BX as f32;
                    let v = (y as f32 + 0.5) / BY as f32;
                    // About 80 g of paper per square meter, burning off in FLAME_SECS.
                    let w = 0.08 * area / FLAME_SECS * 16.0e6;
                    out.push((self.point(u, v), w));
                }
            }
        }
        out
    }
}

/// Keeps a point on or above the top of the fire bed (logs, grate, coals) and inside the
/// firebox. Gives the normal of what it touched, if anything.
fn collide(mut p: Vec3, support: &Support) -> (Vec3, Option<Vec3>) {
    const PAD: f32 = 0.004;
    let mut normal = None;
    let (h, n) = support.at(p.x, p.z);
    if p.y < h + PAD {
        p.y = h + PAD;
        normal = Some(n);
    }
    if support.site == crate::site::Site::Campfire {
        // Inside the stones, and not off into the night sky.
        let q = support.site.clamp_xz(p, PAD);
        return (Vec3::new(q.x, p.y.min(1.2), q.z), normal);
    }
    if p.z < -crate::hearth::DEPTH + PAD {
        p.z = -crate::hearth::DEPTH + PAD;
    }
    let hw = crate::hearth::half_width_at(p.z) - PAD;
    p.x = p.x.clamp(-hw, hw);
    p.y = p.y.min(crate::hearth::OPENING_H + 0.1);
    // The front of the firebox: paper stays in the fire.
    if p.y < crate::hearth::OPENING_H {
        p.z = p.z.min(-0.01);
    }
    (p, normal)
}

/// The top surface of everything in the firebox, as heights on a grid: what paper (and
/// things set down) rests on. No overhangs, so nothing slips under the logs.
#[derive(Clone, Debug)]
pub struct Support {
    pub h: Vec<f32>,
    pub site: crate::site::Site,
}

pub const SX: usize = 60;
pub const SZ: usize = 54;
const S_MIN_X: f32 = -0.6;
const S_MIN_Z: f32 = -0.76;
const S_CELL: f32 = 0.02;

impl Default for Support {
    fn default() -> Support {
        Support {
            h: vec![0.0; SX * SZ],
            site: crate::site::Site::Hearth,
        }
    }
}

impl Support {
    /// Rebuilds from the logs, the grate and the coal bed.
    pub fn rebuild(&mut self, logs: &[Log], coal_top: impl Fn(f32, f32) -> f32) {
        for j in 0..SZ {
            for i in 0..SX {
                let x = S_MIN_X + i as f32 * S_CELL;
                let z = S_MIN_Z + j as f32 * S_CELL;
                let mut h = coal_top(x, z);
                let hearth = self.site == crate::site::Site::Hearth;
                let on_grate = hearth
                    && x.abs() < crate::hearth::GRATE_HALF_W + 0.02
                    && z < crate::hearth::GRATE_FRONT + 0.02
                    && z > crate::hearth::GRATE_BACK;
                if on_grate {
                    h = h.max(GRATE_Y + 0.012);
                }
                // The grate's front rail: a lip that stops things sliding off the front.
                let on_rail = hearth
                    && x.abs() < crate::hearth::GRATE_HALF_W + 0.02
                    && (z - crate::hearth::GRATE_FRONT).abs() < 0.016;
                if on_rail {
                    h = h.max(GRATE_Y + 0.03);
                }
                for log in logs {
                    let top = log.pos.y + log.radius * 1.3;
                    if top <= h {
                        continue;
                    }
                    // Down from just over the log to its surface.
                    let mut y = top;
                    while y > h {
                        if log.push_out(Vec3::new(x, y, z), 0.0).is_some() {
                            h = h.max(y);
                            break;
                        }
                        y -= 0.006;
                    }
                }
                self.h[j * SX + i] = h;
            }
        }
    }

    /// Height and surface normal at (x, z), smoothly between grid points.
    pub fn at(&self, x: f32, z: f32) -> (f32, Vec3) {
        let gx = ((x - S_MIN_X) / S_CELL).clamp(0.0, (SX - 1) as f32 - 0.001);
        let gz = ((z - S_MIN_Z) / S_CELL).clamp(0.0, (SZ - 1) as f32 - 0.001);
        let (i, j) = (gx as usize, gz as usize);
        let (tx, tz) = (gx - i as f32, gz - j as f32);
        let v = |a: usize, b: usize| self.h[b.min(SZ - 1) * SX + a.min(SX - 1)];
        let h00 = v(i, j);
        let h10 = v(i + 1, j);
        let h01 = v(i, j + 1);
        let h11 = v(i + 1, j + 1);
        let h = (h00 * (1.0 - tx) + h10 * tx) * (1.0 - tz) + (h01 * (1.0 - tx) + h11 * tx) * tz;
        let dx = ((h10 - h00) * (1.0 - tz) + (h11 - h01) * tz) / S_CELL;
        let dz = ((h01 - h00) * (1.0 - tx) + (h11 - h10) * tx) / S_CELL;
        (h, Vec3::new(-dx, 1.0, -dz).normalize())
    }
}
