//! Things that catch easily and burn fast to get the wood going.

use glam::{Quat, Vec3};

use crate::air::Air;
use crate::burn::{Event, Pilot};

/// A kind of tinder. New kinds only go at the end.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum TinderKind {
    /// A crumpled sheet of newspaper.
    Paper,
    Pinecone,
    /// A curl of birch bark.
    BirchBark,
    /// A torn piece of cardboard box.
    Cardboard,
    /// A wax and wood-wool fire starter: lights at once, burns steady for minutes.
    Starter,
}

impl TinderKind {
    pub const ALL: [TinderKind; 5] = [
        TinderKind::Paper,
        TinderKind::Pinecone,
        TinderKind::BirchBark,
        TinderKind::Cardboard,
        TinderKind::Starter,
    ];

    pub fn name(self) -> &'static str {
        match self {
            TinderKind::Paper => "paper",
            TinderKind::Pinecone => "pinecone",
            TinderKind::BirchBark => "bark",
            TinderKind::Cardboard => "cardboard",
            TinderKind::Starter => "starter",
        }
    }

    /// How it is called in the interface.
    pub fn label(self) -> &'static str {
        match self {
            TinderKind::Paper => "Newspaper",
            TinderKind::Pinecone => "Pinecone",
            TinderKind::BirchBark => "Birch bark",
            TinderKind::Cardboard => "Cardboard",
            TinderKind::Starter => "Fire starter",
        }
    }

    pub fn from_name(s: &str) -> Option<TinderKind> {
        TinderKind::ALL.into_iter().find(|k| k.name() == s)
    }

    pub fn index(self) -> u32 {
        self as u32
    }

    /// Fuel, kg.
    fn fuel(self) -> f32 {
        match self {
            TinderKind::Paper => 0.012,
            TinderKind::Pinecone => 0.02,
            TinderKind::BirchBark => 0.008,
            TinderKind::Cardboard => 0.03,
            TinderKind::Starter => 0.025,
        }
    }

    /// Sim seconds to burn up at full flame.
    fn burn_secs(self) -> f32 {
        match self {
            TinderKind::Paper => 35.0,
            TinderKind::Pinecone => 160.0,
            TinderKind::BirchBark => 70.0,
            TinderKind::Cardboard => 90.0,
            TinderKind::Starter => 420.0,
        }
    }

    /// Air temperature that lights it.
    fn light_at(self) -> f32 {
        match self {
            TinderKind::Paper => 260.0,
            TinderKind::Pinecone => 330.0,
            TinderKind::BirchBark => 280.0,
            TinderKind::Cardboard => 290.0,
            TinderKind::Starter => 300.0,
        }
    }

    /// Rough size, meters.
    pub fn size(self) -> f32 {
        match self {
            TinderKind::Paper => 0.07,
            TinderKind::Pinecone => 0.045,
            TinderKind::BirchBark => 0.05,
            TinderKind::Cardboard => 0.08,
            TinderKind::Starter => 0.035,
        }
    }
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct Tinder {
    pub id: u32,
    pub kind: TinderKind,
    pub pos: Vec3,
    pub rot: Quat,
    pub seed: u32,
    /// Fuel left, kg.
    pub fuel: f32,
    pub fuel0: f32,
    /// Flame, 0 to 1.
    pub flame: f32,
    /// Charring, 0 to 1 (how much has burned).
    pub burnt: f32,
    /// How big, 1 the usual size for its kind.
    pub scale: f32,
}

const HEAT: f32 = 16.0e6;

impl Tinder {
    pub fn new(id: u32, kind: TinderKind, pos: Vec3, seed: u32) -> Tinder {
        Tinder::sized(id, kind, pos, seed, 1.0)
    }

    /// Tinder `scale` times the usual size (more of it burns, longer and bigger).
    pub fn sized(id: u32, kind: TinderKind, pos: Vec3, seed: u32, scale: f32) -> Tinder {
        let scale = scale.clamp(0.4, 3.0);
        let f = kind.fuel() * scale * scale;
        Tinder {
            id,
            kind,
            pos,
            rot: Quat::from_rotation_y(crate::rng::hash01(seed, 7) * std::f32::consts::TAU),
            seed,
            fuel: f,
            fuel0: f,
            flame: 0.0,
            burnt: 0.0,
            scale,
        }
    }

    /// Rough size, meters.
    pub fn size(&self) -> f32 {
        self.kind.size() * self.scale
    }

    /// Heat output right now, watts.
    pub fn power(&self) -> f32 {
        if self.fuel <= 0.0 {
            return 0.0;
        }
        self.flame * self.fuel0 / self.kind.burn_secs() * HEAT
    }

    pub fn emit(&self, air: &mut Air) {
        let q = self.power();
        if q > 0.0 {
            air.add_flame(self.pos - Vec3::Y * 0.02, q * 0.62);
            air.add_flame_glow(self.pos + Vec3::Y * 0.05, q * 0.3);
        }
    }

    /// Advances by `dt` sim seconds. Returns false once it has burned away.
    pub fn step(&mut self, air: &Air, pilots: &[Pilot], dt: f32, events: &mut Vec<Event>) -> bool {
        let t_air = air.temp_at(self.pos + Vec3::Y * 0.02);
        let o2 = air.o2_at(self.pos + Vec3::Y * 0.02);
        let piloted = pilots
            .iter()
            .any(|p| (p.at - self.pos).length() < p.radius + self.size() * 0.6);
        if self.flame <= 0.0 && (piloted || t_air > self.kind.light_at()) && o2 > 0.15 {
            self.flame = 0.15;
            events.push(Event::Catch { at: self.pos });
        }
        if self.flame > 0.0 {
            // Catches across in a few seconds, dies down as it runs out.
            let left = self.fuel / self.fuel0;
            let target = (o2 * 1.3).min(1.0) * (left * 4.0).min(1.0);
            self.flame += (target - self.flame) * (dt * 0.5).min(1.0);
            let used = self.flame * self.fuel0 / self.kind.burn_secs() * dt;
            self.fuel = (self.fuel - used).max(0.0);
            self.burnt = 1.0 - self.fuel / self.fuel0;
        }
        self.fuel > 1e-5
    }
}
