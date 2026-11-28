//! The sound stays sane: no silence when burning, no clipping, nothing broken.

use pyrenity_app::audio::{Mood, Sound, Synth};

fn stats(s: &mut Synth, secs: f32) -> (f32, f32) {
    let mut buf = vec![0.0f32; 4096];
    let mut sum = 0.0f64;
    let mut n = 0usize;
    let mut peak = 0.0f32;
    let blocks = (secs * 48_000.0 / 2048.0) as usize;
    for _ in 0..blocks {
        s.fill(&mut buf);
        for &x in &buf {
            assert!(x.is_finite(), "not a number");
            sum += (x * x) as f64;
            peak = peak.max(x.abs());
            n += 1;
        }
    }
    (((sum / n as f64).sqrt()) as f32, peak)
}

#[test]
fn fire_and_music_sound_sane() {
    for mood in Mood::ALL {
        let mut s = Synth::new(48_000.0);
        s.set_mood(mood);
        s.set_fire(1.0, 0.2, 0.6);
        for k in 0..20 {
            s.play(Sound::Pop {
                x: (k as f32 - 10.0) * 0.03,
                size: 0.8,
                sharp: 0.7,
            });
        }
        let (rms, peak) = stats(&mut s, 8.0);
        println!("{mood:?}: rms {rms:.4} peak {peak:.3}");
        assert!(rms > 0.002, "{mood:?} too quiet");
        assert!(peak <= 1.0, "{mood:?} clips");
    }
}
