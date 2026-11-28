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
