//! The fire itself: wood, air, heat and what people do to it. Deterministic and fixed step,
//! with no graphics. Everything a person or the auto-tender does comes in as a `Command`.

pub mod action;
pub mod air;
pub mod burn;
pub mod coals;
pub mod command;
pub mod hearth;
pub mod log;
pub mod physics;
pub mod preset;
pub mod rng;
pub mod save;
pub mod sheet;
pub mod site;
pub mod tender;
pub mod tinder;
pub mod treats;
pub mod wood;

pub use glam;

use glam::Vec3;

use crate::air::Air;
use crate::burn::{BurnOut, Event, Pilot};
use crate::coals::Coals;
use crate::log::Log;
use crate::rng::Rng;
use crate::sheet::Sheet;
use crate::tinder::Tinder;

/// Real seconds between burn ticks.
pub const BURN_TICK: f32 = 0.1;
/// Longest single burn step, sim seconds. Faster time scales take more steps per tick.
const MAX_STEP: f32 = 1.0;

/// Settings that change how the fire runs.
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct Settings {
    /// Sim seconds per real second for burning. Motion always runs in real time.
    pub time_scale: f32,
    /// Whether the computer tends the fire.
    pub auto_tend: bool,
    /// Photos, notes and treats go at real speed whatever the time scale.
    pub treats_real_time: bool,
    /// Nothing burns (while a fire is being built): things still move and settle.
    pub paused: bool,
    /// When it is, outdoors.
    pub time_of_day: site::TimeOfDay,
}

impl Default for Settings {
    fn default() -> Settings {
        Settings {
            time_scale: 1.0,
            auto_tend: false,
            treats_real_time: true,
            paused: false,
            time_of_day: site::TimeOfDay::Night,
        }
    }
}

/// The whole fire. Cloning it is a full snapshot (undo keeps these), and so is
/// `snapshot_bytes`, exactly, for sending to another device.
#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub struct World {
    /// Where the fire is: the fireplace, or a campfire.
    pub site: site::Site,
    /// Unseen props holding things up while building (center, radius): where leaning
    /// sticks meet. Gone once the fire is lit.
    pub props: Vec<(Vec3, f32)>,
    /// Sim seconds burned so far.
    pub time: f64,
    /// Burn ticks so far.
    pub ticks: u64,
    pub logs: Vec<Log>,
    pub tinder: Vec<Tinder>,
    /// Photos and notes in the fire.
    pub sheets: Vec<Sheet>,
    /// Ash flakes that broke off paper since the host last took them.
    #[serde(skip)]
    pub flakes: Vec<Vec3>,
    /// Colorful salt in the flames.
    pub salted: Option<treats::Salted>,
    /// A marshmallow being toasted.
    pub marshmallow: Option<treats::Marshmallow>,
    /// Logs as solid bodies. Not kept in a snapshot: rebuilt from the logs.
    #[serde(skip)]
    pub physics: physics::Physics,
    /// Things being done that take a moment (poking, rolling, carrying).
    pub actions: Vec<action::Action>,
    /// The poker's pose while it is out: tip, and direction back along the handle.
    pub tool: Option<(Vec3, Vec3)>,
    /// The top of the fire bed, for paper to rest on.
    pub support: sheet::Support,
    support_age: u32,
    /// The top of the fire bed as it is now, for working out where things being placed
    /// would go. Kept apart from `support`, so looking never changes the fire.
    #[serde(skip)]
    pub place: sheet::Support,
    pub coals: Coals,
    pub air: Air,
    pub pilots: Vec<Pilot>,
    pub rng: Rng,
    pub settings: Settings,
    /// Things that happened since the host last took them.
    #[serde(skip)]
    pub events: Vec<Event>,
    /// Smoke from the last tick: (where, kg per second).
    #[serde(skip)]
    pub smoke: Vec<(Vec3, f32)>,
    next_id: u32,
    /// Which cells of each log touch another log, and steps since worked out.
    contacts: Vec<Vec<Option<usize>>>,
    contact_age: u32,
    /// When the auto-tender last looked, sim seconds.
    tended_at: f64,
    /// Motion steps so far. Every `STEPS_PER_TICK`th one is also a burn tick.
    pub steps: u64,
    /// Real time not yet stepped.
    pending: f32,
}

