//! Sound, all made as it plays: the fire's roar and fizz, crackles and pops shaped from
//! tiny bursts (no two alike), hiss from wet wood, thuds, and the music. One mixer feeds
//! one stereo output.

use pyrenity_sim::burn::Event;

/// A two pole resonant band pass.
#[derive(Clone, Copy, Default)]
struct Resonator {
    a1: f32,
    a2: f32,
    gain: f32,
    y1: f32,
    y2: f32,
}

impl Resonator {
    fn new(freq: f32, q: f32, rate: f32) -> Resonator {
        let w = std::f32::consts::TAU * freq / rate;
        let r = (1.0 - w / (2.0 * q)).clamp(0.0, 0.9995);
        Resonator {
            a1: 2.0 * r * w.cos(),
            a2: -r * r,
            gain: 1.0 - r,
            y1: 0.0,
            y2: 0.0,
        }
    }

    fn tick(&mut self, x: f32) -> f32 {
        let y = self.gain * x + self.a1 * self.y1 + self.a2 * self.y2;
        self.y2 = self.y1;
        self.y1 = y;
        y
    }
}

/// One crackle: a sharp snap (or a few, irregular), each a burst of noise through a
/// broad, quickly damped resonance. It may wait a moment before it sounds.
struct Crackle {
    clicks: Vec<Click>,
    pan: f32,
    age: u32,
    life: u32,
    /// Samples to wait before it starts.
    delay: u32,
}

struct Click {
    start: u32,
    len: u32,
    amp: f32,
    res: Resonator,
    /// A low body under a big pop.
    thump: Option<(Resonator, f32)>,
}

/// Something heard, from the sim, with where it was (x across the fire).
#[derive(Clone, Copy, Debug)]
pub enum Sound {
    Pop { x: f32, size: f32, sharp: f32 },
    Tick { x: f32, size: f32, sharp: f32 },
    Thud { x: f32, size: f32 },
    Whoosh { x: f32 },
}

pub use crate::music::Mood;
use crate::music::{Music, Noise};

pub struct Synth {
    rate: f32,
    noise: Noise,
    /// How strongly it is burning, 0 to about 1.5, eased toward `power_goal`.
    power: f32,
    power_goal: f32,
    /// Wet wood boiling, 0 to 1.
    hiss: f32,
    hiss_goal: f32,
    /// Crackle character of what is burning: 0 soft (oak) to 1 sharp (pine, cedar).
    pub sharp: f32,
    roar_lp: [f32; 4],
    /// Fast flutter of the flames (not slow gusts, which sound like wind).
    flutter: f32,
    flutter_goal: f32,
    /// The fizz of tiny crackles under everything.
    fizz: Resonator,
    crackles: Vec<Crackle>,
    pub music: Music,
    pub fx_volume: f32,
    pub music_volume: f32,
    /// The fire's time scale. Sounds are heard at the real pace, not sped up with it.
    pub time_scale: f32,
    /// Pops allowed right now (refills over time), so they never pile up.
    budget: f32,
    /// Everything fades out while heavy work runs (so it can't stutter), then back in.
    duck: f32,
    pub ducked: bool,
    pub on: bool,
    /// The sea is near (at the beach): waves build, break and wash up the sand.
    pub waves: bool,
    pub waves_volume: f32,
    /// Two waves in turn: (phase 0 to 1, seconds per wave, low-pass state).
    surf: [(f32, f32, f32, f32); 2],
    /// How present the sea is, eased in and out.
    sea: f32,
    /// Out in the woods (by the campfire): crickets, and now and then an owl.
    pub night: bool,
    pub night_volume: f32,
    woods: Woods,
}

/// A cricket: chirps of a few quick pulses, over and over, resting now and then.
struct Cricket {
    t: f32,
    period: f32,
    rest: f32,
    pitch: f32,
    pan: f32,
    amp: f32,
    osc: f32,
}

/// The woods at night around a campfire.
struct Woods {
    crickets: [Cricket; 3],
    /// Seconds till the owl calls again.
    owl_wait: f32,
    /// A call under way: (seconds in, pitch, pan, oscillator phase).
    owl: Option<(f32, f32, f32, f32)>,
    /// How present it is, eased in and out.
    amt: f32,
}

