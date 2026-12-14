//! Things done to the fire that take a moment and play out: the poker jabbing or levering
//! a log over, a log carried from the basket or lifted out. They move real bodies, so what
//! happens is up to the physics, and they always animate rather than jump.

use glam::{Quat, Vec3};

use crate::World;
use crate::burn::Event;

#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum ActionKind {
    /// Jab the poker at a point, along `dir`.
    Poke { at: Vec3, dir: Vec3, hard: bool },
    /// Get the poker under a log and lever it over: away from the viewer, or toward.
    Roll { id: u32, away: bool },
    /// Carry a log from one pose to another, then let go (or take it away).
    Carry {
        id: u32,
        from: (Vec3, Quat),
        to: (Vec3, Quat),
        remove: bool,
    },
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct Action {
    pub kind: ActionKind,
    /// Seconds into it.
    pub t: f32,
    pub secs: f32,
    /// For a roll: where the log was when it started (position, axis, radius).
    start: Option<(Vec3, Vec3, f32)>,
    from_rot: Option<Quat>,
    spun: bool,
}

impl Action {
    pub fn new(kind: ActionKind) -> Action {
        let secs = match &kind {
            ActionKind::Poke { hard, .. } => {
                if *hard {
                    1.0
                } else {
                    1.4
                }
            }
            ActionKind::Roll { .. } => 1.8,
            ActionKind::Carry { remove, .. } => {
                if *remove {
                    1.6
                } else {
                    2.0
                }
            }
        };
        Action {
            kind,
            t: 0.0,
            secs,
            start: None,
            from_rot: None,
            spun: false,
        }
    }

    pub fn done(&self) -> bool {
        self.t >= self.secs
    }
}

/// Slow to start and slow to stop, with no jolt at either end.
fn smoother(x: f32) -> f32 {
    let x = x.clamp(0.0, 1.0);
    x * x * x * (x * (x * 6.0 - 15.0) + 10.0)
}

fn ease(x: f32) -> f32 {
    let x = x.clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

/// Position along keyframes (time 0 to 1, point), eased between each pair.
fn along(keys: &[(f32, Vec3)], s: f32) -> Vec3 {
    for w in keys.windows(2) {
        let (t0, a) = w[0];
        let (t1, b) = w[1];
        if s <= t1 {
            return a.lerp(b, ease((s - t0) / (t1 - t0).max(1e-4)));
        }
    }
    keys.last().map(|k| k.1).unwrap_or(Vec3::ZERO)
}

/// The poker's handle direction: back toward the viewer and up.
fn handle() -> Vec3 {
    Vec3::new(0.0, 0.45, 1.0).normalize()
}

impl World {
    /// Advances playing actions by `dt` real seconds. Returns the poker's pose (tip and
    /// handle direction) if it is out.
    pub(crate) fn step_actions(&mut self, dt: f32) -> Option<(Vec3, Vec3)> {
        let mut tool = None;
        let mut actions = std::mem::take(&mut self.actions);
        for a in &mut actions {
            a.t += dt;
            let s = (a.t / a.secs).clamp(0.0, 1.0);
            match a.kind.clone() {
                ActionKind::Poke { at, dir, hard } => {
                    let start = at + Vec3::new(0.0, 0.1, 0.0) + handle() * 0.28;
                    let near = at - dir * 0.04;
                    let deep = at + dir * if hard { 0.07 } else { 0.035 };
                    let keys = [
                        (0.0, start),
                        (0.4, near),
                        (0.52, deep),
                        (0.62, deep + Vec3::new(0.012, 0.0, 0.0)),
                        (0.72, deep - Vec3::new(0.012, 0.0, 0.0)),
                        (1.0, start),
                    ];
                    tool = Some((along(&keys, s), handle()));
                    if !a.spun && s >= 0.5 {
                        a.spun = true;
                        let size = if hard { 1.0 } else { 0.5 };
                        self.events.push(Event::Fall { at, size });
                        self.coals
                            .rake(at, at + dir * 0.06, if hard { 0.35 } else { 0.15 });
                    }
                }
                ActionKind::Roll { id, away } => {
                    if a.start.is_none() {
                        a.start = self
                            .logs
                            .iter()
                            .find(|l| l.id == id)
                            .map(|l| (l.pos, l.axis(), l.radius));
                        a.from_rot = self.logs.iter().find(|l| l.id == id).map(|l| l.rot);
                    }
                    let (Some((pos, axis, r)), Some(rot0)) = (a.start, a.from_rot) else {
                        a.t = a.secs;
                        continue;
                    };
                    // Toward the viewer, level, across the log.
                    let mut front = Vec3::Y.cross(axis).normalize_or(Vec3::Z);
                    if front.z < 0.0 {
                        front = -front;
                    }
                    let side = if away { front } else { -front };
                    let keys = [
                        (0.0, pos + side * (r + 0.14) + Vec3::Y * 0.04),
                        (0.3, pos + side * (r * 0.95) - Vec3::Y * (r * 0.35)),
                        (0.62, pos + side * (r * 0.35) + Vec3::Y * (r * 0.75)),
                        (1.0, pos + side * (r + 0.16) + Vec3::Y * 0.12),
                    ];
                    tool = Some((along(&keys, s), handle()));
                    // The lever lifts it a little and turns it over about its length,
                    // showing its other side, then lets it settle.
                    let turn = ease((s - 0.3) / 0.38);
                    let lifted = (turn * std::f32::consts::PI).sin() * (0.012 + r * 0.25);
                    let sense = if away { 1.0 } else { -1.0 };
                    // Rolling away from the poker: the side by the poker goes up and over.
                    let roll_axis = side.cross(Vec3::Y).normalize_or(axis);
                    let q = Quat::from_axis_angle(roll_axis, -sense * sense * 2.6 * turn) * rot0;
                    let held = s > 0.3 && s < 0.72;
                    if let Some(log) = self.logs.iter_mut().find(|l| l.id == id) {
                        if held {
                            log.held = true;
                            log.pos = pos + Vec3::Y * lifted - side * (turn * r * 0.4);
                            log.rot = q;
                        } else if log.held {
                            log.held = false;
                            log.placed = true;
                        }
                    }
                    if !a.spun && s >= 0.32 {
                        a.spun = true;
                        self.events.push(Event::Fall { at: pos, size: 0.7 });
                    }
                }
                ActionKind::Carry {
                    id,
                    from,
                    to,
                    remove,
                } => {
                    // One smooth arc: up and over, slowing gently to set it down.
                    let end = to.0 + Vec3::Y * if remove { 0.0 } else { 0.006 };
                    let k = smoother(s);
                    let span = (Vec3::new(to.0.x - from.0.x, 0.0, to.0.z - from.0.z)).length();
                    let lift = 0.06 + 0.12 * span.min(1.0);
                    let p = from.0.lerp(end, k)
                        + Vec3::Y * lift * (std::f32::consts::PI * s.clamp(0.0, 1.0)).sin();
                    let q = from.1.slerp(to.1, smoother((s - 0.1) / 0.75));
                    if let Some(log) = self.logs.iter_mut().find(|l| l.id == id) {
                        log.held = s < 1.0;
                        log.pos = p;
                        log.rot = q;
                    }
                    if s >= 1.0 && remove {
                        self.logs.retain(|l| l.id != id);
                    }
                    if s >= 1.0 && !remove {
                        self.events.push(Event::Fall {
                            at: to.0,
                            size: 0.4,
                        });
                    }
                }
            }
        }
        actions.retain(|a| !a.done());
        // Anything started while those played goes after them.
        actions.append(&mut self.actions);
        self.actions = actions;
        tool
    }
}
