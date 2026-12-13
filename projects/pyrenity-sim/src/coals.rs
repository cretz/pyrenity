//! The bed of coals and ash on the firebox floor, as a grid of little piles.

use glam::Vec3;

use crate::air::{self, Air};
use crate::hearth::AMBIENT_C;
use crate::rng::Rng;

pub const CX: usize = air::NX;
pub const CZ: usize = air::NZ;
pub const CELL: f32 = air::CELL;
/// Loose coals, kg per cubic meter.
const BED_DENSITY: f32 = 260.0;
const ASH_DENSITY: f32 = 180.0;
const CHAR_HEAT: f32 = 30.0e6;
const SIGMA: f32 = 5.67e-8;

#[derive(Clone, Copy, Debug, Default, serde::Serialize, serde::Deserialize)]
pub struct Pile {
    /// Coal, kg.
    pub coal: f32,
    /// Ash, kg.
    pub ash: f32,
    /// Temperature, degrees C.
    pub t: f32,
    /// Burning, kg per second.
    pub glow: f32,
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct Coals {
    pub piles: Vec<Pile>,
}

impl Default for Coals {
    fn default() -> Coals {
        Coals {
            piles: vec![
                Pile {
                    t: AMBIENT_C,
                    ..Default::default()
                };
                CX * CZ
            ],
        }
    }
}

pub fn pile_center(x: usize, z: usize) -> (f32, f32) {
    let p = air::cell_center(x, 0, z);
    (p.x, p.z)
}

impl Coals {
    pub fn at(&self, x: usize, z: usize) -> &Pile {
        &self.piles[z * CX + x]
    }

    fn index_of(p: Vec3) -> usize {
        let (x, _, z) = air::cell_of(p);
        z * CX + x
    }

    /// Height of coal and ash at a pile, meters.
    pub fn height(&self, x: usize, z: usize) -> f32 {
        let p = self.at(x, z);
        let a = CELL * CELL;
        p.coal / (BED_DENSITY * a) + p.ash / (ASH_DENSITY * a)
    }

    /// Height of just the ash under the coal, meters.
    pub fn ash_height(&self, x: usize, z: usize) -> f32 {
        self.at(x, z).ash / (ASH_DENSITY * CELL * CELL)
    }

    /// Drops hot coal at a point.
    pub fn drop(&mut self, p: Vec3, kg: f32, t: f32) {
        let i = Self::index_of(p);
        let pile = &mut self.piles[i];
        let m = pile.coal + kg;
        if m > 0.0 {
            pile.t = (pile.t * pile.coal + t * kg) / m;
        }
        pile.coal = m;
    }

    /// Moves coal and ash near `from` toward `to`, as a rake would, share 0 to 1.
    pub fn rake(&mut self, from: Vec3, to: Vec3, share: f32) {
        let fi = Self::index_of(from);
        let ti = Self::index_of(to);
        if fi == ti {
            return;
        }
        let (coal, ash, t) = {
            let f = &mut self.piles[fi];
            let c = f.coal * share;
            let a = f.ash * share * 0.6;
            f.coal -= c;
            f.ash -= a;
            (c, a, f.t)
        };
        let tp = &mut self.piles[ti];
        let m = tp.coal + coal;
        if m > 0.0 {
            tp.t = (tp.t * tp.coal + t * coal) / m;
        }
        tp.coal = m;
        tp.ash += ash;
    }

    pub fn total_coal(&self) -> f32 {
        self.piles.iter().map(|p| p.coal).sum()
    }

    pub fn total_ash(&self) -> f32 {
        self.piles.iter().map(|p| p.ash).sum()
    }

    /// Glow and heat from the coals into the air, from last step's state.
    pub fn emit(&self, air: &mut Air) {
        let a = CELL * CELL;
        for z in 0..CZ {
            for x in 0..CX {
                let p = self.at(x, z);
                if p.coal <= 0.0 || p.t < 150.0 {
                    continue;
                }
                let (px, pz) = pile_center(x, z);
                let top = Vec3::new(px, self.height(x, z) + 0.01, pz);
                let k = p.t + 273.15;
                let rad = 0.9 * SIGMA * k * k * k * k * a * (p.coal / 0.02).min(1.0);
                air.add_glow(top, rad, a * (p.coal / 0.02).min(1.0));
                let q = p.glow * CHAR_HEAT;
                air.use_o2(top, q * 0.6);
                air.add_heat(top + Vec3::Y * 0.02, q * 0.25);
            }
        }
    }