impl Woods {
    fn new() -> Woods {
        let c = |period: f32, pitch: f32, pan: f32, amp: f32| Cricket {
            t: 0.0,
            period,
            rest: 0.0,
            pitch,
            pan,
            amp,
            osc: 0.0,
        };
        Woods {
            crickets: [
                c(0.62, 4400.0, -0.6, 0.016),
                c(0.71, 4700.0, 0.5, 0.012),
                c(0.83, 4150.0, 0.1, 0.008),
            ],
            owl_wait: 12.0,
            owl: None,
            amt: 0.0,
        }
    }

    /// One sample, left and right.
    fn tick(&mut self, n: &mut Noise, dt: f32) -> (f32, f32) {
        let (mut l, mut r) = (0.0, 0.0);
        const PULSE: f32 = 0.034;
        for c in &mut self.crickets {
            c.osc = (c.osc + c.pitch * dt).fract();
            if c.rest > 0.0 {
                c.rest -= dt;
                continue;
            }
            c.t += dt;
            if c.t >= c.period {
                c.t -= c.period;
                // Now and then a cricket stops for a while.
                if n.next() < 0.03 {
                    c.rest = n.range(2.0, 9.0);
                }
            }
            // Three quick pulses at the start of each chirp.
            let k = c.t / PULSE;
            if k < 3.0 {
                let within = k.fract() * PULSE;
                if within < 0.02 {
                    let e = (std::f32::consts::PI * within / 0.02).sin();
                    let s = (std::f32::consts::TAU * c.osc).sin() * e * e * c.amp;
                    l += s * (1.0 - c.pan) * 0.5;
                    r += s * (1.0 + c.pan) * 0.5;
                }
            }
        }
        // A great horned owl far off: hoo, hoo-hoo, hooo.
        self.owl_wait -= dt;
        if self.owl_wait <= 0.0 && self.owl.is_none() {
            self.owl = Some((0.0, n.range(300.0, 350.0), n.bi() * 0.7, 0.0));
            self.owl_wait = n.range(25.0, 70.0);
        }
        if let Some(o) = &mut self.owl {
            o.0 += dt;
            const NOTES: [(f32, f32); 4] = [(0.0, 0.42), (0.72, 0.18), (0.98, 0.18), (1.45, 0.6)];
            let mut e = 0.0;
            let mut drop = 0.0;
            for (start, len) in NOTES {
                let u = (o.0 - start) / len;
                if (0.0..1.0).contains(&u) {
                    e = (std::f32::consts::PI * u).sin().powf(0.7);
                    drop = u;
                }
            }
            o.3 = (o.3 + o.1 * (1.0 - 0.07 * drop) * dt).fract();
            let ph = std::f32::consts::TAU * o.3;
            let s = (ph.sin() + 0.2 * (2.0 * ph).sin()) * e * 0.035;
            l += s * (1.0 - o.2) * 0.5;
            r += s * (1.0 + o.2) * 0.5;
            if o.0 > 2.2 {
                self.owl = None;
            }
        }
        (l, r)
    }
}

/// One wave's sound at `phase` (0 to 1): how loud, and how bright (a low-pass amount).
fn wave_shape(phase: f32) -> (f32, f32) {
    if phase < 0.55 {
        // Rolling in: a low rumble swelling.
        let k = phase / 0.55;
        (0.25 + 0.45 * k * k, 0.015 + 0.02 * k)
    } else if phase < 0.62 {
        // Breaking: a bright crash.
        let k = (phase - 0.55) / 0.07;
        (
            0.7 + 0.5 * (k * std::f32::consts::PI).sin(),
            0.035 + 0.25 * k,
        )
    } else {
        // Washing up the sand and back: a hiss fading out.
        let k = (phase - 0.62) / 0.38;
        ((1.0 - k).powf(1.6) * 0.9 + 0.12, 0.28 * (1.0 - k) + 0.03)
    }
}

impl Synth {
    pub fn new(rate: f32) -> Synth {
        Synth {
            rate,
            noise: Noise(0x9E37_79B9_7F4A_7C15),
            power: 0.0,
            power_goal: 0.0,
            hiss: 0.0,
            hiss_goal: 0.0,
            sharp: 0.4,
            roar_lp: [0.0; 4],
            flutter: 0.5,
            flutter_goal: 0.5,
            fizz: Resonator::new(3800.0, 3.0, rate),
            crackles: Vec::new(),
            music: Music::new(rate),
            fx_volume: 0.8,
            music_volume: 0.5,
            time_scale: 1.0,
            budget: 2.0,
            duck: 1.0,
            ducked: false,
            on: true,
            waves: false,
            waves_volume: 0.6,
            surf: [(0.0, 8.5, 0.0, 0.0), (0.5, 10.5, 0.0, 0.0)],
            sea: 0.0,
            night: false,
            night_volume: 0.6,
            woods: Woods::new(),
        }
    }

