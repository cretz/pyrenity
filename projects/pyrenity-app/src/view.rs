//! Turns the sim's state into what the renderer draws: log instances and their burn
//! tiles, flame emitters, fire lights and sparks.

use std::collections::HashMap;

use glam::{Mat4, Quat, Vec3};
use pyrenity_sim::World;
use pyrenity_sim::burn::Event;
use pyrenity_sim::log::{Log, Shape, wet_depth};
use pyrenity_sim::rng::{Rng, hash01};
use pyrenity_sim::wood::Wood;

use crate::meshgen::BASKET;
use crate::render::{ATLAS_TILES, Emitter, Light, LogInstance, LogTile, Spark};

const GAS_HEAT: f32 = 15.0e6;
/// Watts of flame per unit of emitter rate.
const FLAME_UNIT: f32 = 1.0;

pub struct View {
    tiles: HashMap<u32, u32>,
    free: Vec<u32>,
    pub instances: Vec<LogInstance>,
    pub emitters: Vec<Emitter>,
    /// Where flames rise as tongues: burning spots gathered into clumps, each at the top
    /// of its clump, with the heat of all of it.
    pub tongues: Vec<Emitter>,
    /// Logs as capsules (end, end, radius) for shadows, biggest first.
    pub occluders: Vec<(Vec3, Vec3, f32)>,
    /// Flame power and where, smoothed, for lights: (left, middle, right) clusters.
    lights: [(Vec3, f32); 3],
    coal_light: (Vec3, f32),
    rng: Rng,
    /// Logs resting in the basket, drawn unburned.
    basket: Vec<LogInstance>,
    pub highlight: Option<u32>,
    /// Real seconds of sparks owed by the steady trickle.
    trickle: f32,
    /// Where spare wood waits.
    woodpile: Vec3,
}

impl View {
    pub fn new() -> View {
        let mut v = View {
            tiles: HashMap::new(),
            free: (1..ATLAS_TILES * ATLAS_TILES).rev().collect(),
            instances: Vec::new(),
            emitters: Vec::new(),
            tongues: Vec::new(),
            occluders: Vec::new(),
            lights: [(Vec3::new(0.0, 0.25, -0.2), 0.0); 3],
            coal_light: (Vec3::new(0.0, 0.05, -0.2), 0.0),
            rng: Rng::new(99),
            basket: Vec::new(),
            highlight: None,
            trickle: 0.0,
            woodpile: BASKET,
        };
        v.fill_basket();
        v
    }

    /// Moves the spare wood to where it waits at a site.
    pub fn set_site(&mut self, site: pyrenity_sim::site::Site) {
        self.basket.clear();
        self.woodpile = crate::meshgen::woodpile(site);
        self.fill_basket();
    }

    fn fill_basket(&mut self) {
        let woods = [
            Wood::Oak,
            Wood::Birch,
            Wood::Oak,
            Wood::Pine,
            Wood::Birch,
            Wood::Cherry,
            Wood::Oak,
        ];
        let spots = [
            (-0.09, 0.07, -0.06),
            (0.03, 0.07, -0.07),
            (0.13, 0.065, -0.05),
            (-0.05, 0.07, 0.07),
            (0.07, 0.07, 0.07),
            (-0.03, 0.17, 0.0),
            (0.08, 0.165, 0.01),
        ];
        for (i, (&w, &(x, y, z))) in woods.iter().zip(spots.iter()).enumerate() {
            let shape = if i % 3 == 2 {
                Shape::Half
            } else {
                Shape::Round
            };
            let r = 0.045 + 0.015 * hash01(i as u32, 3);
            let mut log = Log::new(0, w, shape, r, 0.36, 1000 + i as u32, 0.0);
            log.pos = self.woodpile + Vec3::new(x * 1.6, y + 0.02, z * 1.3);
            log.rot = Quat::from_rotation_y(
                std::f32::consts::FRAC_PI_2 + (hash01(i as u32, 9) - 0.5) * 0.4,
            ) * Quat::from_rotation_z((hash01(i as u32, 11) - 0.5) * 0.3)
                * Quat::from_rotation_x(hash01(i as u32, 12) * std::f32::consts::TAU);
            self.basket.push(instance(&log, 0, 0.0));
        }
    }