/// Real seconds per motion step.
pub const MOTION_STEP: f32 = 1.0 / 60.0;
/// Motion steps to a burn tick (BURN_TICK real seconds).
pub const STEPS_PER_TICK: u64 = 6;

impl World {
    pub fn new(seed: u64) -> World {
        World {
            site: site::Site::Hearth,
            props: Vec::new(),
            time: 0.0,
            ticks: 0,
            logs: Vec::new(),
            tinder: Vec::new(),
            sheets: Vec::new(),
            flakes: Vec::new(),
            salted: None,
            marshmallow: None,
            physics: physics::Physics::default(),
            actions: Vec::new(),
            tool: None,
            support: sheet::Support::default(),
            support_age: u32::MAX,
            place: sheet::Support::default(),
            coals: Coals::default(),
            air: Air::default(),
            pilots: Vec::new(),
            rng: Rng::new(seed),
            settings: Settings::default(),
            events: Vec::new(),
            smoke: Vec::new(),
            next_id: 1,
            tended_at: 0.0,
            contacts: Vec::new(),
            contact_age: 0,
            steps: 0,
            pending: 0.0,
        }
    }

    /// An empty fire at a site.
    pub fn at_site(seed: u64, site: site::Site) -> World {
        let mut w = World::new(seed);
        w.set_site(site);
        w
    }

    /// Moves to a site, with nothing in it yet.
    pub(crate) fn set_site(&mut self, site: site::Site) {
        self.site = site;
        self.air.open = site.open();
        self.physics = physics::Physics::for_site(site);
        self.support.site = site;
        self.support_age = u32::MAX;
        self.place.site = site;
    }

    pub fn next_id(&self) -> u32 {
        self.next_id
    }

    pub fn set_next_id(&mut self, id: u32) {
        self.next_id = id;
    }

    pub fn take_id(&mut self) -> u32 {
        let id = self.next_id;
        self.next_id += 1;
        id
    }

    /// Advances by `real_dt` real seconds. Returns how many burn ticks ran.
    pub fn advance(&mut self, real_dt: f32) -> u32 {
        self.pending += real_dt.min(0.25);
        let mut n = 0;
        while self.pending >= MOTION_STEP {
            self.pending -= MOTION_STEP;
            if self.step() {
                n += 1;
            }
        }
        n
    }

    /// One fixed step: things move by MOTION_STEP, and every STEPS_PER_TICK steps the
    /// fire burns a tick. Returns whether it burned. Two fires given the same commands at
    /// the same steps stay the same, step for step (a shared fire relies on it).
    pub fn step(&mut self) -> bool {
        if self.air.blow.is_some() {
            self.air.blow_left -= MOTION_STEP;
            if self.air.blow_left <= 0.0 {
                self.air.blow = None;
            }
        }
        self.step_motion(MOTION_STEP);
        self.steps += 1;
        if self.steps.is_multiple_of(STEPS_PER_TICK) {
            self.tick();
            true
        } else {
            false
        }
    }

    /// The step count and real time not yet stepped: the clock a shared fire keeps
    /// time by. It runs on when the fire is cleared or an earlier one comes back.
    pub fn clock(&self) -> (u64, f32) {
        (self.steps, self.pending)
    }

    pub fn set_clock(&mut self, steps: u64, pending: f32) {
        self.steps = steps;
        self.pending = pending;
    }

    /// The whole fire as bytes, exactly (all but the physics, which is rebuilt from the
    /// logs, and what the host takes each frame: events, flakes, smoke).
    pub fn snapshot_bytes(&self) -> Vec<u8> {
        postcard::to_stdvec(self).expect("a world always serializes")
    }

