//! Doing things to the fire, all the same way: pick what to do, and a see-through ghost
//! shows it in the fire. Drag (or tap) to put the ghost where you want it, turn it if it
//! is a log, then confirm, and it plays out (the poker slides in, a hand brings the log).
//! Every ghost stays somewhere sensible: logs on the fire, a marshmallow in front of it,
//! a photo lying on top.

use glam::{Quat, Vec2, Vec3};
use pyrenity_sim::World;
use pyrenity_sim::command::Command;
use pyrenity_sim::hearth::*;
use pyrenity_sim::log::{Log, Shape};
use pyrenity_sim::sheet::SheetKind;
use pyrenity_sim::tinder::TinderKind;
use pyrenity_sim::treats::Salt;
use pyrenity_sim::wood::Wood;

use crate::App;
use crate::camera::Camera;
use crate::meshgen::{Mesh, mat};

/// Something to do in the fire.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Poke,
    Roll,
    Move,
    TakeOut,
    AddLog,
    Kindling,
    Tinder,
    Match,
    Bellows,
    Salt,
    Marshmallow,
    Photo { image: u32 },
    Note { note: u32 },
}

impl Action {
    pub fn title(self) -> &'static str {
        match self {
            Action::Poke => "Poke the fire",
            Action::Roll => "Turn a log over",
            Action::Move => "Move a log",
            Action::TakeOut => "Take a log out",
            Action::AddLog => "Add a log",
            Action::Kindling | Action::Tinder => "Add tinder or kindling",
            Action::Match => "Light the fire",
            Action::Bellows => "Bellows",
            Action::Salt => "Colorful salt",
            Action::Marshmallow => "Roast a marshmallow",
            Action::Photo { .. } => "Burn a photo",
            Action::Note { .. } => "Burn a note",
        }
    }

    pub fn hint(self) -> &'static str {
        match self {
            Action::Poke => "Drag to aim the poker.",
            Action::Roll | Action::TakeOut => "Tap the log you mean.",
            Action::Move => "Tap a log, then drag it where it should go.",
            Action::Match => "Drag to where it should catch.",
            Action::Bellows => "Drag to aim the air.",
            Action::Salt => "Drag to where it should land.",
            Action::Marshmallow => "Drag to hold it nearer or farther from the flames.",
            _ => "Drag to place it.",
        }
    }

    /// The confirm button's word.
    pub fn verb(self) -> &'static str {
        match self {
            Action::Poke => "Poke",
            Action::Roll => "Turn it",
            Action::Move => "Move it",
            Action::TakeOut => "Take it out",
            Action::AddLog => "Add it",
            Action::Kindling | Action::Tinder => "Set it here",
            Action::Match => "Strike",
            Action::Bellows => "Puff",
            Action::Salt => "Toss",
            Action::Marshmallow => "Hold it here",
            Action::Photo { .. } | Action::Note { .. } => "Lay it on",
        }
    }

    /// Whether it stays chosen after being done (tools), or is done once (things added).
    pub fn repeats(self) -> bool {
        matches!(
            self,
            Action::Poke
                | Action::Roll
                | Action::TakeOut
                | Action::Match
                | Action::Bellows
                | Action::Salt
        )
    }

    /// A log ghost, turned and settled like a real log.
    pub fn is_log(self) -> bool {
        matches!(self, Action::AddLog | Action::Kindling | Action::Move)
    }

    /// Works on a log that is already there.
    pub fn picks_log(self) -> bool {
        matches!(self, Action::Roll | Action::TakeOut | Action::Move)
    }
}

/// How new logs go in: one at a time, or a few laid together as a start to a fire.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Lay {
    #[default]
    One,
    /// Two side by side.
    Pair,
    /// Two apart and one across on top.
    Across,
    /// A layer of a log cabin: two apart, two across them.
    Square,
    /// Three leaning in to meet over the spot.
    Teepee,
}

impl Lay {
    pub const ALL: [Lay; 5] = [Lay::One, Lay::Pair, Lay::Across, Lay::Square, Lay::Teepee];

    pub fn name(self) -> &'static str {
        match self {
            Lay::One => "one",
            Lay::Pair => "pair",
            Lay::Across => "across",
            Lay::Square => "square",
            Lay::Teepee => "teepee",
        }
    }

    pub fn from_name(s: &str) -> Option<Lay> {
        Lay::ALL.into_iter().find(|l| l.name() == s)
    }
}

/// Where doing things is up to, and the choices for what gets added.
#[derive(Clone, Debug)]
pub struct Tending {
    pub action: Option<Action>,
    /// Where the ghost is.
    pub spot: Option<Vec3>,
    /// Logs: turned by hand, radians. None for the natural way.
    pub yaw: Option<f32>,
    /// The log worked on (turn over, take out, move).
    pub target: Option<u32>,
    /// A log ghost's resting place, once worked out.
    pub settled: Option<(Vec3, Quat)>,
    /// The resting place needs working out again.
    pub stale: bool,
    /// Why it cannot be done here, if it cannot.
    pub problem: Option<&'static str>,
    /// A finger or the mouse is moving the ghost.
    pub dragging: bool,
    /// Building a fire from nothing: come back to the build bar after each thing.
    pub building: bool,
    pub wood: Wood,
    pub shape: Shape,
    /// 0 small, 1 medium, 2 big.
    pub size: u32,
    pub damp: bool,
    pub tinder: TinderKind,
    /// Tinder and kindling size: 0 small, 1 medium, 2 large.
    pub tinder_size: u32,
    /// Logs and kindling leaning in (for a teepee), rather than lying.
    pub lean: bool,
    /// New logs one at a time or a few together.
    pub lay: Lay,
    /// A few logs laid together: where each will rest, once worked out.
    pub group: Vec<(Vec3, Quat)>,
    /// Where each of a few logs is drawn, gliding after where it should be.
    shown_group: Vec<(Vec3, Quat)>,
    /// A long lighter rather than a match.
    pub lighter: bool,
    /// The lighting step after building: nothing burned before it.
    pub lighting: bool,
    pub salt: Salt,
    /// Where a log ghost is drawn, gliding after where it should be.
    shown: Option<(Vec3, Quat)>,
    since_settle: f32,
    last_poke: f32,
}

