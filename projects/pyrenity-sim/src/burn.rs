//! How wood heats, dries, chars, flames, glows and burns away. Each surface cell trades
//! heat with the air and with glowing things nearby, gives off gas that burns as flame
//! when there is a flame or enough heat to light it, and burns its char as embers.

use glam::Vec3;

use crate::air::Air;
use crate::hearth::AMBIENT_C;
use crate::log::{Log, wet_depth};
use crate::rng::Rng;

const SIGMA: f32 = 5.67e-8;
const EMISSIVITY: f32 = 0.85;
/// Depth of the surface layer whose temperature a cell tracks, meters.
const LAYER: f32 = 0.004;
/// Specific heat of wood, J per kg K.
const C_WOOD: f32 = 1600.0;
/// Heat from burning wood gas, J per kg.
const GAS_HEAT: f32 = 15.0e6;
/// Heat from burning char, J per kg.
const CHAR_HEAT: f32 = 30.0e6;
/// Water's heat of vaporization, J per kg.
const LATENT: f32 = 2.26e6;
/// Of the depth turned to char, the share that stays as char (the rest shrinks away).
const CHAR_KEEP: f32 = 0.55;
/// Air temperature that lights wood gas without a flame nearby.
const AUTO_LIGHT: f32 = 520.0;

/// Something to light: a match flame or similar, for a while.
#[derive(Clone, Copy, Debug, serde::Serialize, serde::Deserialize)]
pub struct Pilot {
    pub at: Vec3,
    pub radius: f32,
    /// How far the flame stands up from `at`, meters.
    pub height: f32,
    /// Sim seconds left.
    pub left: f32,
    /// Heat it gives what it touches, watts per square meter.
    pub flux: f32,
}

/// A thing the sim noticed happening, for sound and sparks.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Event {
    /// A sap pocket bursting: size 0 to 1.
    Pop { at: Vec3, size: f32 },
    /// Water boiling out of wet wood, 0 to 1.
    Hiss { at: Vec3, level: f32 },
    /// Char cracking as it shrinks.
    Tick { at: Vec3, size: f32 },
    /// A glowing bit falling off.
    Fall { at: Vec3, size: f32 },
    /// Something catching fire.
    Catch { at: Vec3 },
}

/// What a burn step gives the rest of the sim.
#[derive(Default)]
pub struct BurnOut {
    /// Char that fell off as coals: (where, kg).
    pub spall: Vec<(Vec3, f32)>,
    /// Smoke given off: (where, kg per second).
    pub smoke: Vec<(Vec3, f32)>,
}

fn t4(t: f32) -> f32 {
    let k = t + 273.15;
    let k2 = k * k;
    k2 * k2
}

fn pilot_at(pilots: &[Pilot], p: Vec3) -> f32 {
    let mut f = 0.0;
    for pl in pilots {
        // Distance to the flame's upright line.
        let up = (p.y - pl.at.y).clamp(0.0, pl.height);
        let d = (p - (pl.at + Vec3::Y * up)).length();
        if d < pl.radius {
            f += pl.flux * (1.0 - d / pl.radius);
        }
    }
    f
}

/// Marks where a log's wood sits in the air grid, so air flows around it.
pub fn occupy(log: &Log, air: &mut Air) {
    let step = (log.nv / 6).max(1);
    let r = log.radius * log.remaining().sqrt().max(0.3);
    let share = ((r * 2.0) / crate::air::CELL).min(1.0) * 0.7;
    for iv in (0..log.nv).step_by(step) {
        let v = (iv as f32 + 0.5) / log.nv as f32;
        let p = log.pos + log.rot * Vec3::new((v - 0.5) * log.length, 0.0, 0.0);
        air.add_solid(p, share);
    }
}