    /// A fire from `snapshot_bytes`, with its physics to be rebuilt.
    pub fn from_snapshot(bytes: &[u8]) -> Result<World, String> {
        let mut w: World = postcard::from_bytes(bytes).map_err(|e| e.to_string())?;
        w.reset_physics();
        w.rebuild_support();
        Ok(w)
    }

    /// Drops the physics, to be rebuilt from the logs as they lie (as a snapshot does).
    pub fn reset_physics(&mut self) {
        self.physics = physics::Physics::for_site(self.site);
    }

    /// A fingerprint of the whole fire, to check two devices agree.
    pub fn state_hash(&self) -> u64 {
        fnv1a(&self.snapshot_bytes())
    }

    /// Moves what moves by `dt` real seconds.
    pub fn step_motion(&mut self, dt: f32) {
        self.tool = self.step_actions(dt);
        self.physics.set_props(&self.props);
        self.physics.sync_in(&mut self.logs);
        self.physics.set_tool(self.tool);
        self.physics.step();
        self.physics.sync_out(&mut self.logs);
        if self.sheets.is_empty() {
            self.support_age = u32::MAX;
            return;
        }
        // The bed changes slowly as logs burn: rebuild its shape now and then.
        if self.support_age > 30 {
            let coals = &self.coals;
            let coal_top = |x: f32, z: f32| {
                let (cx, _, cz) = air::cell_of(Vec3::new(x, 0.0, z));
                coals.height(cx, cz)
            };
            self.support.rebuild(&self.logs, coal_top);
            self.support_age = 0;
        }
        self.support_age += 1;
        for s in &mut self.sheets {
            s.step_motion(&self.support, &self.air, dt);
        }
    }

    /// One burn tick: BURN_TICK real seconds, time scale sim seconds.
    pub fn tick(&mut self) {
        if self.settings.paused {
            self.ticks += 1;
            return;
        }
        let sim_dt = BURN_TICK * self.settings.time_scale.max(0.0);
        self.smoke.clear();
        // A zero time scale holds the burn still (no zero-length steps).
        if sim_dt > 0.0 {
            let steps = (sim_dt / MAX_STEP).ceil().max(1.0) as usize;
            let dt = sim_dt / steps as f32;
            for _ in 0..steps {
                self.burn_step(dt);
            }
        }
        // Paper burns at its own pace, real time unless asked otherwise.
        let paper_dt = if self.settings.treats_real_time {
            BURN_TICK
        } else {
            sim_dt
        };
        let steps = if paper_dt > 0.0 {
            (paper_dt / MAX_STEP).ceil().max(1.0) as usize
        } else {
            0
        };
        for _ in 0..steps {
            for s in &mut self.sheets {
                s.step_burn(
                    &self.air,
                    paper_dt / steps as f32,
                    &mut self.rng,
                    &mut self.events,
                    &mut self.flakes,
                );
            }
        }
        self.sheets.retain(|s| !s.done());
        self.ticks += 1;
        self.step_treats(sim_dt, paper_dt);
        self.tend();
    }

    /// Runs `secs` sim seconds as fast as it can, as for warming up a preset fire.
    pub fn fast_forward(&mut self, secs: f32) {
        let mut left = secs;
        while left > 0.0 {
            let dt = left.min(MAX_STEP);
            self.burn_step(dt);
            left -= dt;
        }
        self.events.clear();
    }