impl Default for Tending {
    fn default() -> Tending {
        Tending {
            action: None,
            spot: None,
            yaw: None,
            target: None,
            settled: None,
            stale: false,
            problem: None,
            dragging: false,
            building: false,
            wood: Wood::Oak,
            shape: Shape::Round,
            size: 1,
            damp: false,
            tinder: TinderKind::Paper,
            tinder_size: 1,
            lean: false,
            lay: Lay::One,
            group: Vec::new(),
            shown_group: Vec::new(),
            lighter: false,
            lighting: false,
            salt: Salt::Copper,
            shown: None,
            since_settle: 0.0,
            last_poke: -10.0,
        }
    }
}

impl Tending {
    /// Radius and length of a new log of the chosen size and shape.
    pub fn dims(&self) -> (f32, f32) {
        let r = match self.size {
            0 => 0.04,
            2 => 0.07,
            _ => 0.055,
        };
        let r = match self.shape {
            Shape::Round => r,
            Shape::Half => r * 1.25,
            Shape::Quarter => r * 1.5,
        };
        (r, 0.32 + r * 1.5)
    }

    /// Radius and length of kindling of the chosen size.
    pub fn kindling_dims(&self) -> (f32, f32) {
        match self.tinder_size {
            0 => (0.022, 0.24),
            2 => (0.04, 0.36),
            _ => (0.03, 0.3),
        }
    }

    /// Tinder's size, 1 the usual.
    pub fn tinder_scale(&self) -> f32 {
        match self.tinder_size {
            0 => 0.7,
            2 => 1.7,
            _ => 1.0,
        }
    }
}

/// How high the pile may go before it would topple, by site.
fn height_cap(world: &World) -> f32 {
    match world.site {
        pyrenity_sim::site::Site::Hearth => 0.42,
        pyrenity_sim::site::Site::Castle => 0.55,
        pyrenity_sim::site::Site::Campfire | pyrenity_sim::site::Site::Beach => 0.55,
    }
}

/// How full of wood the fire is, 0 to 1 (1 is full).
pub fn fullness(world: &World) -> f32 {
    fullness_adding(world, 0.0, 0)
}

/// How full the fire would be with `n` more logs of `vol` cubic meters in all.
pub fn fullness_adding(world: &World, vol: f32, n: usize) -> f32 {
    let vol: f32 = vol
        + world
            .logs
            .iter()
            .map(|l| std::f32::consts::PI * l.radius * l.radius * l.length * l.remaining())
            .sum::<f32>();
    let k = match world.site {
        pyrenity_sim::site::Site::Hearth => 1.0,
        pyrenity_sim::site::Site::Castle => 2.2,
        pyrenity_sim::site::Site::Campfire | pyrenity_sim::site::Site::Beach => 2.6,
    };
    (vol / (MAX_WOOD_M3 * k)).max((world.logs.len() + n) as f32 / (MAX_LOGS as f32 * k))
}

/// A log spot kept so the whole log (not just its middle) stays inside, for a log of
/// half length `half` and radius `r` lying along `yaw`.
fn keep_log_in(world: &World, p: Vec3, yaw: f32, half: f32, r: f32) -> Vec3 {
    let ex = yaw.cos().abs() * half + r;
    let ez = yaw.sin().abs() * half + r;
    let q = match world.site {
        pyrenity_sim::site::Site::Hearth | pyrenity_sim::site::Site::Castle => {
            let fb = world.site.firebox().unwrap_or(Firebox::HEARTH);
            // A log longer than the firebox is deep, lying front to back: the middle.
            let (lo, hi) = (-fb.depth + ez + 0.02, -0.03 - ez * 0.5);
            let z = if lo <= hi {
                p.z.clamp(lo, hi)
            } else {
                (lo + hi) * 0.5
            };
            let hw = (fb.half_width_at(z) - ex - 0.02).max(0.0);
            Vec3::new(p.x.clamp(-hw, hw), p.y, z)
        }
        pyrenity_sim::site::Site::Campfire | pyrenity_sim::site::Site::Beach => {
            world.site.clamp_xz(p, ex.max(ez) + 0.02)
        }
    };
    let (h, _) = world.support.at(q.x, q.z);
    Vec3::new(q.x, h, q.z)
}

/// How much wood the fireplace holds before it is full.
const MAX_WOOD_M3: f32 = 0.03;
const MAX_LOGS: usize = 16;

/// Whether there is room for another log. A campfire's ring holds far more.
pub fn room_for_log(world: &World) -> bool {
    fullness(world) < 1.0
}

/// Where a ray first enters a log: (log id, distance).
pub fn pick_log(world: &World, from: Vec3, dir: Vec3) -> Option<(u32, f32)> {
    let mut best: Option<(u32, f32)> = None;
    for log in &world.logs {
        let to = log.pos - from;
        let t_mid = to.dot(dir);
        let miss = (to - dir * t_mid).length();
        if miss > log.length * 0.6 + log.radius * 2.0 {
            continue;
        }
        let start = (t_mid - log.length).max(0.0);
        let end = t_mid + log.length;
        let mut t = start;
        while t < end {
            // Logs are a touch easier to hit than their exact shape.
            if log.push_out(from + dir * t, 0.012).is_some() {
                if best.is_none_or(|b| t < b.1) {
                    best = Some((log.id, t));
                }
                break;
            }
            t += 0.004;
        }
    }
    best
}

/// Where a ray meets the top of the fire bed. Pointing past it, the nearest spot on it.
pub fn pick_bed(world: &World, from: Vec3, dir: Vec3) -> Vec3 {
    let mut t = 0.0;
    while t < 8.0 {
        let p = from + dir * t;
        if world.site.inside(p, 0.06) {
            let (h, _) = world.support.at(p.x, p.z);
            if p.y <= h {
                return clamp_to_bed(world, p, 0.04);
            }
        }
        if p.y < -0.2 {
            break;
        }
        t += 0.004;
    }
    // Missed: where the ray crosses the height of the grate, kept inside.
    let y = GRATE_Y + 0.05;
    let t = if dir.y.abs() > 1e-4 {
        ((y - from.y) / dir.y).max(0.0)
    } else {
        1.0
    };
    clamp_to_bed(world, from + dir * t, 0.04)
}