/// Puts each log's flames and glow into the air for this tick (from the state the last
/// step left), so `Air::solve` can work out the air the next step burns in.
pub fn emit(logs: &[Log], air: &mut Air) {
    for log in logs {
        occupy(log, air);
        let area = log.cell_area();
        for iv in 0..log.nv {
            for iu in 0..log.nu {
                let c = log.cell(iu, iv);
                if c.t < 150.0 && c.gas <= 0.0 {
                    continue;
                }
                let (p, n) = log.cell_world(iu, iv);
                let out = p + n * 0.025;
                // Glow from the hot surface, which other logs take in.
                let rad = EMISSIVITY * SIGMA * (t4(c.t) - t4(AMBIENT_C)) * area;
                if rad > 0.0 {
                    air.add_glow(out, rad, area);
                }
                if c.flame > 0.0 && c.gas > 0.0 {
                    let q = c.gas * c.flame * GAS_HEAT * area;
                    // Flames stand off the surface and rise.
                    air.add_flame(out, q * 0.62);
                    air.add_flame_glow(out + Vec3::Y * 0.05, q * 0.3);
                }
                if c.glow > 0.0 {
                    let q = c.glow * CHAR_HEAT * area;
                    air.use_o2(out, q * 0.6);
                    air.add_heat(out, q * 0.12);
                }
            }
        }
    }
}

/// Advances every cell of a log by `dt` sim seconds in the air `air` describes.
/// For each cell of a log, the log touching it there, if any: (index into the logs, that
/// log's hot surface temperature, whether it is flaming).
pub type Touch = Option<(usize, f32, f32)>;

/// Works out which cells of each log touch another log.
pub fn contacts(logs: &[Log]) -> Vec<Vec<Option<usize>>> {
    logs.iter()
        .enumerate()
        .map(|(i, a)| {
            let near: Vec<usize> = logs
                .iter()
                .enumerate()
                .filter(|(j, b)| {
                    *j != i
                        && (a.pos - b.pos).length()
                            < (a.length + b.length) * 0.5 + a.radius + b.radius
                })
                .map(|(j, _)| j)
                .collect();
            (0..a.nv)
                .flat_map(|iv| (0..a.nu).map(move |iu| (iu, iv)))
                .map(|(iu, iv)| {
                    if near.is_empty() {
                        return None;
                    }
                    let (p, n) = a.cell_world(iu, iv);
                    let probe = p + n * 0.012;
                    near.iter()
                        .copied()
                        .find(|&j| logs[j].push_out(probe, 0.0).is_some())
                })
                .collect()
        })
        .collect()
}

/// A log's hot surface temperature (its hotter quarter) and how much of it is flaming.
pub fn hot_of(log: &Log) -> (f32, f32) {
    let mut ts: Vec<f32> = log.cells.iter().map(|c| c.t).collect();
    ts.sort_by(f32::total_cmp);
    let hot = ts[ts.len() * 3 / 4];
    let flaming =
        log.cells.iter().filter(|c| c.flame > 0.2).count() as f32 / log.cells.len() as f32;
    (hot, flaming)
}

