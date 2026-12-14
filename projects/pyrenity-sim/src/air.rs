//! The air around the fire, coarse: how hot it is, how much oxygen it has, and how much
//! heat glows onto each spot. Hot gas rises in columns, spreads a little and cools; flames
//! use up oxygen that fresh air brings back in where the fire is open.
//!
//! This is the sim's air, cheap and steady at any time step. The flames you see are drawn
//! on the GPU from what this says.

use glam::Vec3;

use crate::hearth::AMBIENT_C;

/// The grid covers the firebox, and the wider ring of a campfire.
pub const NX: usize = 24;
pub const NY: usize = 22;
pub const NZ: usize = 22;
pub const CELL: f32 = 0.05;
pub const MIN: Vec3 = Vec3::new(-0.6, 0.0, -0.765);

/// Coarse radiant grid: 2 by 2 by 2 air cells each.
const RX: usize = NX / 2;
const RY: usize = NY / 2;
const RZ: usize = NZ / 2;

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct Air {
    /// Heat let into the air this tick by flames, watts per cell.
    pub heat_in: Vec<f32>,
    /// Oxygen used in each cell this tick, as heat released, watts.
    pub o2_use: Vec<f32>,
    /// Radiant power given off this tick, watts per coarse cell.
    pub glow_in: Vec<f32>,
    /// Glowing area behind that power, square meters per coarse cell.
    pub glow_area: Vec<f32>,
    /// How much of each cell solid wood fills, 0 to 1.
    pub occupied: Vec<f32>,
    /// Air temperature, degrees C.
    pub t: Vec<f32>,
    /// Oxygen, 1 is fresh air.
    pub o2: Vec<f32>,
    /// Upward speed, meters per second.
    pub up: Vec<f32>,
    /// Radiant heat arriving at each coarse cell center from each of the six axis
    /// directions (+x, -x, +y, -y, +z, -z), watts per square meter.
    radiant: Vec<[f32; 6]>,
    /// Damper opening, 0 to 1: how freely air goes up the chimney.
    pub draft: f32,
    /// Extra air blown in by the bellows: where and how hard (0 to 1).
    pub blow: Option<(Vec3, Vec3, f32)>,
    /// Seconds the bellows go on blowing.
    pub blow_left: f32,
    /// Out in the open: air comes in from every side, not just the firebox's front.
    pub open: bool,
}

pub fn idx(x: usize, y: usize, z: usize) -> usize {
    (y * NZ + z) * NX + x
}

fn ridx(x: usize, y: usize, z: usize) -> usize {
    (y * RZ + z) * RX + x
}

/// Air cell holding a point, clamped to the grid.
pub fn cell_of(p: Vec3) -> (usize, usize, usize) {
    let g = (p - MIN) / CELL;
    (
        (g.x.max(0.0) as usize).min(NX - 1),
        (g.y.max(0.0) as usize).min(NY - 1),
        (g.z.max(0.0) as usize).min(NZ - 1),
    )
}

pub fn cell_center(x: usize, y: usize, z: usize) -> Vec3 {
    MIN + (Vec3::new(x as f32, y as f32, z as f32) + 0.5) * CELL
}

/// Specific heat of air, J per kg K.
const C_AIR: f32 = 1005.0;
/// Heat released per kg of air used, J per kg.
const HEAT_PER_AIR: f32 = 3.0e6;
/// Air rising up each column with the fire out, kg per second.
const BASE_FLOW: f32 = 0.0008;

impl Default for Air {
    fn default() -> Air {
        let n = NX * NY * NZ;
        Air {
            heat_in: vec![0.0; n],
            o2_use: vec![0.0; n],
            glow_in: vec![0.0; RX * RY * RZ],
            glow_area: vec![0.0; RX * RY * RZ],
            occupied: vec![0.0; n],
            t: vec![AMBIENT_C; n],
            o2: vec![1.0; n],
            up: vec![0.0; n],
            radiant: vec![[0.0; 6]; RX * RY * RZ],
            draft: 0.7,
            blow: None,
            blow_left: 0.0,
            open: false,
        }
    }
}

