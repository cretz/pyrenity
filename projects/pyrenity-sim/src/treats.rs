//! The fun things: colorful salts sprinkled on the flames, and marshmallows toasted on a
//! stick (golden, brown, or up in flames).

use glam::Vec3;

use crate::World;
use crate::burn::Event;

/// A salt that colors flames. New ones only go at the end.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Salt {
    /// Blue and green.
    Copper,
    /// Deep red.
    Strontium,
    /// Pink.
    Lithium,
    /// Lilac.
    Potassium,
}

impl Salt {
    pub const ALL: [Salt; 4] = [
        Salt::Copper,
        Salt::Strontium,
        Salt::Lithium,
        Salt::Potassium,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Salt::Copper => "copper",
            Salt::Strontium => "strontium",
            Salt::Lithium => "lithium",
            Salt::Potassium => "potassium",
        }
    }

    pub fn from_name(s: &str) -> Option<Salt> {
        Salt::ALL.into_iter().find(|k| k.name() == s)
    }

    /// The flame tint: (toward blue-green, toward pink-red).
    pub fn tint(self) -> (f32, f32) {
        match self {
            Salt::Copper => (1.0, 0.0),
            Salt::Strontium => (0.0, 1.0),
            Salt::Lithium => (0.1, 0.75),
            Salt::Potassium => (0.45, 0.6),
        }
    }
}

/// Salt in the fire, fading as it burns off.
#[derive(Clone, Copy, Debug, serde::Serialize, serde::Deserialize)]
pub struct Salted {
    pub salt: Salt,
    /// 0 to 1.
    pub strength: f32,
    /// Where it landed. Flames there take the color most, and it spreads from there.
    pub at: Vec3,
}

impl Salted {
    /// How strongly flames at `p` are colored, 0 to 1.
    pub fn tint_at(&self, p: Vec3) -> f32 {
        let d = Vec3::new(p.x - self.at.x, 0.0, p.z - self.at.z).length();
        // Spreads out across the fire as it burns off.
        let reach = 0.1 + 0.25 * (1.0 - self.strength);
        let near = (1.0 - d / reach).clamp(0.0, 1.0);
        self.strength.min(1.0).sqrt() * (0.35 + 0.65 * near)
    }
}

/// A marshmallow on a stick, held in front of the flames.
#[derive(Clone, Copy, Debug, serde::Serialize, serde::Deserialize)]
pub struct Marshmallow {
    /// Where the marshmallow is.
    pub at: Vec3,
    /// 0 white, 0.35 golden, 0.6 brown, 0.85 dark, 1 charred.
    pub toast: f32,
    /// On fire, 0 to 1.
    pub burning: f32,
    /// Turned on the stick, radians (for even toasting and drawing).
    pub turn: f32,
    /// Seconds held in.
    pub held: f32,
}

impl Marshmallow {
    pub fn verdict(&self) -> &'static str {
        if self.toast > 0.92 {
            "Torched to a crisp! Some people love it that way."
        } else if self.toast > 0.72 {
            "Dark and caramelized. Bold choice."
        } else if self.toast > 0.45 {
            "Golden brown. Perfect."
        } else if self.toast > 0.2 {
            "Lightly toasted and gooey."
        } else {
            "Barely warm. Try holding it closer."
        }
    }
}

impl World {
    /// Salts over `dt` sim seconds, marshmallows over `treat_dt` (real time, or sim time
    /// when treats run with the fire).
    pub(crate) fn step_treats(&mut self, dt: f32, treat_dt: f32) {
        if let Some(s) = &mut self.salted {
            // Salt burns off over a minute or two.
            s.strength -= dt / 110.0;
            if s.strength <= 0.0 {
                self.salted = None;
            }
        }
        if let Some(m) = &mut self.marshmallow {
            m.held += treat_dt;
            m.turn += treat_dt * 1.3;
            // Toasts by the heat where it is held: hot air and the glow of the flames.
            let t_air = self.air.temp_at(m.at);
            let rad = self.air.radiant_at(
                m.at,
                Vec3::new(m.turn.cos(), 0.0, m.turn.sin()).normalize() * 0.3 + Vec3::NEG_Z,
            );
            let heat = ((t_air - 60.0) / 500.0).max(0.0) + rad / 25_000.0;
            m.toast = (m.toast + treat_dt * heat * 0.06).min(1.0);
            if m.burning <= 0.0 && (t_air > 420.0 || m.toast > 0.88) {
                m.burning = 0.2;
                self.events.push(Event::Catch { at: m.at });
            }
            if m.burning > 0.0 {
                m.burning = (m.burning + treat_dt * 0.8).min(1.0);
                m.toast = (m.toast + treat_dt * 0.12).min(1.0);
            }
        }
    }
}
