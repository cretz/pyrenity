//! Whole fires burned start to finish, checking they behave like fires.

use pyrenity_sim::World;
use pyrenity_sim::command::Command;
use pyrenity_sim::preset::Layout;
use pyrenity_sim::wood::Wood;

fn lit(layout: Layout, wood: Wood) -> World {
    let mut w = World::new(7);
    w.apply(&Command::Build {
        layout,
        wood,
        warm: None,
    })
    .unwrap();
    let at: Vec<_> = w.tinder.iter().map(|t| t.pos).collect();
    for p in at {
        w.light(p, 8.0);
    }
    w
}

/// Burns for `mins` sim minutes, printing a line every `every` minutes.
fn burn(w: &mut World, mins: u32, every: u32, name: &str) -> Vec<f32> {
    let mut power = Vec::new();
    for m in 0..mins {
        w.fast_forward(60.0);
        power.push(w.power());
        if m % every == every - 1 {
            println!("{name} {:>3}m {}", m + 1, w.summary());
        }
    }
    power
}

#[test]
fn classic_oak_catches_and_lasts() {
    let mut w = lit(Layout::Classic, Wood::Oak);
    let p = burn(&mut w, 150, 10, "oak");
    let peak = p.iter().cloned().fold(0.0, f32::max);
    assert!(peak > 3000.0, "never got going, peak {peak}");
    // Still burning at half an hour.
    assert!(p[30] > 1000.0, "out too soon: {}", p[30]);
}

#[test]
#[ignore]
fn every_layout() {
    for layout in Layout::ALL {
        for wood in [Wood::Oak, Wood::Pine] {
            let mut w = lit(layout, wood);
            burn(
                &mut w,
                90,
                15,
                &format!("{} {}", layout.name(), wood.name()),
            );
        }
    }
}

#[test]
fn same_seed_same_fire() {
    let mut a = lit(Layout::Teepee, Wood::Birch);
    let mut b = lit(Layout::Teepee, Wood::Birch);
    for _ in 0..300 {
        a.tick();
        b.tick();
    }
    assert_eq!(a.summary(), b.summary());
}

#[test]
#[ignore]
fn early_minutes() {
    let mut w = lit(Layout::Classic, Wood::Oak);
    for s in 0..48 {
        w.fast_forward(5.0);
        let kind: Vec<String> = w
            .logs
            .iter()
            .map(|l| {
                let t = l.cells.iter().map(|c| c.t).fold(0.0f32, f32::max);
                let f = l.cells.iter().filter(|c| c.flame > 0.1).count();
                format!("{:.0}/{}", t, f)
            })
            .collect();
        let tind: Vec<String> = w.tinder.iter().map(|t| format!("{:.2}", t.flame)).collect();
        println!(
            "{:>4}s {} | tinder {:?} | logs {:?}",
            (s + 1) * 5,
            w.summary(),
            tind,
            kind
        );
    }
}

#[test]
#[ignore]
fn kindling_air() {
    let mut w = lit(Layout::Classic, Wood::Oak);
    for s in 0..12 {
        w.fast_forward(5.0);
        let l = &w.logs[2];
        let mut best = (0.0f32, 0.0f32, 0.0f32, 0.0f32);
        for iv in 0..l.nv {
            for iu in 0..l.nu {
                let (p, n) = l.cell_world(iu, iv);
                let q = p + n * 0.025;
                let ta = w.air.temp_at(q);
                if ta > best.0 {
                    best = (ta, w.air.radiant_at(q, n), w.air.o2_at(q), l.cell(iu, iv).t);
                }
            }
        }
        let tmax = w.air.t.iter().cloned().fold(0.0f32, f32::max);
        println!(
            "{:>3}s air@kindling {:.0}C rad {:.0}W/m2 o2 {:.2} cell {:.0}C | air max {:.0} | tinder at {:?} kindling at {:?}",
            (s + 1) * 5,
            best.0,
            best.1,
            best.2,
            best.3,
            tmax,
            w.tinder.first().map(|t| t.pos),
            l.pos
        );
    }
}

#[test]
#[ignore]
fn spread() {
    let mut w = lit(Layout::Classic, Wood::Oak);
    for m in [3, 6, 10, 15, 20, 30, 45, 60] {
        let now = w.time / 60.0;
        w.fast_forward((m as f64 - now) as f32 * 60.0);
        let mut line = format!("{m:>3}m");
        for l in w.logs.iter().filter(|l| l.radius > 0.04) {
            let n = l.cells.len() as f32;
            let fl = l.cells.iter().filter(|c| c.flame > 0.1).count() as f32 / n;
            let ch = l.cells.iter().filter(|c| c.char_ > 0.0008).count() as f32 / n;
            let hot = l.cells.iter().filter(|c| c.t > 500.0).count() as f32 / n;
            let t = l.cells.iter().map(|c| c.t).sum::<f32>() / n;
            line += &format!(
                " | log{} fl {:.0}% char {:.0}% hot {:.0}% T {:.0}",
                l.id,
                fl * 100.0,
                ch * 100.0,
                hot * 100.0,
                t
            );
        }
        println!("{line}");
    }
}