impl Air {
    /// Starts a tick: clears what flames and embers put in.
    pub fn begin(&mut self) {
        self.heat_in.fill(0.0);
        self.o2_use.fill(0.0);
        self.glow_in.fill(0.0);
        self.glow_area.fill(0.0);
        self.occupied.fill(0.0);
    }

    /// Flame heat into the air at a point, watts.
    pub fn add_heat(&mut self, p: Vec3, watts: f32) {
        let (x, y, z) = cell_of(p);
        self.heat_in[idx(x, y, z)] += watts;
        self.o2_use[idx(x, y, z)] += watts;
    }

    /// A flame standing at a point, releasing `watts`: the heat goes into the air over the
    /// flame's height (taller for bigger flames) and a little to the sides.
    pub fn add_flame(&mut self, p: Vec3, watts: f32) {
        if watts <= 0.0 {
            return;
        }
        // Flame height from heat release (Heskestad's rule of thumb, kW in, m out).
        let len = (0.235 * (watts / 1000.0).powf(0.4)).clamp(0.03, 0.6);
        let steps = ((len / CELL).ceil() as usize).max(1);
        let wide = watts > 600.0;
        let per = watts / steps as f32;
        for k in 0..steps {
            let at = p + Vec3::Y * (k as f32 * CELL);
            if wide {
                self.add_heat(at, per * 0.5);
                for d in [Vec3::X, Vec3::NEG_X, Vec3::Z, Vec3::NEG_Z] {
                    self.add_heat(at + d * CELL, per * 0.125);
                }
            } else {
                self.add_heat(at, per);
            }
        }
    }

    /// Ember burning uses oxygen at a point (watts released).
    pub fn use_o2(&mut self, p: Vec3, watts: f32) {
        let (x, y, z) = cell_of(p);
        self.o2_use[idx(x, y, z)] += watts;
    }

    /// Heat glowing outward from a point, watts, from a glowing area in square meters.
    pub fn add_glow(&mut self, p: Vec3, watts: f32, area: f32) {
        let (x, y, z) = cell_of(p);
        let i = ridx(x / 2, y / 2, z / 2);
        self.glow_in[i] += watts;
        self.glow_area[i] += area;
    }

    /// Flame light and heat glowing out, watts. Flames glow at about 60 kW per square
    /// meter of flame.
    pub fn add_flame_glow(&mut self, p: Vec3, watts: f32) {
        self.add_glow(p, watts, watts / 60_000.0);
    }

    /// Solid wood at a point, as a share of the cell it is in.
    pub fn add_solid(&mut self, p: Vec3, share: f32) {
        let (x, y, z) = cell_of(p);
        let o = &mut self.occupied[idx(x, y, z)];
        *o = (*o + share).min(1.0);
    }

