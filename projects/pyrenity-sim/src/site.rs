//! Where the fire is: in the fireplace, or a campfire outdoors in a ring of stones. The
//! burn works the same in both. What differs is what holds the fire in, what the wood
//! rests on, and how the air comes to it.

use glam::Vec3;

use crate::hearth::*;

/// A place for a fire. New ones only go at the end.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Site {
    /// The brick fireplace, with its iron grate.
    #[default]
    Hearth,
    /// A ring of stones on open ground, under the night sky. Far more room for wood.
    Campfire,
    /// A fire in a ring of stones on the sand, by the sea at night.
    Beach,
    /// A castle hall's great stone fireplace: room for big logs.
    Castle,
}

/// When it is, outdoors. Indoors it is always evening by the fire. New ones only go at
/// the end.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum TimeOfDay {
    Sunrise,
    Day,
    Dusk,
    #[default]
    Night,
}

impl TimeOfDay {
    pub const ALL: [TimeOfDay; 4] = [
        TimeOfDay::Sunrise,
        TimeOfDay::Day,
        TimeOfDay::Dusk,
        TimeOfDay::Night,
    ];

    /// Saved: never changes for a time.
    pub fn index(self) -> u32 {
        match self {
            TimeOfDay::Sunrise => 0,
            TimeOfDay::Day => 1,
            TimeOfDay::Dusk => 2,
            TimeOfDay::Night => 3,
        }
    }

    pub fn from_index(i: u32) -> Option<TimeOfDay> {
        TimeOfDay::ALL.into_iter().find(|t| t.index() == i)
    }

    pub fn label(self) -> &'static str {
        match self {
            TimeOfDay::Sunrise => "Sunrise",
            TimeOfDay::Day => "Daytime",
            TimeOfDay::Dusk => "Dusk",
            TimeOfDay::Night => "Night",
        }
    }

    /// By name, as typed in a script.
    pub fn parse(s: &str) -> Option<TimeOfDay> {
        match s {
            "sunrise" | "dawn" => Some(TimeOfDay::Sunrise),
            "day" | "daytime" | "noon" => Some(TimeOfDay::Day),
            "dusk" | "sunset" => Some(TimeOfDay::Dusk),
            "night" => Some(TimeOfDay::Night),
            _ => None,
        }
    }
}

/// Middle of the fire bed, on the floor.
pub const BED_CENTER: Vec3 = Vec3::new(0.0, 0.0, (GRATE_FRONT + GRATE_BACK) * 0.5);
/// The campfire's stones sit on this circle around the bed's middle; inside is fire.
pub const RING_RADIUS: f32 = 0.52;
/// How far wood and paper can go from the middle, inside the stones.
pub const RING_INSIDE: f32 = 0.44;
/// The campfire's pit: how wide and how deep in the middle.
pub const PIT_RADIUS: f32 = 0.5;
pub const PIT_DEPTH: f32 = 0.06;

impl Site {
    pub const ALL: [Site; 4] = [Site::Hearth, Site::Castle, Site::Campfire, Site::Beach];

    /// Saved and sent to the GPU: never changes for a site.
    pub fn index(self) -> u32 {
        match self {
            Site::Hearth => 0,
            Site::Campfire => 1,
            Site::Beach => 2,
            Site::Castle => 3,
        }
    }

    pub fn from_index(i: u32) -> Option<Site> {
        Site::ALL.into_iter().find(|s| s.index() == i)
    }

    /// The firebox, for a fireplace (not outdoors).
    pub fn firebox(self) -> Option<Firebox> {
        match self {
            Site::Hearth => Some(Firebox::HEARTH),
            Site::Castle => Some(Firebox::CASTLE),
            _ => None,
        }
    }

    /// The middle of the fire bed, on the floor.
    pub fn center(self) -> Vec3 {
        match self.firebox() {
            Some(fb) => Vec3::new(0.0, 0.0, fb.center_z()),
            None => BED_CENTER,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Site::Hearth => "hearth",
            Site::Campfire => "campfire",
            Site::Beach => "beach",
            Site::Castle => "castle",
        }
    }

    pub fn from_name(s: &str) -> Option<Site> {
        Site::ALL.into_iter().find(|k| k.name() == s)
    }

    pub fn label(self) -> &'static str {
        match self {
            Site::Hearth => "Fireplace",
            Site::Campfire => "Campfire",
            Site::Beach => "Beach",
            Site::Castle => "Castle hall",
        }
    }

    /// What wood rests on at the middle: the grate bars, or the ground.
    pub fn bed_y(self) -> f32 {
        match self {
            Site::Hearth | Site::Castle => {
                self.firebox().map(|f| f.grate_y).unwrap_or(GRATE_Y) + 0.012
            }
            Site::Campfire | Site::Beach => 0.0,
        }
    }

    /// Height of the ground at (x, z): a campfire sits in a shallow dug pit, so wood
    /// settles toward the middle.
    pub fn ground_y(self, x: f32, z: f32) -> f32 {
        match self {
            Site::Hearth | Site::Castle => 0.0,
            Site::Campfire | Site::Beach => {
                let r = Vec3::new(x - BED_CENTER.x, 0.0, z - BED_CENTER.z).length();
                let t = (r / PIT_RADIUS).min(1.0);
                -PIT_DEPTH * (1.0 - t * t) * (1.0 - t * t)
            }
        }
    }

    /// Air reaches the fire from every side (outdoors), not just the front.
    pub fn open(self) -> bool {
        self.outdoors()
    }

    /// Out in the open (a ring of stones on the ground), not a fireplace.
    pub fn outdoors(self) -> bool {
        matches!(self, Site::Campfire | Site::Beach)
    }

    /// Whether a point is where fire can be, with a margin (negative keeps further in).
    pub fn inside(self, p: Vec3, margin: f32) -> bool {
        match self {
            Site::Hearth | Site::Castle => self.firebox().is_some_and(|f| f.inside(p, margin)),
            Site::Campfire | Site::Beach => {
                let d = Vec3::new(p.x - BED_CENTER.x, 0.0, p.z - BED_CENTER.z).length();
                p.y >= -margin - PIT_DEPTH - 0.02
                    && p.y <= 1.2 + margin
                    && d <= RING_INSIDE + margin
            }
        }
    }

    /// A point brought inside, across the floor (height left alone), `margin` in from the
    /// edges.
    pub fn clamp_xz(self, p: Vec3, margin: f32) -> Vec3 {
        match self {
            Site::Hearth | Site::Castle => {
                let f = self.firebox().unwrap_or(Firebox::HEARTH);
                // A margin wider than half the firebox: the middle.
                let (lo, hi) = (-f.depth + margin, -margin);
                let z = if lo <= hi {
                    p.z.clamp(lo, hi)
                } else {
                    -f.depth * 0.5
                };
                let hw = (f.half_width_at(z) - margin).max(0.0);
                Vec3::new(p.x.clamp(-hw, hw), p.y, z)
            }
            Site::Campfire | Site::Beach => {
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