    fn burn_step(&mut self, dt: f32) {
        self.air.begin();
        burn::emit(&self.logs, &mut self.air);
        for t in &self.tinder {
            t.emit(&mut self.air);
        }
        self.coals.emit(&mut self.air);
        for p in &self.pilots {
            self.air.add_heat(p.at, 60.0);
        }
        for s in &self.sheets {
            for (p, w) in s.flames() {
                self.air.add_flame(p, w * 0.62);
                self.air.add_flame_glow(p + Vec3::Y * 0.02, w * 0.3);
            }
        }
        self.air.solve();

        // Burning tinder licks whatever is over and around it.
        let mut pilots = self.pilots.clone();
        for t in &self.tinder {
            if t.flame > 0.05 {
                let q = t.power();
                pilots.push(Pilot {
                    at: t.pos,
                    radius: t.size() * 1.4,
                    height: (0.235 * (q / 1000.0).powf(0.4)).clamp(0.05, 0.5),
                    left: 0.0,
                    flux: 45_000.0 * t.flame,
                });
            }
        }
        // Which logs touch where: refreshed now and then, as logs rarely move.
        if self.contact_age == 0 || self.contacts.len() != self.logs.len() {
            self.contacts = burn::contacts(&self.logs);
        }
        self.contact_age = (self.contact_age + 1) % 10;
        let hots: Vec<(f32, f32)> = self.logs.iter().map(burn::hot_of).collect();
        let mut out = BurnOut::default();
        for (i, log) in self.logs.iter_mut().enumerate() {
            let touch: Vec<burn::Touch> = self.contacts[i]
                .iter()
                .map(|t| t.and_then(|j| hots.get(j).map(|h| (j, h.0, h.1))))
                .collect();
            burn::step_log(
                log,
                &self.air,
                &pilots,
                &touch,
                dt,
                &mut self.rng,
                &mut self.events,
                &mut out,
            );
        }
        let air = &self.air;
        let pilots = &self.pilots;
        let events = &mut self.events;
        self.tinder.retain_mut(|t| t.step(air, pilots, dt, events));
        for (p, kg) in out.spall {
            self.coals.drop(p, kg, 650.0);
        }
        self.coals
            .step(&self.air, dt, &mut self.rng, &mut self.events);
        self.smoke.extend(out.smoke);
        for p in &mut self.pilots {
            p.left -= dt;
        }
        self.pilots.retain(|p| p.left > 0.0);
        self.break_logs();
        self.time += dt as f64;
    }

    /// Logs that have burned through somewhere break there, and what is nearly gone
    /// crumbles into the coals.
    fn break_logs(&mut self) {
        let mut i = 0;
        while i < self.logs.len() {
            let log = &self.logs[i];
            if log.remaining() < 0.12 || (log.length < 0.05 && log.remaining() < 0.4) {
                let log = self.logs.remove(i);
                self.crumble(&log);
                continue;
            }
            let cap = log.depth_capacity();
            let mut cut = None;
            for iv in 1..log.nv.saturating_sub(1) {
                let mean = (0..log.nu).map(|iu| log.cell(iu, iv).lost).sum::<f32>() / log.nu as f32;
                if mean > cap * 0.88 {
                    cut = Some(iv);
                    break;
                }
            }
            if let Some(iv) = cut {
                let log = self.logs.remove(i);
                let (a, b) = self.split(log, iv);
                self.events.push(Event::Fall {
                    at: a.pos.lerp(b.pos, 0.5),
                    size: 1.0,
                });
                for piece in [a, b] {
                    if piece.nv >= 2 && piece.length > 0.03 {
                        self.logs.push(piece);
                    } else {
                        self.crumble(&piece);
                    }
                }
                continue;
            }
            i += 1;
        }
    }

    /// What is left of a log goes into the coal bed under it.
    fn crumble(&mut self, log: &Log) {
        let kg = log.mass() * log.wood.params().char_yield.max(0.2) + 0.002;
        let n = 4;
        // Coals are as hot as the hotter half of what they came from.
        let mut ts: Vec<f32> = log.cells.iter().map(|c| c.t).collect();
        ts.sort_by(f32::total_cmp);
        let t = ts[ts.len() * 3 / 4];
        for k in 0..n {
            let v = (k as f32 + 0.5) / n as f32 - 0.5;
            let p = log.pos + log.axis() * v * log.length;
            self.coals.drop(p, kg / n as f32, t);
        }
        self.events.push(Event::Fall {
            at: log.pos,
            size: 0.6,
        });
    }

