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

#[test]
fn pops_stand_out_from_the_roar() {
    let peak_of = |pop: bool| {
        let mut s = Synth::new(48_000.0);
        s.set_mood(Mood::Off);
        s.set_fire(if pop { 0.0 } else { 1.0 }, 0.0, 0.6);
        if pop {
            s.play(Sound::Pop {
                x: 0.0,
                size: 0.8,
                sharp: 0.6,
            });
        }
        let mut buf = vec![0.0f32; 48_000];
        s.fill(&mut buf);
        let peak = buf.iter().fold(0.0f32, |m, x| m.max(x.abs()));
        // How long it rings: samples above a tenth of its peak.
        let ring = buf.iter().filter(|x| x.abs() > peak * 0.1).count();
        (peak, ring)
    };
    let (pop, ring) = peak_of(true);
    let (bed, _) = peak_of(false);
    println!("pop peak {pop:.3} ringing {ring} samples, fire bed peak {bed:.3}");
    assert!(pop > bed * 1.5, "a pop should stand out: {pop} vs {bed}");
    assert!(
        ring < 48 * 40,
        "a pop should be short, not an echo: {ring} samples"
    );
}
