//! A castle hall: a great stone fireplace with a hooded mantel, a deep firebox and a big
//! iron grate, a wide hearth, flagstones, stone walls and banners.

use glam::{Vec2, Vec3};
use pyrenity_sim::hearth::Firebox;

use crate::meshgen::{Mesh, mat};

const FLOOR: f32 = -0.12;
const HALL_HALF_W: f32 = 5.0;
const HALL_FRONT: f32 = 7.0;
const BACK: f32 = -1.0;
const CEILING: f32 = 4.2;
/// The chimney breast: how far either side of the opening it reaches.
const BREAST_HALF_W: f32 = 1.9;

pub fn hall() -> Mesh {
    let fb = Firebox::CASTLE;
    let mut m = Mesh::default();
    let v = Vec3::new;
    // Flagstone floor, walls and a dark ceiling.
    m.quad_uv(
        [
            v(-HALL_HALF_W, FLOOR, HALL_FRONT),
            v(HALL_HALF_W, FLOOR, HALL_FRONT),
            v(HALL_HALF_W, FLOOR, BACK),
            v(-HALL_HALF_W, FLOOR, BACK),
        ],
        [Vec2::ZERO; 4],
        mat::HEARTH,
    );
    m.quad(
        [
            v(-HALL_HALF_W, FLOOR, BACK),
            v(HALL_HALF_W, FLOOR, BACK),
            v(HALL_HALF_W, CEILING, BACK),
            v(-HALL_HALF_W, CEILING, BACK),
        ],
        mat::ASHLAR,
    );
    for s in [-1.0f32, 1.0] {
        let x = s * HALL_HALF_W;
        let mut c = [
            v(x, FLOOR, HALL_FRONT),
            v(x, FLOOR, BACK),
            v(x, CEILING, BACK),
            v(x, CEILING, HALL_FRONT),
        ];
        if s > 0.0 {
            c.reverse();
        }
        m.quad(c, mat::ASHLAR);
    }
    m.quad(
        [
            v(-HALL_HALF_W, CEILING, BACK),
            v(HALL_HALF_W, CEILING, BACK),
            v(HALL_HALF_W, CEILING, HALL_FRONT),
            v(-HALL_HALF_W, CEILING, HALL_FRONT),
        ],
        mat::MANTEL,
    );
    // Beams across the ceiling.
    for k in 0..6 {
        let z = BACK + 0.6 + k as f32 * 1.3;
        m.cuboid(
            v(-HALL_HALF_W, CEILING - 0.28, z),
            v(HALL_HALF_W, CEILING, z + 0.24),
            mat::MANTEL,
        );
    }

    // The chimney breast's face, around the opening.
    let oh = fb.opening_h;
    let ow = fb.front_half_w;
    let top = CEILING;
    m.quad(
        [
            v(-BREAST_HALF_W, FLOOR, 0.0),
            v(-ow, FLOOR, 0.0),
            v(-ow, top, 0.0),
            v(-BREAST_HALF_W, top, 0.0),
        ],
        mat::ASHLAR,
    );
    m.quad(
        [
            v(ow, FLOOR, 0.0),
            v(BREAST_HALF_W, FLOOR, 0.0),
            v(BREAST_HALF_W, top, 0.0),
            v(ow, top, 0.0),
        ],
        mat::ASHLAR,
    );
    m.quad(
        [
            v(-ow, oh, 0.0),
            v(ow, oh, 0.0),
            v(ow, top, 0.0),
            v(-ow, top, 0.0),
        ],
        mat::ASHLAR,
    );
    // The breast's sides, back to the wall.
    for s in [-1.0f32, 1.0] {
        let x = s * BREAST_HALF_W;
        let mut c = [
            v(x, FLOOR, 0.0),
            v(x, FLOOR, BACK),
            v(x, top, BACK),
            v(x, top, 0.0),
        ];
        if s < 0.0 {
            c.reverse();
        }
        m.quad(c, mat::ASHLAR);
    }

    // Great stone jambs either side of the opening, and the hood over it.
    for s in [-1.0f32, 1.0] {
        let x0 = s * ow;
        let x1 = s * (ow + 0.34);
        m.cuboid(
            v(x0.min(x1), FLOOR, 0.0),
            v(x0.max(x1), oh + 0.05, 0.22),
            mat::ASHLAR,
        );
        // A rounded capital on each jamb.
        m.cuboid(
            v(x0.min(x1) - 0.04, oh - 0.02, -0.02),
            v(x0.max(x1) + 0.04, oh + 0.1, 0.28),
            mat::ASHLAR,
        );
    }
    // The hood: a sloped stone face rising from the lintel to the breast.
    m.cuboid(
        v(-ow - 0.38, oh + 0.1, 0.0),
        v(ow + 0.38, oh + 0.32, 0.34),
        mat::ASHLAR,
    );
    m.quad(
        [
            v(-ow - 0.38, oh + 0.32, 0.34),
            v(ow + 0.38, oh + 0.32, 0.34),
            v(ow + 0.1, oh + 1.4, 0.0),
            v(-ow - 0.1, oh + 1.4, 0.0),
        ],
        mat::ASHLAR,
    );
    for s in [-1.0f32, 1.0] {
        let mut c = [
            v(s * (ow + 0.38), oh + 0.32, 0.0),
            v(s * (ow + 0.38), oh + 0.32, 0.34),
            v(s * (ow + 0.1), oh + 1.4, 0.0),
            v(s * (ow + 0.1), oh + 1.4, 0.0),
        ];
        if s > 0.0 {
            c.reverse();
        }
        m.quad(c, mat::ASHLAR);
    }
    // A carved stone shelf along the lintel.
    m.cuboid(
        v(-ow - 0.46, oh + 0.32, -0.02),
        v(ow + 0.46, oh + 0.38, 0.4),
        mat::ASHLAR,
    );

    // The firebox: floor, back and splayed sides, a roof up into the throat.
    let d = fb.depth;
    let bw = fb.back_half_w;
    m.quad(
        [
            v(-ow, 0.0, 0.0),
            v(ow, 0.0, 0.0),
            v(bw, 0.0, -d),
            v(-bw, 0.0, -d),
        ],
        mat::FIREBRICK,
    );
    m.quad(
        [
            v(-bw, 0.0, -d),
            v(bw, 0.0, -d),
            v(bw, oh + 0.3, -d),
            v(-bw, oh + 0.3, -d),
        ],
        mat::FIREBRICK,
    );
    for s in [-1.0f32, 1.0] {
        let mut c = [
            v(s * ow, 0.0, 0.0),
            v(s * bw, 0.0, -d),
            v(s * bw, oh + 0.3, -d),
            v(s * ow, oh + 0.3, 0.0),
        ];
        if s > 0.0 {
            c.reverse();
        }
        m.quad(c, mat::FIREBRICK);
    }
    m.quad(
        [
            v(-ow, oh, 0.0),
            v(-bw, oh + 0.3, -d),
            v(bw, oh + 0.3, -d),
            v(ow, oh, 0.0),
        ],
        mat::THROAT,
    );

    // A wide stone hearth in front, a step up from the flagstones.
    m.cuboid(v(-1.5, FLOOR, 0.0), v(1.5, 0.0, 0.9), mat::HEARTH);

    // The grate: heavy bars front to back, raised at the back, a front rail and
    // andirons with brass finials.
    let gy = fb.grate_y;
    let n = 11;
    for i in 0..n {
        let x = -fb.grate_half_w + i as f32 / (n - 1) as f32 * fb.grate_half_w * 2.0;
        m.rod(
            v(x, gy, fb.grate_front + 0.015),
            v(x, gy, fb.grate_back),
            0.012,
            6,
            mat::IRON,
        );
        m.rod(
            v(x, gy, fb.grate_back),
            v(x, gy + 0.2, fb.grate_back - 0.06),
            0.012,
            6,
            mat::IRON,
        );
    }
    for z in [fb.grate_front, fb.grate_back + 0.1] {
        m.rod(
            v(-fb.grate_half_w - 0.02, gy, z),
            v(fb.grate_half_w + 0.02, gy, z),
            0.012,
            6,
            mat::IRON,
        );
    }
    m.rod(
        v(-fb.grate_half_w - 0.03, fb.rail_y(), fb.grate_front),
        v(fb.grate_half_w + 0.03, fb.rail_y(), fb.grate_front),
        0.016,
        8,
        mat::IRON,
    );
    for s in [-1.0f32, 1.0] {
        let x = s * (fb.grate_half_w + 0.03);
        for z in [fb.grate_front, fb.grate_back] {
            m.rod(v(x, 0.0, z), v(x, gy + 0.01, z), 0.014, 6, mat::IRON);
        }
        m.rod(
            v(x, 0.0, fb.grate_front + 0.04),
            v(x, 0.34, fb.grate_front + 0.04),
            0.018,
            8,
            mat::IRON,
        );
        m.sphere(v(x, 0.38, fb.grate_front + 0.04), 0.04, mat::BRASS);
    }

    // Banners hanging either side of the fireplace.
    for (s, hue) in [(-1.0f32, 0.0f32), (1.0, 0.62)] {
        let x = s * 2.9;
        let (w, y0, y1) = (0.55, 0.9, 3.4);
        m.quad_uv(
            [
                v(x - w, y0, BACK + 0.02),
                v(x + w, y0, BACK + 0.02),
                v(x + w, y1, BACK + 0.02),
                v(x - w, y1, BACK + 0.02),
            ],
            [Vec2::new(hue, 0.55); 4],
            mat::TINT,
        );
        m.rod(
            v(x - w - 0.08, y1 + 0.05, BACK + 0.05),
            v(x + w + 0.08, y1 + 0.05, BACK + 0.05),
            0.025,
            8,
            mat::BRASS,
        );
    }
    // A long rug before the hearth.
    let start = m.verts.len();
    m.quad_uv(
        [
            v(-1.3, FLOOR + 0.004, 3.0),
            v(1.3, FLOOR + 0.004, 3.0),
            v(1.3, FLOOR + 0.004, 1.1),
            v(-1.3, FLOOR + 0.004, 1.1),
        ],
        [
            Vec2::new(0.0, 1.0),
            Vec2::new(1.0, 1.0),
            Vec2::new(1.0, 0.0),
            Vec2::new(0.0, 0.0),
        ],
        mat::RUG,
    );
    let _ = start;
    m
}
