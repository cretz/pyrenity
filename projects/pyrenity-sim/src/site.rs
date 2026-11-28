//! Where the fire is: in the fireplace, or a campfire outdoors in a ring of stones. The
//! burn works the same in both. What differs is what holds the fire in, what the wood
//! rests on, and how the air comes to it.

use glam::Vec3;

use crate::hearth::*;

/// A place for a fire. New ones only go at the end.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Site {
    /// The brick fireplace, with its iron grate.
    #[default]
    Hearth,
    /// A ring of stones on open ground, under the night sky. Far more room for wood.
    Campfire,
}

/// Middle of the fire bed, on the floor.
pub const BED_CENTER: Vec3 = Vec3::new(0.0, 0.0, (GRATE_FRONT + GRATE_BACK) * 0.5);
/// The campfire's stones sit on this circle around the bed's middle; inside is fire.
pub const RING_RADIUS: f32 = 0.52;
/// How far wood and paper can go from the middle, inside the stones.
pub const RING_INSIDE: f32 = 0.44;

impl Site {
    pub const ALL: [Site; 2] = [Site::Hearth, Site::Campfire];

    pub fn index(self) -> u32 {
        self as u32
    }

    pub fn from_index(i: u32) -> Option<Site> {
        Site::ALL.get(i as usize).copied()
    }

    pub fn name(self) -> &'static str {
        match self {
            Site::Hearth => "hearth",
            Site::Campfire => "campfire",
        }
    }

    pub fn from_name(s: &str) -> Option<Site> {
        Site::ALL.into_iter().find(|k| k.name() == s)
    }

    pub fn label(self) -> &'static str {
        match self {
            Site::Hearth => "Fireplace",
            Site::Campfire => "Campfire",
        }
    }

    /// What wood rests on at the middle: the grate bars, or the ground.
    pub fn bed_y(self) -> f32 {
        match self {
            Site::Hearth => GRATE_Y + 0.012,
            Site::Campfire => 0.0,
        }
    }

    /// Air reaches the fire from every side (outdoors), not just the front.
    pub fn open(self) -> bool {
        self == Site::Campfire
    }

    /// Whether a point is where fire can be, with a margin (negative keeps further in).
    pub fn inside(self, p: Vec3, margin: f32) -> bool {
        match self {
            Site::Hearth => inside_firebox(p, margin),
            Site::Campfire => {
                let d = Vec3::new(p.x - BED_CENTER.x, 0.0, p.z - BED_CENTER.z).length();
                p.y >= -margin && p.y <= 1.2 + margin && d <= RING_INSIDE + margin
            }
        }
    }

    /// A point brought inside, across the floor (height left alone), `margin` in from the
    /// edges.
    pub fn clamp_xz(self, p: Vec3, margin: f32) -> Vec3 {
        match self {
            Site::Hearth => {
                let z = p.z.clamp(-DEPTH + margin, -margin);
                let hw = half_width_at(z) - margin;
                Vec3::new(p.x.clamp(-hw, hw), p.y, z)
            }
            Site::Campfire => {
                let off = Vec3::new(p.x - BED_CENTER.x, 0.0, p.z - BED_CENTER.z);
                let most = RING_INSIDE - margin;
                let off = if off.length() > most {
                    off.normalize_or_zero() * most
                } else {
                    off
                };
                Vec3::new(BED_CENTER.x + off.x, p.y, BED_CENTER.z + off.z)
            }
        }
    }
}