/// Where a ray first touches something in the fire: a log anywhere on it (low down on
/// its front, or its underside through a gap), tinder, or the grate or ground beneath.
/// For a match or the poker, to reach low and under the pile, not just its top.
pub fn pick_reach(world: &World, from: Vec3, dir: Vec3) -> Vec3 {
    let mut t = 0.0;
    let mut entered = false;
    while t < 8.0 {
        let p = from + dir * t;
        if world.site.inside(p, 0.08) {
            entered = true;
            let floor = if world.site.outdoors() {
                world.site.ground_y(p.x, p.z)
            } else {
                world.site.bed_y()
            };
            if p.y <= floor {
                let q = world.site.clamp_xz(p, 0.03);
                return Vec3::new(q.x, floor, q.z);
            }
            if world.logs.iter().any(|l| l.push_out(p, 0.004).is_some()) {
                return world.site.clamp_xz(p - dir * 0.006, 0.02);
            }
            if world
                .tinder
                .iter()
                .any(|k| (k.pos - p).length() < k.size() * 0.45)
            {
                return p;
            }
        } else if entered {
            break;
        }
        if p.y < -0.2 {
            break;
        }
        t += 0.005;
    }
    pick_bed(world, from, dir)
}

/// A spot kept inside the firebox, on top of what is there.
fn clamp_to_bed(world: &World, p: Vec3, margin: f32) -> Vec3 {
    let q = world.site.clamp_xz(p, margin + 0.02);
    let (h, _) = world.support.at(q.x, q.z);
    Vec3::new(q.x, h, q.z)
}

/// Where a log set down at `pos` (turned `rot`) comes to rest, found by letting it fall
/// in a copy of the fire.
pub fn settle_preview(world: &World, log: Log) -> (Vec3, Quat) {
    let mut w = world.clone();
    w.actions.clear();
    w.logs.retain(|l| l.id != log.id);
    let id = log.id;
    w.logs.push(log);
    w.settle(1.5);
    w.logs
        .iter()
        .find(|l| l.id == id)
        .map(|l| (l.pos, l.rot))
        .unwrap_or((Vec3::ZERO, Quat::IDENTITY))
}

/// Where a few logs set down together come to rest.
pub fn settle_group(world: &World, logs: &[Log]) -> Vec<(Vec3, Quat)> {
    let mut w = world.clone();
    w.actions.clear();
    for (i, log) in logs.iter().enumerate() {
        let mut l = log.clone();
        l.id = u32::MAX - i as u32;
        w.logs.push(l);
    }
    w.settle(1.5);
    (0..logs.len())
        .map(|i| {
            let id = u32::MAX - i as u32;
            w.logs
                .iter()
                .find(|l| l.id == id)
                .map(|l| (l.pos, l.rot))
                .unwrap_or((logs[i].pos, logs[i].rot))
        })
        .collect()
}

/// The way a log lies across the room: its yaw, radians.
fn yaw_of(rot: Quat) -> f32 {
    let a = rot * Vec3::X;
    (-a.z).atan2(a.x)
}

/// The poker's angle in: from the front and a little to the right, from above.
const POKE_DIR: Vec3 = Vec3::new(-0.45, -0.4, -1.0);

impl App {
    /// A view for doing things: the fire bed near, from a little above.
    pub fn tend_camera(&self) -> Camera {
        let aspect = self.renderer.aspect();
        let paper = matches!(
            self.tending.action,
            Some(Action::Photo { .. } | Action::Note { .. })
        );
        let close = self.tending.action == Some(Action::Marshmallow);
        let mut c = Camera {
            eye: Vec3::new(0.0, 0.85, 0.85),
            target: Vec3::new(0.0, 0.08, -0.2),
            fov_y: 42f32.to_radians(),
        };
        if close {
            c.eye = Vec3::new(0.08, 0.62, 0.62);
            c.target = Vec3::new(0.0, 0.16, -0.16);
        }
        // Tall screens: the whole firebox across, the fire low in the view so the strip
        // of choices at the top does not cover it.
        if aspect < 1.2 {
            c.eye = Vec3::new(0.0, 0.95, 1.3);
            c.target = Vec3::new(0.0, 0.34, -0.2);
            if close {
                c.eye = Vec3::new(0.06, 0.72, 0.88);
                c.target = Vec3::new(0.0, 0.3, -0.16);
            }
        }
        // Outdoors the ring is wider: further back and higher.
        if self.world.site.outdoors() && !paper && !close {
            c.eye = if aspect < 1.2 {
                Vec3::new(0.0, 1.55, 1.55)
            } else {
                Vec3::new(0.0, 1.2, 1.0)
            };
            c.target = Vec3::new(0.0, if aspect < 1.2 { 0.25 } else { 0.05 }, -0.25);
        }
        // Paper: looking down onto the top of the fire, where it will lie.
        if paper {
            c.eye = Vec3::new(0.0, 0.62, if aspect < 1.2 { 0.62 } else { 0.42 });
            c.target = Vec3::new(0.0, 0.12, -0.13);
        }
        c
    }

    fn pointer_ray(&self, p: Vec2) -> (Vec3, Vec3) {
        let (w, h) = self.renderer.size();
        let ndc = Vec2::new(p.x / w as f32 * 2.0 - 1.0, 1.0 - p.y / h as f32 * 2.0);
        self.camera.ray(self.renderer.aspect(), ndc)
    }

    /// Starts doing something: its ghost shows at once, somewhere sensible.
    pub fn begin(&mut self, action: Action) {
        self.world.rebuild_support();
        if self.follow.is_none() {
            self.rig = None;
        }
        let t = &mut self.tending;
        t.action = Some(action);
        t.shown = None;
        t.yaw = None;
        t.target = None;
        t.settled = None;
        t.problem = None;
        t.dragging = false;
        t.stale = true;
        t.since_settle = 10.0;
        let bed = |x: f32, z: f32| clamp_to_bed(&self.world, Vec3::new(x, 0.0, z), 0.04);
        let spot = match action {
            Action::Marshmallow => match self.world.marshmallow {
                Some(m) => m.at,
                None => Vec3::new(0.05, 0.3, -0.03),
            },
            Action::Match => self
                .world
                .tinder
                .iter()
                .find(|t| t.flame <= 0.0)
                .map(|t| t.pos)
                .unwrap_or_else(|| bed(0.0, -0.12)),
            Action::Tinder | Action::Kindling => bed(0.0, -0.18),
            // Paper goes on the crest of the front log (or the front of the bed), where it
            // can be watched as it goes.
            Action::Photo { .. } | Action::Note { .. } => {
                let mut best = bed(0.0, -0.09);
                let mut z = -0.06;
                while z > -0.26 {
                    let p = bed(0.0, z);
                    if p.y > best.y + 0.004 {
                        best = p;
                    } else if p.y < best.y - 0.01 {
                        break;
                    }
                    z -= 0.01;
                }
                best
            }
            _ => bed(0.0, -0.2),
        };
        self.tending.spot = Some(spot);
        if action.picks_log() {
            // The log most in view: high and toward the front.
            self.tending.target = self
                .world
                .logs
                .iter()
                .filter(|l| !l.held)
                .max_by(|a, b| {
                    let s = |l: &Log| l.pos.y + l.pos.z * 0.5 + l.radius;
                    s(a).total_cmp(&s(b))
                })
                .map(|l| l.id);
            if action == Action::Move {
                // Nowhere new yet.
                self.tending.spot = None;
            }
        }
        self.refresh_problem();
    }