    /// Splits a log at ring `iv`: cells before it and after it become two logs.
    fn split(&mut self, log: Log, iv: usize) -> (Log, Log) {
        let make = |w: &mut World, from: usize, to: usize| {
            let mut l = log.clone();
            l.id = w.take_id();
            let n = to - from;
            l.nv = n;
            l.cells = log.cells[from * log.nu..to * log.nu].to_vec();
            let v0 = from as f32 / log.nv as f32;
            let v1 = to as f32 / log.nv as f32;
            l.length = log.length * (v1 - v0);
            let mid = (v0 + v1) * 0.5 - 0.5;
            l.pos = log.pos + log.axis() * mid * log.length;
            let span = log.span.1 - log.span.0;
            l.span = (log.span.0 + v0 * span, log.span.0 + v1 * span);
            l
        };
        let a = make(self, 0, iv);
        let b = make(self, iv + 1, log.nv);
        let gone = &log.cells[iv * log.nu..(iv + 1) * log.nu];
        let kg: f32 = gone.iter().map(|c| c.char_).sum::<f32>() * log.cell_area() * 200.0;
        let at = log.pos + log.axis() * ((iv as f32 + 0.5) / log.nv as f32 - 0.5) * log.length;
        self.coals.drop(at, kg + 0.003, 600.0);
        (a, b)
    }

    /// A match or similar held at `at` for `secs`.
    pub fn light(&mut self, at: Vec3, secs: f32) {
        self.pilots.push(Pilot {
            at,
            radius: 0.06,
            height: 0.05,
            left: secs,
            flux: 35_000.0,
        });
    }

    /// Rebuilds `place`, the shape of the fire bed now, for picking where things go.
    pub fn rebuild_support(&mut self) {
        let coals = &self.coals;
        let coal_top = |x: f32, z: f32| {
            let (cx, _, cz) = air::cell_of(Vec3::new(x, 0.0, z));
            coals.height(cx, cz)
        };
        self.place.site = self.site;
        self.place.rebuild(&self.logs, coal_top);
    }

    /// Lets the logs settle where they lie, without burning (after building a fire).
    pub fn settle(&mut self, secs: f32) {
        let steps = (secs / MOTION_STEP) as usize;
        for _ in 0..steps {
            self.physics.set_props(&self.props);
            self.physics.sync_in(&mut self.logs);
            self.physics.step();
            self.physics.sync_out(&mut self.logs);
            if self.physics.resting() {
                break;
            }
        }
    }

    /// Total heat output, watts: flames, embers and coals.
    pub fn power(&self) -> f32 {
        let flames = self.air.total_heat() / 0.62;
        let coals: f32 = self.coals.piles.iter().map(|p| p.glow).sum::<f32>() * 30.0e6;
        flames + coals
    }

    /// A one line summary, for logs and tests.
    pub fn summary(&self) -> String {
        let lit = self
            .logs
            .iter()
            .map(|l| l.cells.iter().filter(|c| c.flame > 0.1).count())
            .sum::<usize>();
        let wood: f32 = self.logs.iter().map(|l| l.mass()).sum();
        let hottest = self
            .logs
            .iter()
            .flat_map(|l| l.cells.iter().map(|c| c.t))
            .fold(0.0f32, f32::max);
        format!(
            "t {:.0}s logs {} wood {:.2}kg tinder {} flaming {} hottest {:.0}C power {:.1}kW coal {:.3}kg ash {:.3}kg",
            self.time,
            self.logs.len(),
            wood,
            self.tinder.len(),
            lit,
            hottest,
            self.power() / 1000.0,
            self.coals.total_coal(),
            self.coals.total_ash(),
        )
    }
}

/// FNV-1a, 64 bit: a quick fingerprint of some bytes.
pub fn fnv1a(bytes: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for &b in bytes {
        h ^= b as u64;
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    h
}