    /// Works out temperatures, oxygen and radiant heat from what was put in this tick.
    pub fn solve(&mut self) {
        let draft = 0.35 + 0.9 * self.draft;
        let n_col = NX * NZ;
        let mut heat = vec![0.0f32; n_col];
        let mut flow = vec![BASE_FLOW * draft; n_col];
        let mut oxy = vec![1.0f32; n_col];
        let mut next = vec![0.0f32; n_col];
        let blow = self.blow;
        for y in 0..NY {
            for z in 0..NZ {
                for x in 0..NX {
                    let c = z * NX + x;
                    let i = idx(x, y, z);
                    let occ = self.occupied[i];
                    // Fresh air comes in where the fire is open, more near the front
                    // and low down (all round, outdoors).
                    let zc = MIN.z + (z as f32 + 0.5) * CELL;
                    let front = if self.open {
                        1.0
                    } else {
                        ((zc + crate::hearth::DEPTH + 0.04) / (crate::hearth::DEPTH + 0.04))
                            .clamp(0.05, 1.0)
                    };
                    let low = 1.0 - (y as f32 / NY as f32);
                    let mut ent = (0.10 + 0.22 * front * low) * (1.0 - 0.85 * occ) * draft;
                    if let Some((at, dir, power)) = blow {
                        let p = cell_center(x, y, z);
                        let d = p - at;
                        let along = d.dot(dir);
                        let off = (d - dir * along).length();
                        if along > -0.02 && along < 0.45 && off < 0.04 + along * 0.25 {
                            let s = power * (1.0 - along / 0.45);
                            ent += 1.2 * s;
                            flow[c] += 0.004 * s;
                        }
                    }
                    oxy[c] += (1.0 - oxy[c]) * ent.min(1.0);
                    flow[c] += BASE_FLOW * 0.08 * ent;
                    // Flames burn what oxygen there is.
                    let used = self.o2_use[i] / (flow[c] * HEAT_PER_AIR);
                    oxy[c] = (oxy[c] - used).max(0.0);
                    heat[c] = heat[c] * 0.965 + self.heat_in[i];
                    // Hot columns pull in more air as they rise.
                    flow[c] += BASE_FLOW * 0.02 * (heat[c] / 40.0).sqrt();
                }
            }
            // Plumes widen a little as they go up.
            for z in 0..NZ {
                for x in 0..NX {
                    let c = z * NX + x;
                    let mut sum = heat[c] * 0.6;
                    let mut w = 0.6;
                    for (dx, dz) in [(-1i32, 0i32), (1, 0), (0, -1), (0, 1)] {
                        let (nx, nz) = (x as i32 + dx, z as i32 + dz);
                        if nx >= 0 && nz >= 0 && (nx as usize) < NX && (nz as usize) < NZ {
                            sum += heat[nz as usize * NX + nx as usize] * 0.1;
                            w += 0.1;
                        }
                    }
                    next[c] = sum / w;
                }
            }
            heat.copy_from_slice(&next);
            for z in 0..NZ {
                for x in 0..NX {
                    let c = z * NX + x;
                    let i = idx(x, y, z);
                    let t = AMBIENT_C + heat[c] / (flow[c] * C_AIR);
                    self.t[i] = t.min(1250.0);
                    self.o2[i] = oxy[c];
                    self.up[i] = 0.25 + 0.06 * (t - AMBIENT_C).max(0.0).sqrt();
                }
            }
        }
        self.solve_radiant();
    }

    fn solve_radiant(&mut self) {
        // A spot takes in glow from everything hot around it, by how much of its view each
        // takes up. Close glowing things can fill at most about half its view, so it can
        // never take in more than what is around it gives off.
        let mut sources = Vec::new();
        for y in 0..RY {
            for z in 0..RZ {
                for x in 0..RX {
                    let i = ridx(x, y, z);
                    let w = self.glow_in[i];
                    if w > 1.0 {
                        let p = MIN + (Vec3::new(x as f32, y as f32, z as f32) + 0.5) * CELL * 2.0;
                        sources.push((p, w, self.glow_area[i].max(1e-6)));
                    }
                }
            }
        }
        let inv_pi = 1.0 / std::f32::consts::PI;
        const MAX_VIEW: f32 = 0.6;
        for y in 0..RY {
            for z in 0..RZ {
                for x in 0..RX {
                    let p = MIN + (Vec3::new(x as f32, y as f32, z as f32) + 0.5) * CELL * 2.0;
                    let mut e = [0.0f32; 6];
                    let mut view = [0.0f32; 6];
                    for &(s, w, a) in &sources {
                        let off = s - p;
                        let d2 = off.length_squared();
                        let glow = w / a;
                        if d2 < 0.05 * 0.05 {
                            // In the same spot: glow from all around.
                            let f = (a * 0.25 * inv_pi / (0.07 * 0.07)).min(MAX_VIEW) * 0.5;
                            for k in 0..6 {
                                view[k] += f;
                                e[k] += f * glow;
                            }
                            continue;
                        }
                        let d = off / d2.sqrt();
                        // A source fills more of the view the closer and bigger it is,
                        // and only for faces turned toward it.
                        let f = (a * 0.5 * inv_pi / d2.max(0.07 * 0.07)).min(MAX_VIEW);
                        let axes = [d.x, -d.x, d.y, -d.y, d.z, -d.z];
                        for k in 0..6 {
                            let c = axes[k];
                            if c > 0.0 {
                                view[k] += f * c;
                                e[k] += f * c * glow;
                            }
                        }
                    }
                    for k in 0..6 {
                        if view[k] > MAX_VIEW {
                            e[k] *= MAX_VIEW / view[k];
                        }
                    }
                    self.radiant[ridx(x, y, z)] = e;
                }
            }
        }
    }