    /// Advances the coals by `dt` sim seconds.
    pub fn step(
        &mut self,
        air: &Air,
        dt: f32,
        rng: &mut Rng,
        events: &mut Vec<crate::burn::Event>,
    ) {
        let a = CELL * CELL;
        let temps: Vec<f32> = self.piles.iter().map(|p| p.t).collect();
        for z in 0..CZ {
            for x in 0..CX {
                let i = z * CX + x;
                let h = self.height(x, z);
                let (px, pz) = pile_center(x, z);
                let top = Vec3::new(px, h + 0.015, pz);
                let p = &mut self.piles[i];
                if p.coal <= 1e-5 {
                    p.coal = 0.0;
                    p.glow = 0.0;
                    p.t += (AMBIENT_C - p.t) * (dt * 0.02).min(1.0);
                    continue;
                }
                let o2 = air.o2_at(top);
                let rad_in = air.radiant_at(top, Vec3::Y);
                let t_air = air.temp_at(top);
                let mut near = 0.0;
                let mut nw = 0.0;
                for (dx, dz) in [(-1i32, 0i32), (1, 0), (0, -1), (0, 1)] {
                    let (nx, nz) = (x as i32 + dx, z as i32 + dz);
                    if nx >= 0 && nz >= 0 && (nx as usize) < CX && (nz as usize) < CZ {
                        near += temps[nz as usize * CX + nx as usize];
                        nw += 1.0;
                    }
                }
                let near = if nw > 0.0 { near / nw } else { p.t };
                // Burning: hot coals with air burn and heat themselves.
                let x_t = ((p.t - 330.0) / 400.0).clamp(0.0, 1.5);
                // A deep pile only burns at its top.
                let exposed = a * (1.0 + 0.5 * (p.coal / 0.05).min(1.0));
                let rate = (0.0024 * o2 * x_t * exposed).min(p.coal / dt);
                p.glow = rate;
                let burn_q = rate * CHAR_HEAT * 0.7;
                let cap = p.coal * 1100.0 + p.ash * 900.0 + 0.01;
                let k = p.t + 273.15;
                let loss = 0.9 * SIGMA * (k * k * k * k - 293.0f32.powi(4)) * a * 0.55;
                let q = burn_q + 0.75 * rad_in * a + (t_air - p.t) * 8.0 * a
                    + (near - p.t) * 0.9
                    - loss
                    // Into the stone floor.
                    - (p.t - AMBIENT_C) * 0.25 * a * 40.0 / (1.0 + p.ash * 60.0);
                p.t += q / cap * dt;
                p.t = p.t.clamp(AMBIENT_C - 5.0, 1100.0);
                p.coal -= rate * dt;
                p.ash += rate * dt * 0.06;
                if p.t > 500.0 && rng.chance(dt * 0.004 * (p.coal * 20.0).min(1.0)) {
                    events.push(crate::burn::Event::Tick {
                        at: top,
                        size: rng.range(0.05, 0.4),
                    });
                }
            }
        }
        self.settle(dt);
    }

    /// Steep piles slump onto lower neighbors.
    fn settle(&mut self, dt: f32) {
        let k = (dt * 0.05).min(0.25);
        for z in 0..CZ {
            for x in 0..CX {
                for (dx, dz) in [(1usize, 0usize), (0, 1)] {
                    let (nx, nz) = (x + dx, z + dz);
                    if nx >= CX || nz >= CZ {
                        continue;
                    }
                    let h0 = self.height(x, z);
                    let h1 = self.height(nx, nz);
                    let diff = h0 - h1;
                    if diff.abs() < 0.02 {
                        continue;
                    }
                    let (from, to) = if diff > 0.0 {
                        (z * CX + x, nz * CX + nx)
                    } else {
                        (nz * CX + nx, z * CX + x)
                    };
                    let mv = self.piles[from].coal * k * (diff.abs() - 0.02) / 0.05;
                    let mv = mv.min(self.piles[from].coal * 0.5);
                    let t = self.piles[from].t;
                    self.piles[from].coal -= mv;
                    let tp = &mut self.piles[to];
                    let m = tp.coal + mv;
                    if m > 0.0 {
                        tp.t = (tp.t * tp.coal + t * mv) / m;
                    }
                    tp.coal = m;
                }
            }
        }
    }
}