    /// Updates burn tiles for every log (call after sim ticks), returning the tiles to
    /// upload.
    pub fn tiles(&mut self, world: &World) -> Vec<LogTile> {
        // Free tiles of logs that are gone.
        let live: std::collections::HashSet<u32> = world.logs.iter().map(|l| l.id).collect();
        let gone: Vec<u32> = self
            .tiles
            .keys()
            .filter(|id| !live.contains(id))
            .copied()
            .collect();
        for id in gone {
            if let Some(t) = self.tiles.remove(&id) {
                self.free.push(t);
            }
        }
        let mut out = Vec::new();
        for log in &world.logs {
            let tile = match self.tiles.get(&log.id) {
                Some(&t) => t,
                None => {
                    let Some(t) = self.free.pop() else { continue };
                    self.tiles.insert(log.id, t);
                    t
                }
            };
            out.push(tile_of(log, tile));
        }
        out
    }

    /// Rebuilds instances and emitters from the world.
    pub fn update(&mut self, world: &World) {
        self.instances.clear();
        for log in &world.logs {
            let tile = self.tiles.get(&log.id).copied().unwrap_or(0);
            let hl = if self.highlight == Some(log.id) {
                1.0
            } else {
                0.0
            };
            self.instances.push(instance(log, tile, hl));
        }
        self.instances.extend_from_slice(&self.basket);
        self.emitters.clear();
        let mut cl = [(Vec3::ZERO, 0.0f32); 3];
        // Salt in the fire tints the flames while it lasts, most where it landed.
        let salt_at = |p: Vec3| {
            world
                .salted
                .map(|s| {
                    let (a, b) = s.salt.tint();
                    let k = s.tint_at(p);
                    (a * k, b * k)
                })
                .unwrap_or((0.0, 0.0))
        };
        let fresh = world
            .salted
            .map(|s| ((s.strength - 0.75) / 0.25).clamp(0.0, 1.0))
            .unwrap_or(0.0);
        for log in &world.logs {
            let p = log.wood.params();
            let area = log.cell_area();
            for iv in 0..log.nv {
                for iu in 0..log.nu {
                    let c = log.cell(iu, iv);
                    if c.flame <= 0.02 || c.gas <= 0.0 {
                        continue;
                    }
                    let (pos, n) = log.cell_world(iu, iv);
                    let w = c.gas * c.flame * GAS_HEAT * area;
                    let at = pos + n * 0.012 + Vec3::Y * 0.006;
                    let salt = salt_at(at);
                    // Fresh salt makes the flames flare up where it landed.
                    let flare = 1.0 + 0.5 * (salt.0 + salt.1).min(1.0) * fresh;
                    let w = w * flare;
                    self.emitters.push(Emitter {
                        pos: [at.x, at.y, at.z, 0.02],
                        val: [w / FLAME_UNIT, 0.0, p.flame_tint.1.max(salt.0), salt.1],
                    });
                    let k = ((at.x + 0.25) / 0.25).floor().clamp(0.0, 2.0) as usize;
                    cl[k].0 += at * w;
                    cl[k].1 += w;
                }
            }
        }
        for t in &world.tinder {
            let w = t.power();
            if w <= 0.0 {
                continue;
            }
            // Spread over the tinder's size.
            for k in 0..5 {
                let a = hash01(t.seed, k) * std::f32::consts::TAU;
                let r = t.size() * 0.45 * hash01(t.seed, k + 10);
                let at = t.pos
                    + Vec3::new(
                        a.cos() * r,
                        0.01 + 0.02 * hash01(t.seed, k + 20),
                        a.sin() * r,
                    );
                self.emitters.push(Emitter {
                    pos: [at.x, at.y, at.z, 0.03],
                    val: [w / FLAME_UNIT / 5.0, 0.0, 0.0, 0.0],
                });
                let i = ((at.x + 0.25) / 0.25).floor().clamp(0.0, 2.0) as usize;
                cl[i].0 += at * (w / 5.0);
                cl[i].1 += w / 5.0;
            }
        }
        for s in &world.sheets {
            for (at, w) in s.flames() {
                self.emitters.push(Emitter {
                    pos: [at.x, at.y + 0.004, at.z, 0.01],
                    // Paper flames are thin, quick licks along the burning edge.
                    val: [w / FLAME_UNIT * 0.3, 0.0, 0.0, 0.0],
                });
                cl[1].0 += at * w;
                cl[1].1 += w;
            }
        }
        if let Some(m) = world.marshmallow
            && m.burning > 0.0
        {
            self.emitters.push(Emitter {
                pos: [m.at.x, m.at.y + 0.015, m.at.z, 0.01],
                val: [m.burning * 25.0, 0.0, 0.0, 0.0],
            });
        }
        for p in &world.pilots {
            self.emitters.push(Emitter {
                pos: [p.at.x, p.at.y, p.at.z, 0.01],
                val: [180.0 / FLAME_UNIT, 0.0, 0.0, 0.0],
            });
            cl[1].0 += p.at * 400.0;
            cl[1].1 += 400.0;
        }
        // Coals: small low flames where they burn hard.
        let mut coal_sum = Vec3::ZERO;
        let mut coal_w = 0.0;
        for z in 0..pyrenity_sim::coals::CZ {
            for x in 0..pyrenity_sim::coals::CX {
                let pile = world.coals.at(x, z);
                if pile.coal <= 0.0 || pile.t < 450.0 {
                    continue;
                }
                let (px, pz) = pyrenity_sim::coals::pile_center(x, z);
                let h = world.coals.height(x, z) + world.site.ground_y(px, pz);
                let at = Vec3::new(px, h + 0.008, pz);
                let w = pile.glow * 30.0e6;
                let salt = salt_at(at);
                self.emitters.push(Emitter {
                    pos: [at.x, at.y, at.z, 0.02],
                    val: [w * 0.05 / FLAME_UNIT, 0.0, salt.0, salt.1],
                });
                let glow = (pile.t - 400.0).max(0.0) * pile.coal;
                coal_sum += at * glow;
                coal_w += glow;
            }
        }
        for (s, &(p, kg)) in world.smoke.iter().enumerate() {
            if s > 600 {
                break;
            }
            self.emitters.push(Emitter {
                pos: [p.x, p.y + 0.01, p.z, 0.02],
                val: [0.0, kg * 800.0, 0.0, 0.0],
            });
        }
        let covers: Vec<(Vec3, f32, f32)> = world
            .sheets
            .iter()
            .map(|s| (s.center, s.size.x.max(s.size.y) * 0.5, s.cover()))
            .collect();
        self.gather_tongues(&covers);
        // The bigger logs cast shadows from the firelight.
        self.occluders.clear();
        for log in &world.logs {
            if log.held {
                continue;
            }
            let axis = log.rot * Vec3::X * (log.length * 0.5);
            let r = log.radius * (0.55 + 0.45 * log.remaining());
            self.occluders.push((log.pos - axis, log.pos + axis, r));
        }
        self.occluders.sort_by(|a, b| b.2.total_cmp(&a.2));
        self.occluders.truncate(16);
        // Lights follow the flames, smoothed so they glide rather than jump.
        for (l, &(sum, w)) in self.lights.iter_mut().zip(cl.iter()) {
            let target = if w > 0.0 { sum / w } else { l.0 };
            l.0 = l.0.lerp(target, 0.15);
            l.1 += (w - l.1) * 0.2;
        }
        let ct = if coal_w > 0.0 {
            coal_sum / coal_w
        } else {
            self.coal_light.0
        };
        self.coal_light.0 = self.coal_light.0.lerp(ct, 0.1);
        self.coal_light.1 += (coal_w - self.coal_light.1) * 0.1;
    }