    pub fn mood(&self) -> Mood {
        self.music.mood()
    }

    pub fn set_mood(&mut self, mood: Mood) {
        self.music.set_mood(mood);
    }

    pub fn set_rate(&mut self, rate: f32) {
        if (rate - self.rate).abs() > 1.0 {
            let mut music = Music::new(rate);
            music.keep_settings(&self.music);
            *self = Synth {
                fx_volume: self.fx_volume,
                music_volume: self.music_volume,
                music,
                ..Synth::new(rate)
            };
        }
    }

    /// How the fire is right now: its power (0 to about 1.5) and how much is hissing.
    pub fn set_fire(&mut self, power: f32, hiss: f32, sharp: f32) {
        self.power_goal = power.clamp(0.0, 2.0);
        self.hiss_goal = hiss.clamp(0.0, 1.0);
        self.sharp = sharp;
        self.music.energy = power.min(1.0);
    }

    pub fn play(&mut self, s: Sound) {
        if self.crackles.len() > 32 {
            return;
        }
        let rate = self.rate;
        let n = &mut self.noise;
        let ms = |m: f32| (m * rate / 1000.0) as u32;
        let (size, pan, sharp, big) = match s {
            Sound::Pop { x, size, sharp } => (size, x, sharp, true),
            Sound::Tick { x, size, sharp } => (size * 0.5, x, sharp, false),
            Sound::Thud { x, size } => {
                // A soft knock and a little crunch.
                let mut clicks = vec![Click {
                    start: 0,
                    len: ms(30.0),
                    amp: 0.5 * size,
                    res: Resonator::new(n.range(90.0, 160.0), 3.0, rate),
                    thump: None,
                }];
                for k in 0..(2.0 + size * 3.0) as u32 {
                    clicks.push(Click {
                        start: ms(5.0 + k as f32 * n.range(4.0, 14.0)),
                        len: ms(n.range(1.0, 4.0)),
                        amp: n.range(0.05, 0.2) * size,
                        res: Resonator::new(n.range(800.0, 2500.0), 4.0, rate),
                        thump: None,
                    });
                }
                self.crackles.push(Crackle {
                    clicks,
                    pan: (x * 1.8).clamp(-0.8, 0.8),
                    age: 0,
                    life: ms(260.0),
                    delay: 0,
                });
                return;
            }
            Sound::Whoosh { x } => {
                let clicks = vec![Click {
                    start: 0,
                    len: ms(420.0),
                    amp: 0.1,
                    res: Resonator::new(n.range(250.0, 500.0), 1.2, rate),
                    thump: None,
                }];
                self.crackles.push(Crackle {
                    clicks,
                    pan: (x * 1.8).clamp(-0.8, 0.8),
                    age: 0,
                    life: ms(460.0),
                    delay: 0,
                });
                return;
            }
        };
        // Loudness varies a lot from one to the next: mostly modest, now and then a
        // loud one.
        let loud = n.next().powf(1.6) * 0.85 + 0.15;
        let mut clicks = Vec::with_capacity(4);
        // The snap: a very short burst, broad and bright, gone in a few milliseconds.
        let f = n.range(1800.0, 4200.0) * (1.0 + sharp * n.range(0.0, 0.5));
        clicks.push(Click {
            start: 0,
            len: ms(n.range(0.12, 0.35)),
            amp: loud * (0.6 + size) * if big { 1.2 } else { 0.7 },
            res: Resonator::new(f, n.range(0.8, 1.4), rate),
            thump: if big {
                // A pop has a little body under the snap.
                Some((
                    Resonator::new(n.range(110.0, 240.0), 2.2, rate),
                    size * n.range(0.5, 1.0),
                ))
            } else {
                None
            },
        });
        if big {
            // Then a short hiss of sparks.
            clicks.push(Click {
                start: ms(n.range(0.5, 1.5)),
                len: ms(n.range(10.0, 30.0)),
                amp: loud * 0.12 * (0.5 + size),
                res: Resonator::new(n.range(3000.0, 6000.0), 0.7, rate),
                thump: None,
            });
        }
        // Wood crackles in irregular little runs: a few more snaps, quickly and unevenly,
        // each softer.
        let mut at = 0.0;
        let extra = if big {
            (n.next() * 2.0) as usize
        } else {
            (n.next() < 0.35) as usize * (1 + (n.next() * 2.0) as usize)
        };
        for _ in 0..extra {
            at += -n.next().max(0.02).ln() * 9.0;
            clicks.push(Click {
                start: ms(at),
                len: ms(n.range(0.08, 0.25)),
                amp: loud * n.range(0.15, 0.6),
                res: Resonator::new(n.range(1500.0, 4500.0), n.range(0.8, 1.4), rate),
                thump: None,
            });
        }
        self.crackles.push(Crackle {
            clicks,
            pan: (pan * 1.8 + n.bi() * 0.1).clamp(-0.85, 0.85),
            age: 0,
            life: ms(at + 60.0),
            delay: 0,
        });
    }

