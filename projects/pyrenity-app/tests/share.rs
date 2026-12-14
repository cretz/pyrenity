//! A shared fire, end to end: a host and two guests (one joining late), messages passed
//! with some delay, everyone doing things. They must stay in step the whole time.

use pyrenity_app::music::Mood;
use pyrenity_app::render::{Quality, Renderer};
use pyrenity_app::share::{SHARED_PICTURE, To};
use pyrenity_app::sim::command::Command;
use pyrenity_app::sim::glam::{Quat, Vec2, Vec3};
use pyrenity_app::sim::log::Shape;
use pyrenity_app::sim::sheet::SheetKind;
use pyrenity_app::sim::treats::Salt;
use pyrenity_app::sim::wood::Wood;
use pyrenity_app::{App, paper, wgpu};

fn app(seed: u64) -> App {
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
    let ask = |fallback: bool| {
        pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            force_fallback_adapter: fallback,
            ..Default::default()
        }))
    };
    let adapter = ask(false).or_else(|_| ask(true)).expect("no GPU adapter");
    let (device, queue) =
        pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor::default()))
            .expect("no GPU device");
    let renderer = Renderer::new(
        device,
        queue,
        wgpu::TextureFormat::Rgba8UnormSrgb,
        (320, 180),
        Quality::tier(0),
    );
    let mut app = App::new(renderer, seed);
    app.start_cozy();
    app
}

/// A message on its way: frame it arrives, from, to, bytes.
type Flight = (u32, u32, u32, Vec<u8>);

/// Sends what each device has to send, arriving `delay` frames later. Device 0 hosts,
/// and peer numbers are device numbers.
fn post(apps: &mut [App], joined: &[bool], frame: u32, delay: u32, air: &mut Vec<Flight>) {
    for (i, a) in apps.iter_mut().enumerate() {
        for (to, bytes) in a.share_take_outbox() {
            let guests = (1..joined.len() as u32).filter(|&k| joined[k as usize]);
            let targets: Vec<u32> = match to {
                To::Host => vec![0],
                To::Peer(p) => vec![p],
                To::Everyone => guests.collect(),
                To::Others(p) => guests.filter(|&k| k != p).collect(),
            };
            for t in targets {
                air.push((frame + delay, i as u32, t, bytes.clone()));
            }
        }
    }
}

fn deliver(apps: &mut [App], frame: u32, air: &mut Vec<Flight>) {
    let mut keep = Vec::new();
    for (at, from, to, bytes) in air.drain(..) {
        if at <= frame {
            apps[to as usize].share_receive(from, &bytes);
        } else {
            keep.push((at, from, to, bytes));
        }
    }
    *air = keep;
}

