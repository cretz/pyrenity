//! Logs rest where they are built, and the poker moves them.

use pyrenity_sim::World;
use pyrenity_sim::command::Command;
use pyrenity_sim::glam::Vec3;
use pyrenity_sim::preset::Layout;
use pyrenity_sim::wood::Wood;

fn built(layout: Layout) -> World {
    let mut w = World::new(5);
    w.apply(&Command::Build {
        layout,
        wood: Wood::Oak,
        warm: None,
    })
    .unwrap();
    w
}

#[test]
fn layouts_settle_in_place() {
    for layout in Layout::ALL {
        let mut w = built(layout);
        let before: Vec<Vec3> = w.logs.iter().map(|l| l.pos).collect();
        for _ in 0..180 {
            w.step_motion(1.0 / 60.0);
        }
        let mut worst = 0.0f32;
        for (l, b) in w.logs.iter().zip(&before) {
            worst = worst.max((l.pos - *b).length());
            assert!(
                l.pos.y > 0.0 && l.pos.y < 0.6,
                "{:?} log {} at {:?}",
                layout,
                l.id,
                l.pos
            );
            assert!(
                l.pos.z < 0.05,
                "{:?} log {} fell out at {:?}",
                layout,
                l.id,
                l.pos
            );
        }
        println!("{} moved at most {:.3} m", layout.name(), worst);
    }
}

#[test]
fn roll_turns_a_log() {
    let mut w = built(Layout::Classic);
    for _ in 0..120 {
        w.step_motion(1.0 / 60.0);
    }
    // Lift the top log off first, so the front one is free to roll.
    let top = w
        .logs
        .iter()
        .max_by(|a, b| a.pos.y.total_cmp(&b.pos.y))
        .unwrap()
        .id;
    w.apply(&Command::TakeOut { id: top }).unwrap();
    for _ in 0..150 {
        w.step_motion(1.0 / 60.0);
    }
    let id = w
        .logs
        .iter()
        .find(|l| l.radius > 0.055 && l.pos.z > -0.2)
        .unwrap()
        .id;
    let before = w.logs.iter().find(|l| l.id == id).unwrap().rot;
    w.apply(&Command::Roll { id, away: true }).unwrap();
    for _ in 0..240 {
        w.step_motion(1.0 / 60.0);
    }
    let after = w.logs.iter().find(|l| l.id == id).unwrap().rot;
    let turned = before.angle_between(after);
    println!("rolled {:.0} degrees", turned.to_degrees());
    assert!(turned > 0.6, "barely turned: {turned}");
}

#[test]
fn brought_log_lands_in_the_fire() {
    let mut w = built(Layout::Classic);
    let n = w.logs.len();
    w.apply(&Command::Bring {
        wood: Wood::Birch,
        shape: pyrenity_sim::log::Shape::Round,
        radius: 0.05,
        length: 0.4,
        pos: Vec3::new(0.0, 0.35, -0.22),
        rot: pyrenity_sim::glam::Quat::IDENTITY,
        damp: false,
    })
    .unwrap();
    for _ in 0..300 {
        w.step_motion(1.0 / 60.0);
    }
    assert_eq!(w.logs.len(), n + 1);
    let l = w.logs.last().unwrap();
    println!("landed at {:?}", l.pos);
    assert!(
        l.pos.z < 0.0 && l.pos.y > 0.1 && l.pos.y < 0.45,
        "landed at {:?}",
        l.pos
    );
}

#[test]
fn auto_tend_keeps_it_going() {
    let mut w = built(Layout::Classic);
    w.apply(&Command::AutoTend { on: true }).unwrap();
    w.apply(&Command::TimeScale { scale: 60.0 }).unwrap();
    let at: Vec<Vec3> = w.tinder.iter().map(|t| t.pos).collect();
    for p in at {
        w.light(p, 8.0);
    }
    let mut brought = 0;
    let mut last = w.logs.len();
    // Three sim hours at 60 times, ticking as a host would.
    for _ in 0..(5 * 60 * 60) {
        w.advance(1.0 / 60.0);
        if w.logs.len() > last {
            brought += 1;
        }
        last = w.logs.len();
    }
    println!(
        "after {:.0} min: {} brought, {}",
        w.time / 60.0,
        brought,
        w.summary()
    );
    assert!(brought >= 2, "never added wood");
    assert!(w.power() > 1500.0, "let it die: {}", w.summary());
}

#[test]
fn a_dying_fire_comes_back_when_revived() {
    let mut w = World::new(12);
    w.apply(&Command::Build {
        layout: pyrenity_sim::preset::Layout::Classic,
        wood: pyrenity_sim::wood::Wood::Oak,
        warm: Some(600.0),
    })
    .unwrap();
    // Gone out: flames and embers gone, wood and coals cooled.
    for l in &mut w.logs {
        for c in &mut l.cells {
            c.flame = 0.0;
            c.gas = 0.0;
            c.glow = 0.0;
            c.t = c.t.min(220.0);
        }
        l.core_t = l.core_t.min(150.0);
    }
    for p in &mut w.coals.piles {
        p.t = p.t.min(250.0);
        p.glow = 0.0;
    }
    w.tinder.clear();
    w.pilots.clear();
    w.fast_forward(60.0);
    let secs = 60.0;
    let low = w.power();
    assert!(w.needs_revive(), "power {low} after {secs}s");
    w.apply(&Command::Revive).unwrap();
    w.fast_forward(180.0);
    let after = w.power();
    println!("out at {low:.0} W after {secs}s, revived to {after:.0} W");
    assert!(after > 8000.0, "only {after} W after reviving");
}

#[test]
fn a_campfire_builds_on_the_ground_and_burns() {
    for layout in Layout::ALL {
        let mut w = World::new(8);
        w.apply(&Command::SetSite {
            site: pyrenity_sim::site::Site::Campfire,
        })
        .unwrap();
        w.apply(&Command::Build {
            layout,
            wood: Wood::Oak,
            warm: Some(600.0),
        })
        .unwrap();
        for l in &w.logs {
            assert!(
                w.site.inside(l.pos, 0.02) && l.pos.y < 0.4,
                "{layout:?}: log {} ended up at {:?}",
                l.id,
                l.pos
            );
        }
        println!("{layout:?}: {:.1} kW", w.power() / 1000.0);
        assert!(w.power() > 3000.0, "{layout:?} burns at only {}", w.power());
    }
}

#[test]
fn every_site_builds_every_layout_and_burns() {
    for site in pyrenity_sim::site::Site::ALL {
        for layout in Layout::ALL {
            let mut w = World::new(21);
            w.apply(&Command::SetSite { site }).unwrap();
            w.apply(&Command::Build {
                layout,
                wood: Wood::Oak,
                warm: Some(600.0),
            })
            .unwrap();
            for l in &w.logs {
                assert!(
                    w.site.inside(l.pos, 0.03),
                    "{site:?} {layout:?}: log at {:?}",
                    l.pos
                );
            }
            assert!(w.power() > 2500.0, "{site:?} {layout:?}: {} W", w.power());
        }
    }
}