    /// Gathers flaming spots into clumps about 4 cm across, for flames drawn as tongues.
    fn gather_tongues(&mut self, covers: &[(Vec3, f32, f32)]) {
        let cell = 0.045;
        // Per clump: weighted position, heat, top, and the two tints weighted.
        type Clump = (Vec3, f32, f32, f32, f32);
        let mut clumps: HashMap<(i32, i32), Clump> = HashMap::new();
        for e in &self.emitters {
            let w = e.val[0];
            if w <= 0.0 || e.pos[3] < 0.015 {
                continue;
            }
            let key = (
                (e.pos[0] / cell).floor() as i32,
                (e.pos[2] / cell).floor() as i32,
            );
            let c = clumps
                .entry(key)
                .or_insert((Vec3::ZERO, 0.0, f32::MIN, 0.0, 0.0));
            c.0 += Vec3::new(e.pos[0], 0.0, e.pos[2]) * w;
            c.1 += w;
            c.2 = c.2.max(e.pos[1]);
            c.3 += e.val[2] * w;
            c.4 += e.val[3] * w;
        }
        self.tongues.clear();
        for (_, (sum, w, top, ta, tb)) in clumps {
            if w < 40.0 {
                continue;
            }
            let at = sum / w;
            // Under paper still whole, held down. Only its strength: the tint stays the
            // average over the whole clump.
            let mut strength = w;
            for &(c, r, k) in covers {
                let d = Vec3::new(at.x - c.x, 0.0, at.z - c.z).length();
                if d < r && top < c.y + 0.02 {
                    strength *= 1.0 - 0.9 * k;
                }
            }
            if strength < 40.0 {
                continue;
            }
            self.tongues.push(Emitter {
                pos: [at.x, top, at.z, 0.0],
                val: [strength, 0.0, ta / w, tb / w],
            });
        }
        // Steady order, so each clump keeps its own flicker.
        self.tongues
            .sort_by(|a, b| (a.pos[0] + a.pos[2] * 7.0).total_cmp(&(b.pos[0] + b.pos[2] * 7.0)));
        self.tongues.truncate(512);
    }

