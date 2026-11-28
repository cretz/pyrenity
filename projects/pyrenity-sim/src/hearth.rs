//! The fireplace's fixed shape. Meters, y up, the viewer toward +z. The firebox opening
//! sits in the z = 0 plane and the firebox floor at y = 0.

use glam::Vec3;

/// Half the opening's width at the front.
pub const FRONT_HALF_W: f32 = 0.50;
/// Half the back wall's width. The sides splay out toward the room.
pub const BACK_HALF_W: f32 = 0.36;
/// Opening height, floor to lintel.
pub const OPENING_H: f32 = 0.78;
/// Floor to back wall at the front of the opening.
pub const DEPTH: f32 = 0.46;
/// Room floor, below the raised hearth.
pub const ROOM_FLOOR: f32 = -0.12;
/// How far the hearth slab reaches into the room.
pub const HEARTH_REACH: f32 = 0.46;
/// Half the hearth slab's width.
pub const HEARTH_HALF_W: f32 = 0.95;

/// The iron grate the fire is built on.
pub const GRATE_Y: f32 = 0.085;
pub const GRATE_HALF_W: f32 = 0.30;
pub const GRATE_FRONT: f32 = -0.07;
pub const GRATE_BACK: f32 = -0.36;
/// The front retaining bar, high enough to keep logs from rolling out.
pub const GRATE_RAIL_Y: f32 = GRATE_Y + 0.05;

/// Half the firebox's width at depth `z` (z from -DEPTH to 0).
pub fn half_width_at(z: f32) -> f32 {
    let t = ((z + DEPTH) / DEPTH).clamp(0.0, 1.0);
    BACK_HALF_W + (FRONT_HALF_W - BACK_HALF_W) * t
}

/// Whether a point is inside the firebox volume, with a margin.
pub fn inside_firebox(p: Vec3, margin: f32) -> bool {
    p.y >= -margin
        && p.y <= OPENING_H + margin
        && p.z >= -DEPTH - margin
        && p.z <= margin
        && p.x.abs() <= half_width_at(p.z) + margin
}

/// The room's air far from the fire, in degrees C.
pub const AMBIENT_C: f32 = 20.0;

/// A firebox's shape: the opening, how it narrows to the back, and the grate in it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Firebox {
    pub front_half_w: f32,
    pub back_half_w: f32,
    pub depth: f32,
    pub opening_h: f32,
    pub grate_y: f32,
    pub grate_half_w: f32,
    pub grate_front: f32,
    pub grate_back: f32,
}

impl Firebox {
    /// The cozy brick fireplace.
    pub const HEARTH: Firebox = Firebox {
        front_half_w: FRONT_HALF_W,
        back_half_w: BACK_HALF_W,
        depth: DEPTH,
        opening_h: OPENING_H,
        grate_y: GRATE_Y,
        grate_half_w: GRATE_HALF_W,
        grate_front: GRATE_FRONT,
        grate_back: GRATE_BACK,
    };

    /// A castle hall's great stone fireplace: wider, deeper and taller, with a big grate.
    pub const CASTLE: Firebox = Firebox {
        front_half_w: 0.58,
        back_half_w: 0.48,
        depth: 0.6,
        opening_h: 1.0,
        grate_y: 0.1,
        grate_half_w: 0.42,
        grate_front: -0.09,
        grate_back: -0.48,
    };

    /// Half the width at depth `z` (z from -depth to 0).
    pub fn half_width_at(&self, z: f32) -> f32 {
        let t = ((z + self.depth) / self.depth).clamp(0.0, 1.0);
        self.back_half_w + (self.front_half_w - self.back_half_w) * t
    }

    /// Whether a point is inside, with a margin.
    pub fn inside(&self, p: Vec3, margin: f32) -> bool {
        p.y >= -margin
            && p.y <= self.opening_h + margin
            && p.z >= -self.depth - margin
            && p.z <= margin
            && p.x.abs() <= self.half_width_at(p.z) + margin
    }

    /// The grate's front rail, high enough to keep logs from rolling out.
    pub fn rail_y(&self) -> f32 {
        self.grate_y + 0.05
    }

    /// The middle of the grate, front to back.
    pub fn center_z(&self) -> f32 {
        (self.grate_front + self.grate_back) * 0.5
    }
}