    /// Stops doing it, leaving everything as it was.
    pub fn end_action(&mut self) {
        self.tending.action = None;
        self.tending.spot = None;
        self.tending.target = None;
        self.tending.settled = None;
        self.tending.problem = None;
        self.tending.dragging = false;
        self.tending.shown = None;
        self.ghosts.clear();
        self.ghost_mesh = None;
        self.view.highlight = None;
        // Back to the usual view, whatever was steered while doing it.
        if self.follow.is_none() {
            self.rig = None;
        }
    }

    /// The pointer pressed or moved to `p` on the fire while doing something.
    pub fn aim(&mut self, p: Vec2, pressed: bool) {
        let Some(action) = self.tending.action else {
            return;
        };
        let (from, dir) = self.pointer_ray(p);
        match action {
            Action::Roll | Action::TakeOut => {
                if let Some((id, _)) = pick_log(&self.world, from, dir) {
                    self.tending.target = Some(id);
                }
            }
            Action::Move => {
                // A press on a log picks it, unless one is picked and being dragged.
                if pressed
                    && let Some((id, _)) = pick_log(&self.world, from, dir)
                    && (self.tending.target != Some(id) || self.tending.spot.is_none())
                {
                    if self.tending.target != Some(id) {
                        self.tending.target = Some(id);
                        self.tending.spot = None;
                        self.tending.yaw = None;
                        self.tending.settled = None;
                    }
                    return;
                }
                if self.tending.target.is_some() {
                    let p = pick_bed(&self.world, from, dir);
                    self.tending.spot = Some(self.log_spot(p));
                    self.tending.stale = true;
                }
            }
            Action::Marshmallow => {
                // On an upright plane at the front of the fire: never behind it.
                let z = -0.04;
                let t = if dir.z.abs() > 1e-4 {
                    ((z - from.z) / dir.z).max(0.0)
                } else {
                    1.0
                };
                let q = from + dir * t;
                let at = Vec3::new(q.x.clamp(-0.36, 0.36), q.y.clamp(0.16, 0.6), z);
                self.tending.spot = Some(at);
                if self.world.marshmallow.is_some() {
                    let _ = self.world.apply(&Command::Marshmallow { at });
                }
            }
            Action::Match | Action::Poke => {
                self.tending.spot = Some(pick_reach(&self.world, from, dir));
                self.tending.stale = true;
            }
            _ => {
                let p = pick_bed(&self.world, from, dir);
                let p = if action.is_log() { self.log_spot(p) } else { p };
                self.tending.spot = Some(p);
                self.tending.stale = true;
            }
        }
        self.refresh_problem();
    }

    /// A spot for the log ghost, kept so the whole log stays inside.
    fn log_spot(&self, p: Vec3) -> Vec3 {
        let Some(log) = self.ghost_log(p) else {
            return p;
        };
        if self.tending.lean {
            return p;
        }
        let a = log.rot * Vec3::X;
        let yaw = (-a.z).atan2(a.x);
        keep_log_in(&self.world, p, yaw, log.length * 0.5, log.radius)
    }

    /// Turns a log ghost another eighth of the way round.
    pub fn turn_ghost(&mut self) {
        let natural = self.tending.settled.map(|(_, r)| yaw_of(r)).unwrap_or(0.0);
        let y = self.tending.yaw.unwrap_or(natural);
        self.tending.yaw = Some(y + std::f32::consts::FRAC_PI_4);
        self.tending.stale = true;
        self.tending.since_settle = 10.0;
    }

    /// The new log as chosen, at `spot`, not yet settled.
    fn ghost_log(&self, spot: Vec3) -> Option<Log> {
        let action = self.tending.action?;
        // Side to side, as logs are usually laid. Turn it to go across.
        let yaw = self.tending.yaw.unwrap_or(0.0);
        let mut log = match action {
            Action::AddLog => {
                let (r, len) = self.tending.dims();
                Log::new(
                    u32::MAX,
                    self.tending.wood,
                    self.tending.shape,
                    r,
                    len,
                    77,
                    0.1,
                )
            }
            Action::Kindling => {
                let (r, len) = self.tending.kindling_dims();
                Log::new(
                    u32::MAX,
                    kindling_wood(self.tending.wood),
                    Shape::Quarter,
                    r,
                    len,
                    78,
                    0.08,
                )
            }
            Action::Move => {
                let id = self.tending.target?;
                let l = self.world.logs.iter().find(|l| l.id == id)?.clone();
                let yaw = self.tending.yaw.unwrap_or(yaw_of(l.rot));
                let mut l = l;
                l.rot = Quat::from_rotation_y(yaw);
                l.pos = spot + Vec3::Y * (l.radius + 0.03);
                return Some(l);
            }
            _ => return None,
        };
        let roll = if log.shape == Shape::Round {
            0.0
        } else {
            -std::f32::consts::FRAC_PI_2
        };
        log.rot = Quat::from_rotation_y(yaw) * Quat::from_rotation_x(roll);
        log.pos = spot + Vec3::Y * (log.radius + 0.03);
        if self.tending.lean {
            // Foot at the spot, leaning in toward the middle of the fire (turned by hand
            // if wanted), as for a teepee: up to where the sticks meet.
            let c = self.world.site.center();
            let mut inward = Vec3::new(c.x - spot.x, 0.0, c.z - spot.z);
            let d = inward.length().max(0.06);
            if inward.length() < 0.03 {
                inward = Vec3::NEG_Z;
            }
            let inward =
                Quat::from_rotation_y(self.tending.yaw.unwrap_or(0.0)) * inward.normalize();
            let (prop, pr) = self.lean_prop(spot);
            let rise = ((prop.y + pr - spot.y) / d)
                .atan()
                .clamp(30f32.to_radians(), 75f32.to_radians());
            let axis = (inward * rise.cos() + Vec3::Y * rise.sin()).normalize();
            log.rot = Quat::from_rotation_arc(Vec3::X, axis) * Quat::from_rotation_x(roll);
            log.pos = spot + axis * (log.length * 0.5) + Vec3::Y * (log.radius + 0.01);
        }
        Some(log)
    }