#[allow(clippy::too_many_arguments)]
pub fn step_log(
    log: &mut Log,
    air: &Air,
    pilots: &[Pilot],
    touch: &[Touch],
    dt: f32,
    rng: &mut Rng,
    events: &mut Vec<Event>,
    out: &mut BurnOut,
) {
    let params = *log.wood.params();
    let rho = params.density;
    let rho_char = rho * params.char_yield / CHAR_KEEP;
    let cap = log.depth_capacity();
    let area = log.cell_area();
    let water_full = log.moisture * rho * wet_depth(log.shape, log.radius);
    let mut core_gain = 0.0;
    let nu = log.nu;
    let nv = log.nv;
    // Neighbor smoothing: a cell's heat spreads to its neighbors a little.
    let temps: Vec<f32> = log.cells.iter().map(|c| c.t).collect();
    let flames: Vec<f32> = log.cells.iter().map(|c| c.flame).collect();
    for iv in 0..nv {
        for iu in 0..nu {
            let (p, n) = log.cell_world(iu, iv);
            let s = p + n * 0.025;
            let t_air = air.temp_at(s);
            let o2 = air.o2_at(s);
            let rad_in = air.radiant_at(s, n);
            let pilot = pilot_at(pilots, p);
            let core_t = log.core_t;
            let c = &mut log.cells[iv * nu + iu];
            let virgin = (cap - c.lost - c.char_).max(0.0);

            // Neighbors around and along.
            let left = temps[iv * nu + (iu + nu - 1) % nu];
            let right = temps[iv * nu + (iu + 1) % nu];
            let fwd = if iv + 1 < nv {
                temps[(iv + 1) * nu + iu]
            } else {
                c.t
            };
            let back = if iv > 0 {
                temps[(iv - 1) * nu + iu]
            } else {
                c.t
            };
            let near = (left + right + fwd + back) * 0.25;
            let flame_near = flames[iv * nu + (iu + nu - 1) % nu]
                .max(flames[iv * nu + (iu + 1) % nu])
                .max(if iv + 1 < nv {
                    flames[(iv + 1) * nu + iu]
                } else {
                    0.0
                })
                .max(if iv > 0 {
                    flames[(iv - 1) * nu + iu]
                } else {
                    0.0
                });

            // Heat coming in, watts per square meter, split into a constant part and a
            // part linear in this cell's temperature, so the update is stable at any dt.
            // Hot flame gas heats far better than still air.
            let h_conv = 10.0 + 20.0 * ((t_air - 300.0) / 600.0).clamp(0.0, 1.0) + 8.0 * c.flame;
            let h_side = 6.0;
            let h_core = 9.0;
            let k_rad = 4.0 * EMISSIVITY * SIGMA * (c.t + 273.15).powi(3);
            let rad_now = EMISSIVITY * SIGMA * (t4(c.t) - t4(AMBIENT_C));
            let mut q_fixed = h_conv * t_air
                + h_side * near
                + h_core * core_t
                + 0.8 * rad_in
                + pilot
                // Linearized radiation loss around the current temperature.
                - rad_now
                + k_rad * c.t;
            let k_lin = h_conv + h_side + h_core + k_rad;

            // Own flame heats the surface it stands on.
            // A flame clinging to a surface heats it by about the same amount whatever
            // feeds it.
            q_fixed += c.flame * 21_000.0 * (0.8 + 0.2 * params.volatility);
            // Flames on neighboring patches lick over this one: that is how fire creeps
            // along a log.
            q_fixed += flame_near * 16_000.0;
            // Where another log rests against this one, heat passes between them, and its
            // flames reach across.
            let mut lit_by_touch = false;
            if let Some(Some((_, hot, flaming))) = touch.get(iv * nu + iu) {
                q_fixed += 45.0 * (hot - c.t).max(0.0) + flaming * 14_000.0;
                lit_by_touch = *flaming > 0.15;
            }
            // Char burning heats the surface most of all.
            let glow_q = c.glow * CHAR_HEAT;
            q_fixed += glow_q * 0.7;
            // Gas coming off takes some heat with it.
            q_fixed -= c.gas * 4.0e5;

            let wet = (c.water / water_full.max(1e-6)).clamp(0.0, 1.0);
            let heat_cap = (rho * (1.0 - 0.6 * (c.char_ / 0.006).min(1.0)) * C_WOOD
                + 4180.0 * c.water / LAYER)
                * LAYER;
            let mut t = (c.t + dt / heat_cap * q_fixed) / (1.0 + dt / heat_cap * k_lin);

            // Water holds the surface near boiling until it is gone.
            if t > 100.0 && c.water > 0.0 {
                let excess = (t - 100.0) * heat_cap;
                let boil = (excess / LATENT).min(c.water);
                c.water -= boil;
                t -= boil * LATENT / heat_cap;
                if boil > 0.0 && rng.chance((boil / dt * 400.0).min(0.6) * dt * 2.0) {
                    events.push(Event::Hiss {
                        at: p,
                        level: (boil / dt * 300.0).min(1.0),
                    });
                }
                if boil > 0.0 {
                    out.smoke.push((p, boil / dt * 0.3));
                }
            } else if t < 95.0 && c.water < water_full && wet < 1.0 {
                // Damp wood slowly wicks water back to the surface.
                c.water += (water_full - c.water) * 0.0005 * dt;
            }
            c.t = t.max(AMBIENT_C - 5.0);

            // Gas from the wood (and fast from flaring bark).
            let mut gas = 0.0;
            if virgin > 0.0 && c.t > 250.0 && c.water <= 0.0 {
                let x = ((c.t - 250.0) / 300.0).clamp(0.0, 1.3);
                let rate = 0.0026 * params.volatility * x * x.sqrt() / (1.0 + c.char_ / 0.005);
                let depth = (rate / rho * dt).min(virgin);
                c.char_ += depth * CHAR_KEEP;
                c.lost += depth * (1.0 - CHAR_KEEP);
                gas += depth * rho * (1.0 - params.char_yield) / dt;
            }
            if c.bark > 0.0 && c.t > 230.0 {
                let flare = 0.4 + params.bark_flare * 2.5;
                let used = (0.02 * flare * dt).min(c.bark);
                c.bark -= used;
                gas += used * 0.6 * (0.3 + params.bark_flare);
            }
            c.gas = gas;

            // Flames: wood gas lights from a flame next to it, a match, or hot enough air.
            let lit_near = t_air > AUTO_LIGHT
                || pilot > 0.0
                || c.flame > 0.05
                || flame_near > 0.3
                || lit_by_touch;
            let target = if gas > 4.0e-5 && o2 > 0.12 && lit_near {
                ((gas / 0.0015).min(1.0) * (o2 * 1.4).min(1.0)).max(0.2)
            } else {
                0.0
            };
            if c.flame <= 0.0 && target > 0.0 {
                events.push(Event::Catch { at: p });
            }
            c.flame += (target - c.flame) * (dt * 3.0).min(1.0);
            if c.flame < 0.01 {
                c.flame = 0.0;
            }
            let unburned = gas * (1.0 - c.flame);
            if unburned > 1.0e-5 {
                out.smoke.push((p, unburned * area));
            }

            // Embers: char burning where it is hot and has air.
            c.glow = 0.0;
            if c.char_ > 0.0 && c.t > 340.0 {
                let x = ((c.t - 340.0) / 420.0).clamp(0.0, 1.5);
                // While it flames, the flame uses the oxygen before it reaches the char,
                // so char builds up under flame and burns as embers after.
                let rate = 0.0022 * o2 * x * (1.0 - 0.8 * c.flame);
                let depth = (rate / rho_char * dt).min(c.char_);
                c.char_ -= depth;
                c.lost += depth;
                c.glow = depth * rho_char / dt;
                c.ash = (c.ash + depth * 25.0).min(1.0);
                // Glowing bits fall away from hot char, more from faces looking down.
                let down = (-n.y).max(0.0);
                if c.char_ > 0.003 && rng.chance(dt * x * (0.006 + 0.03 * down)) {
                    let chunk = (c.char_ * 0.5).min(0.004);
                    c.char_ -= chunk;
                    c.lost += chunk;
                    let kg = chunk * area * rho_char;
                    out.spall.push((p, kg));
                    events.push(Event::Fall {
                        at: p,
                        size: (kg * 400.0).min(1.0),
                    });
                }
            }
            // Ash brushes off hot flaming faces, settles on cooling ones.
            if c.flame > 0.3 {
                c.ash *= 1.0 - dt * 0.05;
            }

            // Sap pockets burst in heating wood.
            if c.t > 160.0 && c.t < 420.0 && virgin > 0.0 {
                let p_pop = params.resin * 0.0009 * dt;
                if rng.chance(p_pop) {
                    events.push(Event::Pop {
                        at: p,
                        size: rng.range(0.2, 1.0) * (0.3 + params.resin),
                    });
                }
            }
            if c.char_ > 0.002 && c.t > 380.0 && rng.chance(params.crackle * 0.0012 * dt) {
                events.push(Event::Tick {
                    at: p,
                    size: rng.range(0.1, 0.8),
                });
            }

            core_gain += (c.t - core_t) * h_core;
        }
    }
    // The inside warms slowly from the surface.
    let core_cap = rho * C_WOOD * cap * 0.5;
    log.core_t += core_gain / (nu * nv) as f32 * dt / core_cap;
}
