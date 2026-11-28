//! Photos and notes tossed on a fire land on it, catch and burn away.

use pyrenity_sim::World;
use pyrenity_sim::command::Command;
use pyrenity_sim::glam::{Quat, Vec2, Vec3};
use pyrenity_sim::preset::Layout;
use pyrenity_sim::sheet::SheetKind;
use pyrenity_sim::wood::Wood;

#[test]
fn photo_lands_and_burns_away() {
    let mut w = World::new(3);
    w.apply(&Command::Build {
        layout: Layout::Classic,
        wood: Wood::Oak,
        warm: Some(1500.0),
    })
    .unwrap();
    w.apply(&Command::AddSheet {
        kind: SheetKind::Photo { image: 1 },
        size: Vec2::new(0.15, 0.10),
        at: Vec3::new(0.0, 0.5, -0.2),
        rot: Quat::from_rotation_x(0.3),
    })
    .unwrap();
    let mut lowest = 1.0f32;
    let mut caught = None;
    for f in 0..60 * 180 {
        w.advance(1.0 / 60.0);
        if let Some(s) = w.sheets.first() {
            lowest = lowest.min(s.center().y);
            if caught.is_none() && s.patches.iter().any(|p| p.burning > 0.0) {
                caught = Some(f as f32 / 60.0);
            }
            if f % 600 == 0 {
                println!(
                    "{:>4.0}s center {:?} gone {:.0}%",
                    f as f32 / 60.0,
                    s.center(),
                    s.gone_share() * 100.0
                );
            }
        } else {
            println!(
                "burned away by {:.0}s, caught at {:?}s, lowest {lowest:.3}",
                f as f32 / 60.0,
                caught
            );
            assert!(lowest < 0.35, "never came down onto the fire");
            return;
        }
    }
    panic!("still there after 3 minutes, caught {caught:?}, lowest {lowest}");
}

#[test]
#[ignore]
fn trace_fall() {
    let mut w = World::new(3);
    w.apply(&Command::Build {
        layout: Layout::Classic,
        wood: Wood::Oak,
        warm: Some(1500.0),
    })
    .unwrap();
    for l in w.logs.iter().filter(|l| l.radius > 0.04) {
        println!(
            "log {} {:?} pos {:?} r {:.3} rem {:.2} len {:.2}",
            l.id,
            l.shape,
            l.pos,
            l.radius,
            l.remaining(),
            l.length
        );
    }
    w.apply(&Command::AddSheet {
        kind: SheetKind::Photo { image: 1 },
        size: Vec2::new(0.15, 0.10),
        at: Vec3::new(0.0, 0.48, -0.2),
        rot: Quat::from_rotation_x(0.3),
    })
    .unwrap();
    for f in 0..90 {
        w.advance(1.0 / 60.0);
        if f % 6 == 0 {
            let s = &w.sheets[0];
            let lo = s
                .pos
                .iter()
                .copied()
                .min_by(|a, b| a.y.total_cmp(&b.y))
                .unwrap();
            println!(
                "{:.2}s center {:?} lowest {lo:?}",
                f as f32 / 60.0,
                s.center()
            );
        }
    }
}