    /// Turns sim events into sounds. When the fire runs faster than real time, only some
    /// are heard, so the crackling keeps a real pace.
    pub fn hear(&mut self, events: &[Event], sharp: f32) {
        let keep = 1.0 / self.time_scale.max(1.0);
        for e in events {
            match *e {
                Event::Pop { at, size } => {
                    if self.noise.next() < keep && self.budget >= 1.0 {
                        self.budget -= 1.0;
                        self.play(Sound::Pop {
                            x: at.x,
                            size: size.min(1.2),
                            sharp,
                        });
                        self.spread_last();
                    }
                }
                Event::Tick { at, size } => {
                    if self.noise.next() < keep * 0.5 && self.budget >= 1.0 {
                        self.budget -= 0.5;
                        self.play(Sound::Tick {
                            x: at.x,
                            size,
                            sharp,
                        });
                        self.spread_last();
                    }
                }
                Event::Fall { at, size } => self.play(Sound::Thud { x: at.x, size }),
                Event::Catch { at } => {
                    if self.noise.next() < 0.08 * keep {
                        self.play(Sound::Whoosh { x: at.x });
                    }
                }
                Event::Hiss { .. } => {}
            }
        }
    }

    /// The sim hands over a tenth of a second of events at once: spread the newest sound
    /// out over that time, so they don't all land together.
    fn spread_last(&mut self) {
        let span = (self.rate * 0.1) as u32;
        let d = (self.noise.next() * span as f32) as u32;
        if let Some(c) = self.crackles.last_mut() {
            c.delay = d;
        }
    }

    /// Fades everything out before heavy work, or back in after.
    pub fn set_ducked(&mut self, ducked: bool) {
        self.ducked = ducked;
    }

    /// Where the nearer wave is, 0 to 1 (rolling in, breaking at about 0.55, washing up
    /// and back), so the picture can match what is heard.
    pub fn wave_phase(&self) -> f32 {
        self.surf[0].0
    }

    /// Fully faded out, so heavy work can start.
    pub fn is_quiet(&self) -> bool {
        self.duck < 0.02 || !self.on
    }

