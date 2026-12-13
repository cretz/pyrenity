//! A sheet of paper in the fire: a photo or a note. It drapes over the logs like thin
//! card, browns ahead of the flame, burns with a creeping front, curls as it chars, glows
//! at its edges and crumbles away into floating ash.

use glam::{Quat, Vec2, Vec3};

use crate::air::Air;
use crate::burn::Event;
use crate::hearth::AMBIENT_C;
use crate::log::Log;
use crate::rng::{Rng, hash01};

/// Particles across and down the sheet.
pub const PX: usize = 13;
pub const PY: usize = 10;
/// Burn cells across and down (finer than the particles, for a detailed front).
pub const BX: usize = 48;
pub const BY: usize = 36;

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum SheetKind {
    /// A photo, picture side up. `image` names which uploaded picture it shows.
    Photo { image: u32 },
    /// A handwritten note. `note` names which text it shows.
    Note { note: u32 },
}

/// Burn state of one patch of paper.
#[derive(Clone, Copy, Debug, Default, serde::Serialize, serde::Deserialize)]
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

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct Sheet {
    pub id: u32,
    pub kind: SheetKind,
    /// Size in meters (width, height).
    pub size: Vec2,
    pub pos: Vec<Vec3>,
    /// The card's middle and how it lies.
    pub center: Vec3,
    pub rot: Quat,
    /// Falling speed, meters per second.
    speed: f32,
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
            pos,
            center,
            rot,
            speed: 0.0,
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

    /// Where it would rest, as a stiff card: a plane through the high points of what is
    /// under it (height of its middle, and how it is tipped).
    fn rest_pose(&self, support: &Support) -> (f32, Quat) {
        // Where it would rest: a plane through the top of what is under its footprint.
        let yaw = {
            let a = self.rot * Vec3::X;
            (-a.z).atan2(a.x)
        };
        let flat = Quat::from_rotation_y(yaw);
        let (hx, hz) = (self.size.x * 0.5, self.size.y * 0.5);
        let mut samples = Vec::with_capacity(25);
        for j in 0..5 {
            for i in 0..5 {
                let u = (i as f32 / 4.0 - 0.5) * 2.0;
                let v = (j as f32 / 4.0 - 0.5) * 2.0;
                let w = self.center + flat * Vec3::new(u * hx, 0.0, v * hz);
                let (h, _) = support.at(w.x, w.z);
                samples.push((u * hx, v * hz, h));
            }
        }
        // Least squares plane h = a + b x + c z in the sheet's own frame.
        let n = samples.len() as f32;
        let (mut sx, mut sz, mut sh, mut sxx, mut szz, mut sxh, mut szh) =
            (0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0);
        for &(x, z, h) in &samples {
            sx += x;
            sz += z;
            sh += h;
            sxx += x * x;
            szz += z * z;
            sxh += x * h;
            szh += z * h;
        }
        let mean_h = sh / n;
        // The grid is symmetric, so the slopes come apart.
        let slope_x = if sxx > 1e-6 {
            (sxh - sx * mean_h) / sxx
        } else {
            0.0
        };
        let slope_z = if szz > 1e-6 {
            (szh - sz * mean_h) / szz
        } else {
            0.0
        };
        // Not too steep: stiff paper on a pile lies across it, it does not slide down.
        let most = 0.6f32;
        let (slope_x, slope_z) = (slope_x.clamp(-most, most), slope_z.clamp(-most, most));
        // Lift the plane until nothing under it pokes through: it rests on the high
        // points.
        let mut lift = f32::MIN;
        for &(x, z, h) in &samples {
            lift = lift.max(h - (mean_h + slope_x * x + slope_z * z));
        }
        let rest_y = mean_h + lift + 0.004;
        let normal = flat * Vec3::new(-slope_x, 1.0, -slope_z).normalize();
        (rest_y, Quat::from_rotation_arc(Vec3::Y, normal) * flat)
    }

    /// Puts it straight down where it would rest, as for showing where it will lie.
    pub fn rest_now(&mut self, support: &Support, air: &Air) {
        self.center = support
            .site
            .clamp_xz(self.center, self.size.x.max(self.size.y) * 0.35);
        let (y, rot) = self.rest_pose(support);
        self.center.y = y;
        self.rot = rot;
        self.speed = 0.0;
        self.step_motion(support, air, 0.0);
    }

    /// How much of it still lies whole, 0 to 1: not burning, burnt through or gone.
    /// Flames under that part are held down by it.
    pub fn cover(&self) -> f32 {
        let whole = self
            .patches
            .iter()
            .filter(|p| !p.gone && p.burning <= 0.0 && p.char_ < 0.5)
            .count();
        whole as f32 / self.patches.len().max(1) as f32
    }

    /// Moves the sheet. Photo paper is stiff card: it does not drape or sag. It comes
    /// down and rests flat on the high points of what is under it, tipped a little to lie
    /// on them. Heat makes it buckle and blister in place, and where it chars it curls up
    /// and away from the burning edge. `dt` is real seconds.
    pub fn step_motion(&mut self, support: &Support, _air: &Air, dt: f32) {
        // It stays in the fire.
        let keep = self.center;
        self.center = support
            .site
            .clamp_xz(keep, self.size.x.max(self.size.y) * 0.35);
        self.center.y = keep.y;
        let (rest_y, target_rot) = self.rest_pose(support);
        // Comes down quickly (it is light), then rests.
        let fall = self.center.y - rest_y;
        if fall > 0.0 {
            self.speed = (self.speed + 4.0 * dt).min(1.2);
            self.center.y = (self.center.y - self.speed * dt).max(rest_y);
        } else {
            self.speed = 0.0;
            self.center.y += (rest_y - self.center.y) * (dt * 10.0).min(1.0);
        }
        let k = (dt * 6.0).min(1.0);
        self.rot = self.rot.slerp(target_rot, k);

        // The card, then how heat bends it.
        let up = self.rot * Vec3::Y;
        let mut charred = vec![0.0f32; PX * PY];
        let mut heated = vec![0.0f32; PX * PY];
        for j in 0..PY {
            for i in 0..PX {
                let bx = ((i as f32 / (PX - 1) as f32) * (BX - 1) as f32) as usize;
                let by = ((j as f32 / (PY - 1) as f32) * (BY - 1) as f32) as usize;
                let p = &self.patches[by * BX + bx];
                charred[j * PX + i] = p.char_;
                heated[j * PX + i] = if p.burning > 0.0 { 0.0 } else { p.scorch };
            }
        }
        let t = self.age;
        for j in 0..PY {
            for i in 0..PX {
                let k = j * PX + i;
                let u = i as f32 / (PX - 1) as f32 - 0.5;
                let v = j as f32 / (PY - 1) as f32 - 0.5;
                let local = Vec3::new(u * self.size.x, 0.0, v * self.size.y);
                let mut p = self.center + self.rot * local;
                // Heat buckles it: a slow, gentle warp, more where it is hotter.
                let h = heated[k];
                let warp = (u * 7.0 + hash01(self.seed, 3) * 6.0).sin()
                    * (v * 5.0 + hash01(self.seed, 4) * 6.0).cos();
                p += up * (h * h * 0.006 * warp + h * 0.002 * (t * 0.7 + u * 3.0).sin());
                // Charred paper curls up and in, away from the flame, and lifts as it
                // gets light.
                let c = charred[k];
                if c > 0.0 {
                    let out = (self.rot * Vec3::new(u, 0.0, v)).normalize_or_zero();
                    let edge = (u.abs().max(v.abs()) * 2.0).clamp(0.0, 1.0);
                    let curl = c.powf(1.5);
                    p += up * curl * (0.012 + 0.02 * edge);
                    p -= out * curl * curl * 0.012 * edge;
                }
                // Never into what it lies on.
                let (sh, _) = support.at(p.x, p.z);
                p.y = p.y.max(sh + 0.002);
                self.pos[k] = p;
            }
        }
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

/// The top surface of everything in the firebox, as heights on a grid: what paper (and
/// things set down) rests on. No overhangs, so nothing slips under the logs.
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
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
                let mut h = coal_top(x, z) + self.site.ground_y(x, z);
                let fb = self.site.firebox();
                let on_grate = fb.is_some_and(|f| {
                    x.abs() < f.grate_half_w + 0.02 && z < f.grate_front + 0.02 && z > f.grate_back
                });
                if let Some(f) = fb
                    && on_grate
                {
                    h = h.max(f.grate_y + 0.012);
                }
                // The grate's front rail: a lip that stops things sliding off the front.
                let on_rail = fb.is_some_and(|f| {
                    x.abs() < f.grate_half_w + 0.02 && (z - f.grate_front).abs() < 0.016
                });
                if let Some(f) = fb
                    && on_rail
                {
                    h = h.max(f.grate_y + 0.03);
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
