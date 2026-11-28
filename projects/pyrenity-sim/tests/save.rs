//! A kept fire comes back as it was.

use pyrenity_sim::World;
use pyrenity_sim::command::Command;
use pyrenity_sim::preset::Layout;
use pyrenity_sim::save::{from_base64, to_base64};
use pyrenity_sim::wood::Wood;

#[test]
fn save_and_load_round_trip() {
    let mut w = World::new(9);
    w.apply(&Command::Build {
        layout: Layout::Teepee,
        wood: Wood::Birch,
        warm: Some(900.0),
    })
    .unwrap();
    w.apply(&Command::TimeScale { scale: 10.0 }).unwrap();
    let text = to_base64(&w.save_bytes());
    println!("save is {} chars", text.len());
    let back = World::load_bytes(&from_base64(&text).unwrap()).unwrap();
    assert_eq!(back.logs.len(), w.logs.len());
    assert_eq!(back.settings.time_scale, 10.0);
    let mass = |w: &World| w.logs.iter().map(|l| l.mass()).sum::<f32>();
    assert!(
        (mass(&back) - mass(&w)).abs() < 0.05,
        "{} vs {}",
        mass(&back),
        mass(&w)
    );
    let hot = |w: &World| {
        w.logs
            .iter()
            .flat_map(|l| &l.cells)
            .filter(|c| c.t > 400.0)
            .count()
    };
    let (a, b) = (hot(&w), hot(&back));
    assert!(a.abs_diff(b) < 5, "{a} vs {b} hot cells");
}

#[test]
fn a_fire_comes_back_burning_just_as_hard() {
    let mut w = World::new(4);
    w.apply(&Command::Build {
        layout: Layout::Classic,
        wood: Wood::Oak,
        warm: Some(1500.0),
    })
    .unwrap();
    let mut back = World::load_bytes(&w.save_bytes()).unwrap();
    w.fast_forward(2.0);
    back.fast_forward(2.0);
    let (a, b) = (w.power(), back.power());
    println!("just after: {a:.0} W kept going, {b:.0} W loaded");
    assert!(
        b > a * 0.75,
        "the loaded fire came back smaller: {b} vs {a}"
    );
    w.fast_forward(60.0);
    back.fast_forward(60.0);
    let (a, b) = (w.power(), back.power());
    println!("a minute on: {a:.0} W kept going, {b:.0} W loaded");
    assert!(b > a * 0.6, "the loaded fire died down: {b} vs {a}");
}