    /// Fills interleaved stereo samples.
    pub fn fill(&mut self, out: &mut [f32]) {
        let frames = out.len() / 2;
        let rate = self.rate;
        let dt = 1.0 / rate;
        for f in 0..frames {
            if !self.on {
                out[f * 2] = 0.0;
                out[f * 2 + 1] = 0.0;
                continue;
            }
            if self.ducked {
                self.duck = (self.duck - dt / 0.25).max(0.0);
            } else {
                self.duck = (self.duck + dt / 1.5).min(1.0);
            }
            self.power += (self.power_goal - self.power) * dt * 0.8;
            self.hiss += (self.hiss_goal - self.hiss) * dt * 1.5;
            // Up to three pops a second, a few more in a burst.
            self.budget = (self.budget + dt * 3.0).min(4.0);
            let p = self.power.min(1.5);
            // The roar: a low rumble with a quick flutter (slow swells sound like wind).
            if f % 96 == 0 {
                self.flutter_goal = 0.55 + 0.45 * self.noise.next();
            }
            self.flutter += (self.flutter_goal - self.flutter) * dt * 40.0;
            let w = self.noise.bi();
            let a = 0.009;
            self.roar_lp[0] += (w - self.roar_lp[0]) * a;
            self.roar_lp[1] += (self.roar_lp[0] - self.roar_lp[1]) * a;
            // A little body above the rumble: the flames themselves.
            self.roar_lp[2] += (w - self.roar_lp[2]) * 0.06;
            self.roar_lp[3] += (self.roar_lp[2] - self.roar_lp[3]) * 0.06;
            let body = self.roar_lp[2] - self.roar_lp[3];
            let roar = (self.roar_lp[1] * 3.0 + body * 0.06) * p * self.flutter;
            // Fizz: many tiny, very soft crackles.
            let spark = if self.noise.next() < dt * (40.0 + 260.0 * p) {
                self.noise.bi() * (0.02 + 0.08 * self.noise.next().powi(3))
            } else {
                0.0
            };
            let fizz = self.fizz.tick(spark) * 1.2 * p.min(1.0);
            // Hiss: high, soft noise from wet wood.
            let hiss = (w - self.roar_lp[2]) * 0.025 * self.hiss;
            let mut l = roar + hiss + fizz;
            let mut r = roar * 0.95 + hiss - fizz * 0.6;
            // Now and then a small crackle on its own, more for a bigger fire.
            if self.noise.next() < dt * (0.25 + 2.0 * p) * (0.5 + 0.8 * self.sharp) {
                let x = self.noise.bi() * 0.25;
                let size = self.noise.range(0.05, 0.4);
                self.play(Sound::Tick {
                    x,
                    size,
                    sharp: self.sharp,
                });
            }
            for c in &mut self.crackles {
                if c.delay > 0 {
                    c.delay -= 1;
                    continue;
                }
                let mut s = 0.0;
                for k in &mut c.clicks {
                    if c.age >= k.start && c.age < k.start + k.len * 6 {
                        let t = (c.age - k.start) as f32 / k.len.max(1) as f32;
                        let env = (-t * 1.6).exp();
                        let x = if c.age < k.start + k.len {
                            self.noise.bi() * k.amp * env
                        } else {
                            0.0
                        };
                        s += k.res.tick(x) * 3.0;
                        if let Some((thump, amp)) = &mut k.thump {
                            s += thump.tick(x * *amp) * 3.0;
                        }
                    } else if c.age >= k.start + k.len * 6 {
                        s += k.res.tick(0.0) * 3.0;
                    }
                }
                let pan = c.pan;
                l += s * (1.0 - pan) * 0.5;
                r += s * (1.0 + pan) * 0.5;
                c.age += 1;
            }
            let fx = self.fx_volume;
            l *= fx;
            r *= fx;
            // The sea, off to the back: waves building, breaking and washing up.
            let goal = if self.waves { 1.0 } else { 0.0 };
            self.sea += (goal - self.sea) * dt * 0.5;
            if self.sea > 0.001 {
                for (k, w) in self.surf.iter_mut().enumerate() {
                    w.0 += dt / w.1;
                    if w.0 >= 1.0 {
                        w.0 -= 1.0;
                        w.1 = 7.0 + 5.0 * self.noise.next();
                    }
                    let (amp, bright) = wave_shape(w.0);
                    let x = self.noise.bi();
                    w.2 += (x - w.2) * bright;
                    w.3 += (w.2 - w.3) * bright;
                    let s = (w.2 * 0.6 + w.3 * 0.9) * amp * 0.35 * self.sea * self.waves_volume;
                    let pan = if k == 0 { -0.35 } else { 0.35 };
                    l += s * (1.0 - pan);
                    r += s * (1.0 + pan);
                }
            }
            // The woods at night, round the campfire.
            let goal = if self.night { 1.0 } else { 0.0 };
            self.woods.amt += (goal - self.woods.amt) * dt * 0.5;
            if self.woods.amt > 0.001 {
                let (wl, wr) = self.woods.tick(&mut self.noise, dt);
                let k = self.woods.amt * self.night_volume;
                l += wl * k;
                r += wr * k;
            }
            let (ml, mr) = self.music.tick(dt);
            let mv = self.music_volume;
            l += ml * mv;
            r += mr * mv;
            let d = self.duck * self.duck;
            out[f * 2] = soft_clip(l * d);
            out[f * 2 + 1] = soft_clip(r * d);
        }
        self.crackles.retain(|c| c.age < c.life);
    }
}

fn soft_clip(x: f32) -> f32 {
    if x.abs() < 0.6 {
        x
    } else {
        x.signum() * (0.6 + (1.0 - (-(x.abs() - 0.6) * 2.5).exp()) * 0.38)
    }
}
