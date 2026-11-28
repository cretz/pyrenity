//! The computer tending the fire, when asked to: it adds a log as the wood runs low and
//! stirs the fire when it sinks, the same way a person would, with the same commands.

use glam::{Quat, Vec3};

use crate::World;
use crate::command::Command;
use crate::log::Shape;
use crate::wood::Wood;

/// Sim seconds between looks at the fire.
const LOOK_EVERY: f64 = 20.0;

impl World {
    /// Looks at the fire now and then and does what it needs.
    pub(crate) fn tend(&mut self) {
        if !self.settings.auto_tend || !self.actions.is_empty() {
            return;
        }
        if self.time - self.tended_at < LOOK_EVERY {
            return;
        }
        self.tended_at = self.time;
        let wood: f32 = self.logs.iter().map(|l| l.mass()).sum();
        let power = self.power();
        let hot_coals = self
            .coals
            .piles
            .iter()
            .any(|p| p.coal > 0.005 && p.t > 450.0);
        let flaming = self
            .logs
            .iter()
            .any(|l| l.cells.iter().any(|c| c.flame > 0.2));
        if self.logs.is_empty() && !hot_coals {
            // Out: lay a fresh fire and light it.
            let _ = self.apply(&Command::Build {
                layout: crate::preset::Layout::Classic,
                wood: Wood::Oak,
                warm: None,
            });
            let spots: Vec<Vec3> = self.tinder.iter().map(|t| t.pos).collect();
            for at in spots {
                self.light(at, 8.0);
            }
            return;
        }
        if !self.logs.is_empty() && !flaming && !hot_coals && self.tinder.is_empty() {
            // Gone out with wood left: paper under it and a match.
            for x in [-0.07f32, 0.07] {
                let at = Vec3::new(x, self.site.bed_y() + 0.035, -0.2);
                let _ = self.apply(&Command::AddTinder {
                    kind: crate::tinder::TinderKind::Paper,
                    pos: at,
                    scale: 1.0,
                });
                self.light(at, 8.0);
            }
            return;
        }
        if (wood < 4.0 || (wood < 6.0 && power < 6000.0)) && (flaming || hot_coals) {
            // Another log, across the top of what is there.
            let common = self
                .logs
                .iter()
                .filter(|l| l.radius > 0.04)
                .map(|l| l.wood)
                .next()
                .unwrap_or(Wood::Oak);
            let top = self
                .logs
                .iter()
                .map(|l| l.pos.y + l.radius)
                .fold(0.1f32, f32::max);
            let x = self.rng.range(-0.08, 0.08);
            let z = self.rng.range(-0.25, -0.17);
            let shape = if self.rng.chance(0.5) {
                Shape::Round
            } else {
                Shape::Half
            };
            let r = self.rng.range(0.045, 0.06);
            let roll = if shape == Shape::Round {
                0.0
            } else {
                -std::f32::consts::FRAC_PI_2
            };
            let length = self.rng.range(0.36, 0.44);
            let yaw = self.rng.range(-0.15, 0.15);
            let _ = self.apply(&Command::Bring {
                wood: common,
                shape,
                radius: r,
                length,
                pos: Vec3::new(x, top + r + 0.01, z),
                rot: Quat::from_rotation_y(yaw) * Quat::from_rotation_x(roll),
                damp: false,
            });
            return;
        }
        if power < 4000.0 && (flaming || hot_coals) {
            // Sinking: a stir to wake it.
            let at = Vec3::new(
                self.rng.range(-0.1, 0.1),
                0.13,
                self.rng.range(-0.22, -0.14),
            );
            let _ = self.apply(&Command::Poke {
                at,
                dir: Vec3::new(0.0, -0.45, -1.0),
                hard: false,
            });
        }
    }

    /// Whether the fire is low enough that bringing it back would help.
    pub fn needs_revive(&self) -> bool {
        !self.logs.is_empty() && self.power() < 5000.0 && self.pilots.is_empty()
    }

    /// Starts it up again under whatever wood is left.
    pub(crate) fn revive(&mut self) {
        // Under the middle of the wood, on the grate.
        let (mut sx, mut n) = (0.0, 0.0);
        for l in &self.logs {
            sx += l.pos.x;
            n += 1.0;
        }
        let cx = if n > 0.0 {
            (sx / n).clamp(-0.15, 0.15)
        } else {
            0.0
        };
        let y = self.site.bed_y() + 0.02;
        for (dx, kind) in [
            (0.0, crate::tinder::TinderKind::Starter),
            (-0.08, crate::tinder::TinderKind::Paper),
            (0.08, crate::tinder::TinderKind::Paper),
        ] {
            let at = Vec3::new(cx + dx, y, self.site.center().z + 0.015);
            let _ = self.apply(&Command::AddTinder {
                kind,
                pos: at,
                scale: 1.0,
            });
            self.light(at, 10.0);
        }
        // Wake the coals.
        for p in &mut self.coals.piles {
            if p.coal > 0.0 {
                p.t = p.t.max(560.0);
            }
        }
    }
}