    /// Whether new logs go in a few at a time.
    fn laying_group(&self) -> bool {
        self.tending.action == Some(Action::AddLog) && self.tending.lay != Lay::One
    }

    /// A few logs laid together around `spot`, as chosen, not yet settled; and for a
    /// teepee, where they meet (held there while building).
    fn group_logs(&self, spot: Vec3) -> (Vec<Log>, Option<(Vec3, f32)>) {
        let Some(base) = self.ghost_log(spot) else {
            return (Vec::new(), None);
        };
        let (r, len) = (base.radius, base.length);
        let yaw = self.tending.yaw.unwrap_or(0.0);
        let roll = if base.shape == Shape::Round {
            Quat::IDENTITY
        } else {
            Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2)
        };
        let mid = spot + Vec3::Y * (r + 0.03);
        let along = Quat::from_rotation_y(yaw) * Vec3::X;
        let side = Vec3::new(-along.z, 0.0, along.x);
        let flat = |at: Vec3, turn: f32| {
            let mut l = base.clone();
            let y = yaw + turn;
            l.rot = Quat::from_rotation_y(y) * roll;
            let p = keep_log_in(&self.world, at, y, len * 0.5, r);
            l.pos = Vec3::new(p.x, at.y, p.z);
            l
        };
        let up = Vec3::Y * (r * 1.9);
        let quarter = std::f32::consts::FRAC_PI_2;
        match self.tending.lay {
            Lay::One => (vec![base], None),
            Lay::Pair => (
                vec![
                    flat(mid + side * (r * 1.1), 0.0),
                    flat(mid - side * (r * 1.1), 0.0),
                ],
                None,
            ),
            Lay::Across => (
                vec![
                    flat(mid + side * (r * 1.9), 0.0),
                    flat(mid - side * (r * 1.9), 0.0),
                    flat(mid + up, quarter),
                ],
                None,
            ),
            Lay::Square => {
                let gap = len * 0.34;
                (
                    vec![
                        flat(mid + side * gap, 0.0),
                        flat(mid - side * gap, 0.0),
                        flat(mid + along * gap + up, quarter),
                        flat(mid - along * gap + up, quarter),
                    ],
                    None,
                )
            }
            Lay::Teepee => {
                // Three leaning in on a small hub over the middle, held there while
                // building. Each top rests just off the hub, so the logs never start out
                // inside each other; each foot goes as far out as the walls allow that
                // way, standing steeper where there is less room.
                let hub = 0.03;
                let off = hub + r;
                let c = self.world.site.clamp_xz(spot, 0.1);
                let floor = spot.y;
                let ideal = off + len * 62f32.to_radians().cos();
                let mut parts = Vec::with_capacity(3);
                for i in 0..3 {
                    let a = yaw + i as f32 * std::f32::consts::TAU / 3.0;
                    let out = Vec3::new(a.cos(), 0.0, a.sin());
                    // Room across the floor only, tested well up from it, so a low floor
                    // (a campfire's pit) does not cut the search short.
                    let mut d = off + 0.01;
                    while d < ideal && {
                        let q = c + out * (d + 0.005);
                        self.world
                            .site
                            .inside(Vec3::new(q.x, 0.3, q.z), -(r + 0.02))
                    } {
                        d += 0.005;
                    }
                    let run = (d - off).clamp(0.0, len * 0.95);
                    let rise = (run / len).clamp(0.0, 1.0).acos();
                    let axis = (-out * rise.cos() + Vec3::Y * rise.sin()).normalize();
                    let foot = Vec3::new(c.x, floor + r, c.z) + out * d;
                    parts.push((axis, foot));
                }
                let top = parts
                    .iter()
                    .map(|(axis, foot)| (foot + *axis * len).y)
                    .fold(f32::MAX, f32::min);
                let logs = parts
                    .into_iter()
                    .map(|(axis, foot)| {
                        let mut l = base.clone();
                        l.rot = Quat::from_rotation_arc(Vec3::X, axis) * roll;
                        l.pos = foot + axis * (len * 0.5) + Vec3::Y * 0.005;
                        l
                    })
                    .collect();
                (logs, Some((Vec3::new(c.x, top - r, c.z), hub)))
            }
        }
    }

    /// Why a few logs together can't go here, if they can't.
    fn group_problem(&self) -> Option<&'static str> {
        let spot = self.tending.spot?;
        let (logs, _) = self.group_logs(spot);
        let n = logs.len();
        let vol: f32 = logs
            .iter()
            .map(|l| std::f32::consts::PI * l.radius * l.radius * l.length)
            .sum();
        // As for one log: room for all but the last of them.
        if n > 1 && fullness_adding(&self.world, vol * (n - 1) as f32 / n as f32, n - 1) >= 1.0 {
            return Some("Not enough room for all of them. Try fewer, or smaller.");
        }
        if self.tending.group.len() != n {
            return None;
        }
        for &(pos, rot) in &self.tending.group {
            if !self.world.site.inside(pos, -0.02)
                || (self.world.site == pyrenity_sim::site::Site::Hearth && pos.z > -0.03)
            {
                return Some("They would roll out from there.");
            }
            if pos.y > height_cap(&self.world) {
                return Some("Too high: the pile would topple. Try lower down.");
            }
            if self.tending.lay != Lay::Teepee && (rot * Vec3::X).y.abs() > 0.6 {
                return Some("One would stand on end there. Try another spot.");
            }
        }
        None
    }

    /// Each frame laying a few logs together: settles them when still, and draws them.
    fn update_group_ghosts(&mut self, dt: f32, spot: Vec3) {
        let (logs, prop) = self.group_logs(spot);
        let due = !self.tending.dragging || self.tending.since_settle > 0.35;
        if self.tending.stale && due {
            self.world.rebuild_support();
            let mut w = self.world.clone();
            if let Some(p) = prop {
                w.props.push(p);
            }
            self.tending.group = settle_group(&w, &logs);
            self.tending.stale = self.tending.dragging;
            self.tending.since_settle = 0.0;
            self.refresh_problem();
        }
        let ready = !self.tending.dragging && self.tending.group.len() == logs.len();
        let k = 1.0 - (-dt * 16.0).exp();
        let mark = if self.tending.problem.is_some() {
            3.0
        } else {
            2.0
        };
        let glide = self.tending.shown_group.len() == logs.len() && dt > 0.0;
        let mut shown = Vec::with_capacity(logs.len());
        for (i, mut log) in logs.into_iter().enumerate() {
            if ready {
                (log.pos, log.rot) = self.tending.group[i];
            }
            if glide {
                let (p, r) = self.tending.shown_group[i];
                log.pos = p.lerp(log.pos, k);
                log.rot = r.slerp(log.rot, k);
            }
            shown.push((log.pos, log.rot));
            self.ghosts.push(crate::view::instance(&log, 0, mark));
        }
        self.tending.shown_group = shown;
    }

    /// Where leaning sticks meet: the prop already there, or where one would go for a
    /// stick with its foot at `spot` (center, radius).
    fn lean_prop(&self, spot: Vec3) -> (Vec3, f32) {
        if let Some(&p) = self.world.props.first() {
            return p;
        }
        let c = self.world.site.center();
        let _ = spot;
        (Vec3::new(c.x, self.world.site.bed_y() + 0.2, c.z), 0.025)
    }

    /// Why a leaning stick can't go here, if it can't: it must reach where sticks meet.
    fn lean_problem(&self) -> Option<&'static str> {
        let spot = self.tending.spot?;
        let log = self.ghost_log(spot)?;
        let c = self.world.site.center();
        let d = Vec3::new(c.x - spot.x, 0.0, c.z - spot.z).length();
        if d < 0.04 {
            return Some("Too close to the middle to lean. Move it out a little.");
        }
        let (prop, pr) = self.lean_prop(spot);
        let reach = Vec3::new(d, prop.y + pr - spot.y, 0.0).length();
        if reach > log.length * 0.95 {
            return Some("Too far out to reach the middle. Move it closer.");
        }
        None
    }

    fn refresh_problem(&mut self) {
        let t = &self.tending;
        let problem = match t.action {
            Some(Action::AddLog | Action::Kindling) if !room_for_log(&self.world) => {
                Some("The fire is full. Let it burn down a little first.")
            }
            Some(Action::Roll | Action::TakeOut) if t.target.is_none() => Some("Tap a log first."),
            Some(Action::Move) if t.target.is_none() => Some("Tap the log to move."),
            Some(Action::Move) if t.spot.is_none() => Some("Now drag it where it should go."),
            Some(Action::Roll | Action::TakeOut | Action::Move | Action::Poke)
                if self.world.logs.is_empty() =>
            {
                Some("There are no logs yet.")
            }
            Some(Action::AddLog) if self.laying_group() => self.group_problem(),
            Some(Action::AddLog | Action::Kindling) if t.lean && self.lean_problem().is_some() => {
                self.lean_problem()
            }
            Some(a) if a.is_log() => match t.settled {
                Some((pos, _))
                    if !self.world.site.inside(pos, -0.02)
                        || (self.world.site == pyrenity_sim::site::Site::Hearth
                            && pos.z > -0.03) =>
                {
                    Some("It would roll out from there.")
                }
                Some((pos, _)) if pos.y > height_cap(&self.world) => {
                    Some("Too high: the pile would topple. Try lower down.")
                }
                Some((_, rot)) if !t.lean && (rot * Vec3::X).y.abs() > 0.6 => {
                    Some("It would stand on end there. Try another spot.")
                }
                _ => None,
            },
            _ => None,
        };
        self.tending.problem = problem;
    }

    /// Each frame while doing something: works out where a log ghost will rest (when the
    /// finger stops), and builds the ghosts to draw.
    pub fn update_ghosts(&mut self, dt: f32) {
        self.ghosts.clear();
        self.ghost_mesh = None;
        let Some(action) = self.tending.action else {
            self.view.highlight = None;
            return;
        };
        self.view.highlight = if action.picks_log() {
            self.tending.target
        } else {
            None
        };
        let bad = self.tending.problem.is_some();
        self.tending.since_settle += dt;
        if action.is_log() {
            let Some(spot) = self.tending.spot else {
                return;
            };
            if self.laying_group() {
                self.update_group_ghosts(dt, spot);
                return;
            }
            let Some(mut log) = self.ghost_log(spot) else {
                return;
            };
            // Work out the resting place when the ghost is still, or now and then while
            // it moves.
            let due = !self.tending.dragging || self.tending.since_settle > 0.35;
            if self.tending.stale && due {
                self.world.rebuild_support();
                // Leaning: against where the sticks meet, held there while building.
                let mut w = self.world.clone();
                if self.tending.lean && w.props.is_empty() {
                    w.props.push(self.lean_prop(spot));
                }
                let mut settled = settle_preview(&w, log.clone());
                // Stood on end: try it set down lower and turned across.
                if !self.tending.lean && (settled.1 * Vec3::X).y.abs() > 0.6 {
                    let mut again = log.clone();
                    again.pos = spot + Vec3::Y * (log.radius + 0.004);
                    again.rot = Quat::from_rotation_y(std::f32::consts::FRAC_PI_2) * log.rot;
                    let other = settle_preview(&w, again);
                    if (other.1 * Vec3::X).y.abs() < 0.6 {
                        settled = other;
                    }
                }
                self.tending.settled = Some(settled);
                self.tending.stale = self.tending.dragging;
                self.tending.since_settle = 0.0;
                self.refresh_problem();
            }
            if !self.tending.dragging
                && let Some((pos, rot)) = self.tending.settled
            {
                log.pos = pos;
                log.rot = rot;
            }
            // Glide to it rather than jump.
            let k = 1.0 - (-dt * 16.0).exp();
            let (pos, rot) = match self.tending.shown {
                Some((p, r)) if dt > 0.0 => (p.lerp(log.pos, k), r.slerp(log.rot, k)),
                _ => (log.pos, log.rot),
            };
            self.tending.shown = Some((pos, rot));
            log.pos = pos;
            log.rot = rot;
            let mark = if self.tending.problem.is_some() {
                3.0
            } else {
                2.0
            };
            self.ghosts.push(crate::view::instance(&log, 0, mark));
            return;
        }
        let Some(spot) = self.tending.spot else {
            return;
        };
        let mut m = Mesh::default();
        match action {
            Action::Poke => {
                let tip = spot + Vec3::Y * 0.01;
                let back = -POKE_DIR.normalize();
                m.rod(
                    tip,
                    tip + back * pyrenity_sim::physics::POKER_LEN,
                    0.009,
                    8,
                    mat::IRON,
                );
                m.sphere(tip + back * 0.004, 0.012, mat::IRON);
            }
            Action::Match => {
                let tip = spot + Vec3::Y * 0.015;
                let back = Vec3::new(0.25, 0.5, 1.0).normalize();
                if self.tending.lighter {
                    // A long lighter: a slim wand and a grip.
                    m.rod(tip, tip + back * 0.22, 0.004, 8, mat::BRASS);
                    m.tinted_box(
                        tip + back * 0.28,
                        Vec3::new(0.012, 0.018, 0.06),
                        Quat::from_rotation_arc(Vec3::Z, back),
                        0.58,
                        0.5,
                    );
                } else {
                    m.rod(tip, tip + back * 0.07, 0.0025, 6, mat::STICK);
                    m.tinted_sphere(tip, 0.005, 0.0, 0.7);
                }
            }
            Action::Bellows => {
                let nozzle = spot + Vec3::new(0.0, 0.03, 0.07);
                let from = Vec3::new(spot.x * 0.6, 0.1, 0.32);
                m.rod(nozzle, from, 0.01, 8, mat::BRASS);
                let back = (from - nozzle).normalize();
                let side = back.cross(Vec3::Y).normalize();
                let c = from + back * 0.08;
                m.rounded_box(
                    c - Vec3::new(0.07, 0.015, 0.08) - side * 0.0,
                    c + Vec3::new(0.07, 0.015, 0.08),
                    0.01,
                    mat::MANTEL,
                );
            }
            Action::Salt => {
                let (hue, _) = salt_color(self.tending.salt);
                let hand = spot + Vec3::Y * 0.28;
                m.tinted_sphere(hand, 0.024, hue, 0.95);
                for k in 0..6 {
                    let a = k as f32 * 1.7;
                    let p =
                        hand + Vec3::new(a.cos() * 0.01, -0.04 - 0.035 * k as f32, a.sin() * 0.01);
                    m.tinted_sphere(p, 0.0035, hue, 0.9);
                }
            }
            Action::Marshmallow => {
                if self.world.marshmallow.is_none() {
                    m = crate::meshgen::marshmallow(spot, 0.0, 0.0, 0.0);
                }
            }
            Action::Tinder => {
                let scale = self.tending.tinder_scale();
                let at = spot + Vec3::Y * self.tending.tinder.size() * scale * 0.35;
                crate::meshgen::tinder(
                    &mut m,
                    self.tending.tinder,
                    at,
                    Quat::IDENTITY,
                    0.0,
                    7,
                    scale,
                );
            }
            Action::Photo { .. } | Action::Note { .. } => {
                // The paper itself is drawn as a ghost sheet (see `ghost_sheet`).
            }
            _ => {}
        }
        if bad {
            m.mark_bad();
        }
        if !m.indices.is_empty() {
            self.ghost_mesh = Some(m);
        }
    }

    /// A photo or note about to be laid on: lying flat on top of the fire at the ghost.
    pub fn ghost_sheet(&self) -> Option<pyrenity_sim::sheet::Sheet> {
        let (kind, size) = match self.tending.action? {
            Action::Photo { image } => {
                let pic = self.paper.pictures.get(&image)?;
                (SheetKind::Photo { image }, pic.paper_size(0.16))
            }
            Action::Note { note } => {
                let pic = self.paper.pictures.get(&note)?;
                (SheetKind::Note { note }, pic.paper_size(0.14))
            }
            _ => return None,
        };
        let spot = self.tending.spot?;
        let mut s = pyrenity_sim::sheet::Sheet::new(
            u32::MAX - 1,
            kind,
            size,
            spot,
            Quat::from_rotation_y(self.tending.yaw.unwrap_or(0.0)),
            5,
        );
        s.rest_now(&self.world.support, &self.world.air);
        Some(s)
    }

    /// Goes ahead with what the ghost shows.
    pub fn confirm(&mut self) {
        let Some(action) = self.tending.action else {
            return;
        };
        if self.tending.problem.is_some() {
            return;
        }
        let spot = self.tending.spot;
        match action {
            Action::Poke => {
                let Some(at) = spot else { return };
                let hard = self.time - self.tending.last_poke < 1.2;
                self.tending.last_poke = self.time;
                let _ = self.apply(&Command::Poke {
                    at: at - Vec3::Y * 0.01,
                    dir: POKE_DIR,
                    hard,
                });
            }
            Action::Roll => {
                if let Some(id) = self.tending.target {
                    let _ = self.apply(&Command::Roll { id, away: true });
                }
            }
            Action::TakeOut => {
                if let Some(id) = self.tending.target.take() {
                    let _ = self.apply(&Command::TakeOut { id });
                }
            }
            Action::Move => {
                if let (Some(id), Some((pos, rot))) =
                    (self.tending.target.take(), self.tending.settled)
                {
                    let _ = self.apply(&Command::Carry { id, pos, rot });
                }
            }
            Action::AddLog if self.laying_group() => {
                let Some(spot) = spot else { return };
                let (logs, prop) = self.group_logs(spot);
                if logs.is_empty() || self.tending.group.len() != logs.len() {
                    return;
                }
                let (radius, length) = self.tending.dims();
                let poses = self.tending.group.clone();
                for (i, (pos, rot)) in poses.into_iter().enumerate() {
                    let bring = Command::Bring {
                        wood: self.tending.wood,
                        shape: self.tending.shape,
                        radius,
                        length,
                        pos,
                        rot,
                        damp: self.tending.damp,
                    };
                    // One undo takes them all back out.
                    if i == 0 {
                        let _ = self.apply(&bring);
                        if let Some((at, radius)) = prop {
                            let _ = self.world.apply(&Command::Prop { at, radius });
                        }
                    } else {
                        let _ = self.world.apply(&bring);
                    }
                }
                self.refresh();
            }
            Action::AddLog | Action::Kindling => {
                let Some((pos, rot)) = self.tending.settled else {
                    return;
                };
                if self.tending.lean
                    && self.world.props.is_empty()
                    && let Some(spot) = spot
                {
                    let (at, radius) = self.lean_prop(spot);
                    let _ = self.world.apply(&Command::Prop { at, radius });
                }
                let (wood, shape, (radius, length), damp) = if action == Action::AddLog {
                    (
                        self.tending.wood,
                        self.tending.shape,
                        self.tending.dims(),
                        self.tending.damp,
                    )
                } else {
                    (
                        kindling_wood(self.tending.wood),
                        Shape::Quarter,
                        self.tending.kindling_dims(),
                        false,
                    )
                };
                let _ = self.apply(&Command::Bring {
                    wood,
                    shape,
                    radius,
                    length,
                    pos,
                    rot,
                    damp,
                });
            }
            Action::Tinder => {
                let Some(at) = spot else { return };
                let scale = self.tending.tinder_scale();
                let _ = self.apply(&Command::AddTinder {
                    kind: self.tending.tinder,
                    pos: at + Vec3::Y * self.tending.tinder.size() * scale * 0.35,
                    scale,
                });
            }
            Action::Match => {
                let Some(at) = spot else { return };
                // Lighting it is what lets it burn.
                let _ = self.world.apply(&Command::Pause { on: false });
                let _ = self.apply(&Command::Light {
                    at: at + Vec3::Y * 0.01,
                });
            }
            Action::Bellows => {
                let Some(at) = spot else { return };
                let _ = self.apply(&Command::Bellows {
                    at: at + Vec3::new(0.0, 0.03, 0.07),
                    dir: Vec3::new(0.0, -0.1, -1.0),
                    power: 1.0,
                });
                self.menus.bellows = 3.0;
            }
            Action::Salt => {
                let Some(at) = spot else { return };
                let _ = self.apply(&Command::Sprinkle {
                    salt: self.tending.salt,
                    at,
                });
                // A glittering pinch falls in, and colored sparks burst where it lands.
                let (hue, _) = salt_color(self.tending.salt);
                let temp = 4000.0 + hue * 1000.0;
                let mut sparks = Vec::new();
                let mut rng = pyrenity_sim::rng::Rng::new((self.time * 1000.0) as u64);
                for k in 0..40 {
                    let from = at + Vec3::new(rng.range(-0.01, 0.01), 0.28, rng.range(-0.01, 0.01));
                    sparks.push(crate::render::Spark {
                        pos: [
                            from.x,
                            from.y - k as f32 * 0.004,
                            from.z,
                            0.6 + 0.3 * rng.range(0.0, 1.0),
                        ],
                        vel: [
                            rng.range(-0.03, 0.03),
                            -0.45 - rng.range(0.0, 0.2),
                            rng.range(-0.03, 0.03),
                            temp,
                        ],
                    });
                }
                for _ in 0..70 {
                    let d = Vec3::new(
                        rng.range(-1.0, 1.0),
                        rng.range(0.6, 1.6),
                        rng.range(-1.0, 1.0),
                    )
                    .normalize();
                    let v = d * rng.range(0.4, 1.4);
                    sparks.push(crate::render::Spark {
                        pos: [at.x, at.y + 0.03, at.z, rng.range(0.8, 2.0)],
                        vel: [v.x, v.y, v.z, temp],
                    });
                }
                self.renderer.spawn_sparks(&sparks);
                // Look in, for a moment.
                self.watch = Some((at, 6.0));
            }
            Action::Marshmallow => {
                let Some(at) = spot else { return };
                let _ = self.apply(&Command::Marshmallow { at });
                // Stays chosen: drag to move it, then enjoy it.
                return;
            }
            Action::Photo { .. } | Action::Note { .. } => {
                let Some(s) = self.ghost_sheet() else { return };
                let _ = self.apply(&Command::AddSheet {
                    kind: s.kind,
                    size: s.size,
                    at: s.center() + Vec3::Y * 0.02,
                    rot: Quat::from_rotation_y(self.tending.yaw.unwrap_or(0.0)),
                });
                // Close in to watch it go, from wherever the view was.
                self.end_action();
                self.rig = None;
                self.follow = self.world.sheets.last().map(|s| s.id);
                return;
            }
        }
        // While building, laying things goes on: another ghost is ready at once.
        let lays = matches!(action, Action::AddLog | Action::Kindling | Action::Tinder);
        if action.repeats() || (self.tending.building && lays) {
            self.tending.stale = true;
            self.tending.settled = None;
            self.tending.shown = None;
            self.tending.group.clear();
            self.tending.shown_group.clear();
            if action.picks_log() && action != Action::Roll {
                self.tending.target = None;
            }
            self.refresh_problem();
        } else {
            self.end_action();
        }
    }
}

/// Kindling is split softwood whatever the logs are.
fn kindling_wood(w: Wood) -> Wood {
    match w {
        Wood::Pine | Wood::Cedar | Wood::Birch | Wood::Driftwood => w,
        _ => Wood::Pine,
    }
}

/// A salt's color for drawing: hue (0 to 1) and how it is called.
pub fn salt_color(s: Salt) -> (f32, &'static str) {
    match s {
        Salt::Copper => (0.45, "Copper: blue-green"),
        Salt::Strontium => (0.0, "Strontium: red"),
        Salt::Lithium => (0.93, "Lithium: pink"),
        Salt::Potassium => (0.78, "Potassium: lilac"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A big log lying front to back is longer than the hearth is deep: it goes in the
    /// middle, not out of the firebox (and the bounds do not cross).
    #[test]
    fn long_log_crosswise_in_the_hearth() {
        let world = World::new(1);
        let quarter = std::f32::consts::FRAC_PI_2;
        let p = keep_log_in(&world, Vec3::new(0.0, 0.1, -0.2), quarter, 0.2125, 0.07);
        assert!(p.z < 0.0 && p.z > -DEPTH, "{p}");
    }
}