#[test]
fn a_shared_fire_stays_in_step() {
    let mut apps = vec![app(1), app(2), app(3)];
    let mut joined = [true, false, false];
    let mut air: Vec<Flight> = Vec::new();
    let mut saw_shared_note = false;
    let mut matched_late = 0;
    apps[0].share_host();
    for frame in 0..1200u32 {
        match frame {
            5 => {
                joined[1] = true;
                apps[1].share_guest();
                apps[1].share_hello();
            }
            90 => {
                let at = apps[0].world.logs[0].pos;
                let _ = apps[0].apply(&Command::Poke {
                    at,
                    dir: Vec3::new(0.0, -0.3, -1.0).normalize(),
                    hard: true,
                });
            }
            120 => {
                let _ = apps[1].apply(&Command::Bring {
                    wood: Wood::Birch,
                    shape: Shape::Round,
                    radius: 0.045,
                    length: 0.33,
                    pos: Vec3::new(0.03, 0.26, -0.21),
                    rot: Quat::from_rotation_y(0.3),
                    damp: false,
                });
            }
            150 => {
                let note = apps[1]
                    .paper
                    .add_picture(paper::note_picture("Shared warmth."));
                let _ = apps[1].apply(&Command::AddSheet {
                    kind: SheetKind::Note { note },
                    size: Vec2::new(0.1, 0.12),
                    at: Vec3::new(0.0, 0.3, -0.2),
                    rot: Quat::IDENTITY,
                });
            }
            300 => {
                joined[2] = true;
                apps[2].share_guest();
                apps[2].share_hello();
            }
            420 => {
                let _ = apps[2].apply(&Command::Sprinkle {
                    salt: Salt::Lithium,
                    at: Vec3::new(0.0, 0.3, -0.22),
                });
                apps[0].start_build();
            }
            480 => {
                let _ = apps[1].apply(&Command::AddLog {
                    wood: Wood::Pine,
                    shape: Shape::Half,
                    radius: 0.05,
                    length: 0.3,
                    moisture: 0.1,
                    pos: Vec3::new(0.0, 0.12, -0.2),
                    rot: Quat::IDENTITY,
                });
            }
            540 => apps[0].cancel_build(),
            600 => {
                apps[2].undo();
            }
            // Something goes wrong on one device: it must notice and be sent the fire again.
            700 => apps[1].world.rng = pyrenity_app::sim::rng::Rng::new(99),
            900 => matched_late = apps[1].share.as_ref().map_or(0, |s| s.matched),
            // A guest steers the view: everyone looks that way.
            1000 => apps[1].gesture(1.3, 20.0, -10.0),
            // A guest changes the music: everyone hears it.
            950 => {
                if let Ok(mut m) = apps[2].synth.lock() {
                    m.music.toggle(Mood::Holiday);
                    m.music.layers[0].volume = 0.3;
                }
                apps[2].mix_changed();
            }
            // Two guests change it at once: all must still end the same.
            960 => {
                for (i, vol) in [(1, 0.7), (2, 0.5)] {
                    if let Ok(mut m) = apps[i].synth.lock() {
                        m.music.layers[0].volume = vol;
                    }
                    apps[i].mix_changed();
                }
            }
            // And steer at once.
            1010 => {
                apps[1].gesture(0.6, -15.0, 5.0);
                apps[2].gesture(1.1, 25.0, 0.0);
            }
            _ => {}
        }
        for a in apps.iter_mut() {
            a.advance(1.0 / 60.0);
        }
        post(&mut apps, &joined, frame, 4, &mut air);
        deliver(&mut apps, frame, &mut air);
        // The note shows on every device, with its picture.
        for a in &apps[1..] {
            for s in &a.world.sheets {
                if let SheetKind::Note { note } = s.kind
                    && note & SHARED_PICTURE != 0
                    && a.paper.pictures.contains_key(&note)
                {
                    saw_shared_note = true;
                }
            }
        }
    }
    assert!(saw_shared_note, "the shared note never showed");
    for (i, a) in apps.iter().enumerate().skip(1) {
        let s = a.share.as_ref().expect("still sharing");
        assert!(s.joined, "guest {i} never joined");
        // Guest 1 was knocked apart on purpose, once.
        assert_eq!(s.apart_count, u32::from(i == 1), "guest {i} fell apart");
        assert!(
            s.matched >= 3,
            "guest {i} compared only {} times",
            s.matched
        );
        println!(
            "guest {i}: step {} vs host {}, {} checks matched",
            a.world.steps, apps[0].world.steps, s.matched
        );
    }
    // The music, too: the late guest got the host's mix on joining, then all heard the
    // change one guest made.
    let mix = |a: &App| a.synth.lock().map(|m| m.music.mix()).ok();
    assert_eq!(mix(&apps[0]), mix(&apps[2]));
    assert_eq!(mix(&apps[1]), mix(&apps[2]));
    let holiday = mix(&apps[0]).is_some_and(|m| m.0.iter().any(|l| l.0 == Mood::Holiday && l.1));
    assert!(holiday, "the guest's music didn't reach the host");
    // And the view: steered by guests, at once, and everyone looks the same way.
    let view = apps[0].rig.expect("the guests steered");
    for (i, a) in apps.iter().enumerate().skip(1) {
        assert_eq!(a.rig, Some(view), "guest {i} looks another way");
    }
    let back = apps[1].share.as_ref().map_or(0, |s| s.matched);
    assert!(back > matched_late, "guest 1 never came back in step");
    // What each did happened everywhere: the birch log brought by a guest is in the
    // host's fire (or was, before the build), and everyone has the same logs now.
    let ids = |a: &App| a.world.logs.iter().map(|l| l.id).collect::<Vec<_>>();
    assert_eq!(ids(&apps[0]), ids(&apps[1]));
    assert_eq!(ids(&apps[0]), ids(&apps[2]));
}