    /// The fire's lights at time `t`, flickering.
    pub fn lights(&self, t: f32) -> [Light; 4] {
        let mut out = [Light::default(); 4];
        let warm = Vec3::new(1.0, 0.50, 0.20);
        for (k, &(p, w)) in self.lights.iter().enumerate() {
            let ph = k as f32 * 2.1;
            // Firelight dances: quick flutters over slower swells, and the light moves a
            // little, so shadows sway.
            let flick = 1.0
                + 0.16 * (t * 9.3 + ph).sin()
                + 0.11 * (t * 15.7 + ph * 1.7).sin()
                + 0.08 * (t * 23.1 + ph * 0.3).sin()
                + 0.12 * (t * 3.1 + ph * 2.9).sin();
            let jitter = Vec3::new(
                (t * 7.1 + ph).sin() + 0.5 * (t * 13.3 + ph).sin(),
                (t * 5.3 + ph).sin().abs(),
                (t * 6.2 + ph * 1.3).sin() * 0.5,
            ) * 0.02;
            out[k] = Light {
                pos: p + Vec3::Y * 0.1 + jitter,
                soft: 0.3,
                color: warm * (w / 1000.0) * 0.016 * flick.max(0.4),
            };
        }
        let (p, w) = self.coal_light;
        out[3] = Light {
            pos: p + Vec3::Y * 0.03,
            soft: 0.1,
            color: Vec3::new(1.0, 0.32, 0.08)
                * (w / 400.0).min(4.0)
                * 0.005
                * (1.0 + 0.04 * (t * 2.3).sin()),
        };
        out
    }

    /// Total light power, 0 to about 1 for a good fire.
    pub fn fire_power(&self) -> f32 {
        let w: f32 = self.lights.iter().map(|l| l.1).sum();
        (w / 12_000.0 + self.coal_light.1 / 4000.0).min(2.0)
    }

