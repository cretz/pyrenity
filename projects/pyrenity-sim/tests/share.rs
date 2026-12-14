//! A shared fire: devices given the same commands at the same steps stay the same, step
//! for step, and one joining from a snapshot keeps up exactly.

use pyrenity_sim::World;
use pyrenity_sim::command::Command;
use pyrenity_sim::glam::{Quat, Vec2, Vec3};
use pyrenity_sim::log::Shape;
use pyrenity_sim::preset::Layout;
use pyrenity_sim::sheet::SheetKind;
use pyrenity_sim::treats::Salt;
use pyrenity_sim::wood::Wood;

/// Commands for a step, picked from what is in the fire then (the same on every device).
fn commands_at(step: u64, w: &World) -> Vec<Command> {
    let first = w.logs.first().map(|l| (l.id, l.pos));
    match step {
        1 => vec![Command::Build {
            layout: Layout::Classic,
            wood: Wood::Oak,
            warm: Some(400.0),
        }],
        40 => first
            .map(|(_, at)| {
                vec![Command::Poke {
                    at: at + Vec3::Y * 0.02,
                    dir: Vec3::new(0.0, -0.3, -1.0).normalize(),
                    hard: true,
                }]
            })
            .unwrap_or_default(),
        130 => vec![Command::Bring {
            wood: Wood::Birch,
            shape: Shape::Half,
            radius: 0.05,
            length: 0.35,
            pos: Vec3::new(0.02, 0.25, -0.22),
            rot: Quat::from_rotation_y(0.4),
            damp: true,
        }],
        260 => first
            .map(|(id, _)| vec![Command::Roll { id, away: true }])
            .unwrap_or_default(),
        330 => vec![Command::AddSheet {
            kind: SheetKind::Photo { image: 7 },
            size: Vec2::new(0.09, 0.11),
            at: Vec3::new(0.0, 0.3, -0.2),
            rot: Quat::from_rotation_y(0.2),
        }],
        400 => vec![Command::Sprinkle {
            salt: Salt::Copper,
            at: Vec3::new(0.0, 0.3, -0.22),
        }],
        470 => vec![Command::Bellows {
            at: Vec3::new(0.0, 0.08, 0.05),
            dir: Vec3::NEG_Z,
            power: 0.8,
            secs: 10.0,
        }],
        520 => vec![Command::BellowsStop, Command::AutoTend { on: true }],
        _ => Vec::new(),
    }
}

fn run(w: &mut World, step: u64) {
    for c in commands_at(step, w) {
        let _ = w.apply(&c);
    }
    w.step();
}

#[test]
fn same_commands_same_fire() {
    let mut a = World::new(11);
    let mut b = World::new(11);
    let mut joined: Option<World> = None;
    for step in 1..=900u64 {
        run(&mut a, step);
        run(&mut b, step);
        if let Some(c) = joined.as_mut() {
            run(c, step);
        }
        // Someone joins partway: everyone drops their physics at that step, and the
        // newcomer starts from a snapshot taken then.
        if step == 300 {
            a.reset_physics();
            b.reset_physics();
            let bytes = a.snapshot_bytes();
            let c = World::from_snapshot(&bytes).expect("snapshot loads");
            assert_eq!(c.snapshot_bytes(), bytes, "snapshot round trip is exact");
            joined = Some(c);
        }
        if step % 30 == 0 {
            let h = a.state_hash();
            assert_eq!(h, b.state_hash(), "apart at step {step}");
            if let Some(c) = &joined {
                assert_eq!(h, c.state_hash(), "newcomer apart at step {step}");
            }
        }
    }
    // It really was a fire, with things going on.
    assert!(a.power() > 1000.0, "{}", a.summary());
    assert!(a.logs.len() >= 4, "{}", a.summary());
    println!("hash {:016x} {}", a.state_hash(), a.summary());
}

#[test]
fn a_fresh_world_hashes_the_same() {
    assert_eq!(World::new(3).state_hash(), World::new(3).state_hash());
    assert_ne!(World::new(3).state_hash(), World::new(4).state_hash());
}

#[test]
fn the_clock_runs_on_through_a_clear() {
    let mut w = World::new(5);
    for _ in 0..50 {
        w.step();
    }
    let _ = w.apply(&Command::Clear);
    assert_eq!(w.steps, 50);
    let _ = w.apply(&Command::SetSite {
        site: pyrenity_sim::site::Site::Campfire,
    });
    assert_eq!(w.steps, 50);
}

/// What another device asks for must be in reason: a fire built a near endless time ago
/// would never finish building. And a bellows puff ends by itself.
#[test]
fn asks_in_reason() {
    let build = |warm| Command::Build {
        layout: Layout::Classic,
        wood: Wood::Oak,
        warm: Some(warm),
    };
    assert!(build(1200.0).sane());
    assert!(!build(33_554_432.0).sane());
    assert!(!build(f32::INFINITY).sane());
    assert!(!Command::Damper { open: f32::NAN }.sane());
    assert!(
        !Command::Light {
            at: Vec3::new(1e9, 0.0, 0.0)
        }
        .sane()
    );

    let mut w = World::new(3);
    w.apply(&Command::Bellows {
        at: Vec3::new(0.0, 0.08, 0.05),
        dir: Vec3::NEG_Z,
        power: 1.0,
        secs: 0.5,
    })
    .unwrap();
    assert!(w.air.blow.is_some());
    for _ in 0..40 {
        w.step();
    }
    assert!(w.air.blow.is_none(), "the puff never ended");
}