    /// Trilinear sample of a fine field at a point.
    fn sample(&self, field: &[f32], p: Vec3) -> f32 {
        let g = ((p - MIN) / CELL - 0.5).max(Vec3::ZERO);
        let x0 = (g.x as usize).min(NX - 1);
        let y0 = (g.y as usize).min(NY - 1);
        let z0 = (g.z as usize).min(NZ - 1);
        let (x1, y1, z1) = (
            (x0 + 1).min(NX - 1),
            (y0 + 1).min(NY - 1),
            (z0 + 1).min(NZ - 1),
        );
        let f = (g - Vec3::new(x0 as f32, y0 as f32, z0 as f32)).clamp(Vec3::ZERO, Vec3::ONE);
        let l = |a: f32, b: f32, t: f32| a + (b - a) * t;
        let v = |x, y, z| field[idx(x, y, z)];
        l(
            l(
                l(v(x0, y0, z0), v(x1, y0, z0), f.x),
                l(v(x0, y0, z1), v(x1, y0, z1), f.x),
                f.z,
            ),
            l(
                l(v(x0, y1, z0), v(x1, y1, z0), f.x),
                l(v(x0, y1, z1), v(x1, y1, z1), f.x),
                f.z,
            ),
            f.y,
        )
    }

    pub fn temp_at(&self, p: Vec3) -> f32 {
        if !self.in_grid(p) {
            return AMBIENT_C;
        }
        self.sample(&self.t, p)
    }

    pub fn o2_at(&self, p: Vec3) -> f32 {
        if !self.in_grid(p) {
            return 1.0;
        }
        self.sample(&self.o2, p)
    }

    /// Radiant heat arriving at a point on a surface facing `n`, watts per square meter.
    pub fn radiant_at(&self, p: Vec3, n: Vec3) -> f32 {
        let g = ((p - MIN) / (CELL * 2.0) - 0.5).max(Vec3::ZERO);
        let x0 = (g.x as usize).min(RX - 1);
        let y0 = (g.y as usize).min(RY - 1);
        let z0 = (g.z as usize).min(RZ - 1);
        let (x1, y1, z1) = (
            (x0 + 1).min(RX - 1),
            (y0 + 1).min(RY - 1),
            (z0 + 1).min(RZ - 1),
        );
        let f = (g - Vec3::new(x0 as f32, y0 as f32, z0 as f32)).clamp(Vec3::ZERO, Vec3::ONE);
        // Ambient cube: weights by the normal's squared parts.
        let w = [
            if n.x > 0.0 { n.x * n.x } else { 0.0 },
            if n.x < 0.0 { n.x * n.x } else { 0.0 },
            if n.y > 0.0 { n.y * n.y } else { 0.0 },
            if n.y < 0.0 { n.y * n.y } else { 0.0 },
            if n.z > 0.0 { n.z * n.z } else { 0.0 },
            if n.z < 0.0 { n.z * n.z } else { 0.0 },
        ];
        let v = |x, y, z| {
            let r: &[f32; 6] = &self.radiant[ridx(x, y, z)];
            r.iter().zip(w).map(|(a, b)| a * b).sum::<f32>()
        };
        let l = |a: f32, b: f32, t: f32| a + (b - a) * t;
        l(
            l(
                l(v(x0, y0, z0), v(x1, y0, z0), f.x),
                l(v(x0, y0, z1), v(x1, y0, z1), f.x),
                f.z,
            ),
            l(
                l(v(x0, y1, z0), v(x1, y1, z0), f.x),
                l(v(x0, y1, z1), v(x1, y1, z1), f.x),
                f.z,
            ),
            f.y,
        )
    }

    fn in_grid(&self, p: Vec3) -> bool {
        let g = (p - MIN) / CELL;
        g.x >= -0.5
            && g.y >= -0.5
            && g.z >= -0.5
            && g.x <= NX as f32 + 0.5
            && g.y <= NY as f32 + 0.5
            && g.z <= NZ as f32 + 0.5
    }

    /// Total flame heat this tick, watts.
    pub fn total_heat(&self) -> f32 {
        self.heat_in.iter().sum()
    }
}