    /// Sparks from what happened, plus a steady trickle from the flames.
    pub fn sparks(&mut self, events: &[Event], dt: f32) -> Vec<Spark> {
        let mut out = Vec::new();
        let rate = self.fire_power() * 9.0;
        let rng = &mut self.rng;
        for e in events {
            match *e {
                Event::Pop { at, size } => {
                    let n = (3.0 + size * 16.0) as usize;
                    for _ in 0..n {
                        let dir = Vec3::new(
                            rng.range(-1.0, 1.0),
                            rng.range(0.4, 1.4),
                            rng.range(-0.6, 1.2),
                        )
                        .normalize();
                        let speed = rng.range(0.6, 2.2) * (0.5 + size);
                        out.push(spark(
                            at,
                            dir * speed,
                            rng.range(900.0, 1150.0),
                            rng.range(0.8, 2.6),
                        ));
                    }
                }
                Event::Fall { at, size } => {
                    let n = (2.0 + size * 10.0) as usize;
                    for _ in 0..n {
                        let dir = Vec3::new(
                            rng.range(-0.6, 0.6),
                            rng.range(0.6, 1.4),
                            rng.range(-0.5, 0.5),
                        );
                        out.push(spark(
                            at,
                            dir * rng.range(0.4, 1.2),
                            rng.range(820.0, 1000.0),
                            rng.range(1.0, 2.2),
                        ));
                    }
                }
                Event::Tick { at, size } if rng.chance(0.3 + size * 0.5) => {
                    out.push(spark(
                        at,
                        Vec3::new(0.0, rng.range(0.4, 0.9), 0.0),
                        rng.range(800.0, 950.0),
                        rng.range(0.8, 1.6),
                    ));
                }
                _ => {}
            }
        }
        // Steady trickle from wherever it is flaming.
        self.trickle += dt * rate;
        while self.trickle >= 1.0 && !self.emitters.is_empty() {
            self.trickle -= 1.0;
            let e = self.emitters[(rng.next_u64() as usize) % self.emitters.len()];
            if e.val[0] <= 0.0 {
                continue;
            }
            let at = Vec3::new(e.pos[0], e.pos[1] + 0.03, e.pos[2]);
            let v = Vec3::new(
                rng.range(-0.15, 0.15),
                rng.range(0.4, 1.1),
                rng.range(-0.15, 0.1),
            );
            out.push(spark(at, v, rng.range(800.0, 1000.0), rng.range(1.0, 2.4)));
        }
        out
    }
}

impl Default for View {
    fn default() -> View {
        View::new()
    }
}

fn spark(at: Vec3, v: Vec3, t: f32, life: f32) -> Spark {
    Spark {
        pos: [at.x, at.y, at.z, life],
        vel: [v.x, v.y, v.z, t],
    }
}

pub fn instance(log: &Log, tile: u32, highlight: f32) -> LogInstance {
    let m = Mat4::from_rotation_translation(log.rot, log.pos);
    LogInstance {
        model: m.to_cols_array_2d(),
        dims: [
            log.shape.index() as f32,
            log.radius,
            log.length,
            log.form.taper,
        ],
        lumps: log.form.lumps,
        misc: [
            log.form.bend,
            log.wood.index() as f32,
            (tile % ATLAS_TILES) as f32,
            (tile / ATLAS_TILES) as f32,
        ],
        grid: [
            log.nu as f32,
            log.nv as f32,
            (log.seed % 100_000) as f32,
            highlight,
        ],
    }
}

fn unorm(x: f32) -> u8 {
    (x.clamp(0.0, 1.0) * 255.0 + 0.5) as u8
}

/// A log's burn state as texels, with a one texel border: around wraps, along clamps.
fn tile_of(log: &Log, tile: u32) -> LogTile {
    let (nu, nv) = (log.nu, log.nv);
    let (w, h) = (nu as u32 + 2, nv as u32 + 2);
    let cap = log.depth_capacity();
    let water_full =
        (log.moisture * log.wood.params().density * wet_depth(log.shape, log.radius)).max(1e-6);
    let mut a = vec![[0u8; 4]; (w * h) as usize];
    let mut b = vec![[0u8; 4]; (w * h) as usize];
    for ty in 0..h {
        let iv = (ty as i32 - 1).clamp(0, nv as i32 - 1) as usize;
        for tx in 0..w {
            let iu = ((tx as i32 - 1).rem_euclid(nu as i32)) as usize;
            let c = log.cell(iu, iv);
            let i = (ty * w + tx) as usize;
            a[i] = [
                unorm(c.t / 1200.0),
                unorm(c.char_ / 0.004),
                unorm(c.lost / cap),
                unorm(c.flame),
            ];
            b[i] = [
                unorm(c.bark),
                unorm(c.ash),
                unorm(c.water / water_full),
                unorm(c.glow * 300.0),
            ];
        }
    }
    LogTile { tile, w, h, a, b }
}
