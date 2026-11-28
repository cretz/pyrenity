//! Points inside logs are pushed back out to their surface.

use pyrenity_sim::glam::{Quat, Vec3};
use pyrenity_sim::log::{Log, Shape};
use pyrenity_sim::wood::Wood;

#[test]
fn points_inside_logs_are_pushed_out() {
    for (shape, roll) in [
        (Shape::Round, 0.3f32),
        (Shape::Half, -std::f32::consts::FRAC_PI_2),
        (Shape::Quarter, -1.2),
    ] {
        let mut log = Log::new(1, Wood::Oak, shape, 0.06, 0.4, 5, 0.1);
        log.pos = Vec3::new(0.0, 0.2, -0.2);
        log.rot = Quat::from_rotation_y(0.1) * Quat::from_rotation_x(roll);
        // A point just inside the log's upper surface.
        let mut p = log.pos + Vec3::new(0.0, 0.2, 0.0);
        while log.push_out(p, 0.0).is_none() && p.y > 0.0 {
            p.y -= 0.002;
        }
        p.y -= 0.004;
        let (q, n) = log
            .push_out(p, 0.004)
            .unwrap_or_else(|| panic!("{shape:?} not pushed"));
        assert!(
            log.push_out(q, 0.003).is_none(),
            "{shape:?} still inside at {q:?}"
        );
        assert!(n.y > 0.5, "{shape:?} pushed sideways: {n:?}");
    }
}
