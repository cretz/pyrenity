//! The music: slow generative moods (piano, cabin strings, a warm hum, holiday bells) and a
//! small holiday orchestra playing old carols (public domain melodies, arranged in code).
//! Everything is synthesized as it plays and goes through a soft room reverb.

use std::f32::consts::TAU;

/// A small fast random source.
#[derive(Clone)]
pub(crate) struct Noise(pub u64);

impl Noise {
    pub fn next(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 40) as f32 / (1u64 << 24) as f32
    }

    /// Uniform in [-1, 1).
    pub fn bi(&mut self) -> f32 {
        self.next() * 2.0 - 1.0
    }

    pub fn range(&mut self, lo: f32, hi: f32) -> f32 {
        lo + (hi - lo) * self.next()
    }
}

/// A musical mood. New ones only go at the end.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mood {
    Off,
    Piano,
    Cabin,
    Drone,
    Holiday,
    Symphony,
}

impl Mood {
    pub const ALL: [Mood; 6] = [
        Mood::Off,
        Mood::Piano,
        Mood::Cabin,
        Mood::Drone,
        Mood::Holiday,
        Mood::Symphony,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Mood::Off => "Quiet",
            Mood::Piano => "Evening piano",
            Mood::Cabin => "Cabin strings",
            Mood::Drone => "Warm hum",
            Mood::Holiday => "Holiday bells",
            Mood::Symphony => "Holiday orchestra",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Timbre {
    Piano,
    Pluck,
    Bell,
    /// A soft bed of strings, slow to swell.
    Pad,
    /// Bowed strings, singing a line.
    Strings,
    Horn,
    Celesta,
    Pizz,
    Harp,
    /// A warm, breathing hum.
    Hum,
    Flute,
    Clarinet,
    Oboe,
    Glock,
    /// Tubular chimes.
    Chime,
    /// Sleigh bells.
    Sleigh,
}

const TABLE: usize = 2048;

/// One cycle of a wave, band limited, read with linear interpolation.
struct Table(Vec<f32>);

impl Table {
    fn new(partials: impl Fn(usize) -> f32) -> Table {
        let mut v = vec![0.0; TABLE];
        for n in 1..=16 {
            let a = partials(n);
            if a == 0.0 {
                continue;
            }
            for (i, s) in v.iter_mut().enumerate() {
                *s += a * (TAU * n as f32 * i as f32 / TABLE as f32).sin();
            }
        }
        let peak = v.iter().fold(0.0f32, |m, s| m.max(s.abs())).max(1e-6);
        Table(v.into_iter().map(|s| s / peak).collect())
    }

    fn at(&self, phase: f32) -> f32 {
        let x = phase.fract() * TABLE as f32;
        let i = x as usize % TABLE;
        let f = x - x.floor();
        self.0[i] * (1.0 - f) + self.0[(i + 1) % TABLE] * f
    }
}

struct Voice {
    freq: f32,
    amp: f32,
    age: u32,
    /// Samples held before letting go.
    hold: u32,
    /// Samples to fade after letting go.
    release: u32,
    phase: [f32; 4],
    kind: Timbre,
    pan: f32,
    /// Plucked string buffer.
    string: Vec<f32>,
    pos: usize,
    damp: f32,
    /// Which mood it belongs to (for that mood's loudness).
    layer: usize,
}

/// Simple room reverb: four combs into two all-passes.
struct Reverb {
    combs: Vec<(Vec<f32>, usize, f32)>,
    alls: Vec<(Vec<f32>, usize)>,
}

impl Reverb {
    fn new(rate: f32, spread: usize) -> Reverb {
        let s = rate / 44100.0;
        let combs = [1557usize, 1617, 1491, 1422]
            .iter()
            .map(|&n| (vec![0.0; ((n + spread) as f32 * s) as usize], 0, 0.0))
            .collect();
        let alls = [556usize, 441]
            .iter()
            .map(|&n| (vec![0.0; ((n + spread) as f32 * s) as usize], 0))
            .collect();
        Reverb { combs, alls }
    }

    fn tick(&mut self, x: f32) -> f32 {
        let mut out = 0.0;
        for (buf, i, lp) in &mut self.combs {
            let y = buf[*i];
            *lp = y * 0.6 + *lp * 0.4;
            buf[*i] = x + *lp * 0.82;
            *i = (*i + 1) % buf.len();
            out += y;
        }
        out *= 0.25;
        for (buf, i) in &mut self.alls {
            let b = buf[*i];
            let y = -out + b;
            buf[*i] = out + b * 0.5;
            *i = (*i + 1) % buf.len();
            out = y;
        }
        out
    }
}

/// A note: semitones from middle C (or `R` for a rest), and its length in eighth notes.
type Note = (i8, u8);
const R: i8 = i8::MIN;

/// A carol: tempo, bar length, the melody, an optional second line, and a chord per bar
/// (bass, then three chord tones, in semitones from middle C).
struct Song {
    eighths_per_min: f32,
    bar: u8,
    lead: &'static [Note],
    counter: &'static [Note],
    chords: &'static [[i8; 4]],
    /// The lead's instrument for each time through, and how the chords are played.
    leads: [Timbre; 4],
    counter_timbre: Timbre,
    accomp: Accomp,
    /// Transposition, semitones.
    key: i8,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Accomp {
    /// Held strings, a cello under them and harp on the beats.
    Sustain,
    /// Plucked strings on the beats.
    Pizz,
    /// Bells ringing out the chord at each bar.
    Bells,
}

const C: [i8; 4] = [-12, 4, 7, 12];
const F: [i8; 4] = [-19, 5, 9, 12];
const G7: [i8; 4] = [-17, 2, 5, 11];
const G: [i8; 4] = [-17, 2, 7, 11];
const D: [i8; 4] = [-22, 2, 6, 9];

// Silent Night (Gruber, 1818), in 6/8.
const SILENT_LEAD: &[Note] = &[
    (7, 3),
    (9, 1),
    (7, 2),
    (4, 6),
    (7, 3),
    (9, 1),
    (7, 2),
    (4, 6),
    (14, 4),
    (14, 2),
    (11, 6),
    (12, 4),
    (12, 2),
    (7, 6),
    (9, 4),
    (9, 2),
    (12, 3),
    (11, 1),
    (9, 2),
    (7, 3),
    (9, 1),
    (7, 2),
    (4, 6),
    (9, 4),
    (9, 2),
    (12, 3),
    (11, 1),
    (9, 2),
    (7, 3),
    (9, 1),
    (7, 2),
    (4, 6),
    (14, 4),
    (14, 2),
    (17, 3),
    (14, 1),
    (11, 2),
    (12, 6),
    (16, 6),
    (12, 3),
    (7, 1),
    (4, 2),
    (7, 3),
    (5, 1),
    (2, 2),
    (0, 12),
];
const SILENT_COUNTER: &[Note] = &[
    (R, 72),
    (17, 12),
    (16, 12),
    (19, 6),
    (17, 6),
    (16, 12),
    (16, 6),
    (14, 6),
    (12, 12),
];
const SILENT_CHORDS: &[[i8; 4]] = &[
    C, C, C, C, G7, G7, C, C, F, F, C, C, F, F, C, C, G7, G7, C, C, C, G7, C, C,
];

// Deck the Halls (Welsh traditional), in 4/4.
const DECK_LEAD: &[Note] = &[
    (7, 3),
    (5, 1),
    (4, 2),
    (2, 2),
    (0, 2),
    (2, 2),
    (4, 2),
    (0, 2),
    (2, 1),
    (4, 1),
    (5, 1),
    (2, 1),
    (4, 3),
    (2, 1),
    (0, 2),
    (-1, 2),
    (0, 4),
    (7, 3),
    (5, 1),
    (4, 2),
    (2, 2),
    (0, 2),
    (2, 2),
    (4, 2),
    (0, 2),
    (2, 1),
    (4, 1),
    (5, 1),
    (2, 1),
    (4, 3),
    (2, 1),
    (0, 2),
    (-1, 2),
    (0, 4),
    (2, 3),
    (4, 1),
    (5, 2),
    (2, 2),
    (4, 3),
    (5, 1),
    (7, 2),
    (2, 2),
    (4, 1),
    (6, 1),
    (7, 2),
    (9, 1),
    (11, 1),
    (12, 2),
    (11, 2),
    (9, 2),
    (7, 4),
    (7, 3),
    (5, 1),
    (4, 2),
    (2, 2),
    (0, 2),
    (2, 2),
    (4, 2),
    (0, 2),
    (9, 1),
    (9, 1),
    (9, 1),
    (9, 1),
    (7, 3),
    (5, 1),
    (4, 2),
    (2, 2),
    (0, 4),
];
const DECK_COUNTER: &[Note] = &[(R, 96), (16, 8), (16, 8), (17, 8), (16, 8)];
const DECK_CHORDS: &[[i8; 4]] = &[C, C, G7, C, C, C, G7, C, G7, C, D, G, C, C, F, C];

// The bell carol (Leontovych's Shchedryk, 1916), in 3/4: the four note figure over a
// falling bass.
const GM: [i8; 4] = [-17, 7, 10, 14];
const GM_F: [i8; 4] = [-19, 7, 10, 14];
const EB: [i8; 4] = [-21, 7, 10, 15];
const D_MAJ: [i8; 4] = [-22, 6, 9, 14];
const BELL_LEAD: &[Note] = &[
    (10, 2),
    (9, 1),
    (10, 1),
    (7, 2),
    (10, 2),
    (9, 1),
    (10, 1),
    (7, 2),
    (10, 2),
    (9, 1),
    (10, 1),
    (7, 2),
    (10, 2),
    (9, 1),
    (10, 1),
    (7, 2),
    (10, 2),
    (9, 1),
    (10, 1),
    (7, 2),
    (10, 2),
    (9, 1),
    (10, 1),
    (7, 2),
    (10, 2),
    (9, 1),
    (10, 1),
    (7, 2),
    (10, 2),
    (9, 1),
    (10, 1),
    (7, 2),
    (10, 2),
    (9, 1),
    (10, 1),
    (7, 2),
    (10, 2),
    (9, 1),
    (10, 1),
    (7, 2),
    (10, 2),
    (9, 1),
    (10, 1),
    (7, 2),
    (10, 2),
    (9, 1),
    (10, 1),
    (7, 2),
    (10, 2),
    (9, 1),
    (10, 1),
    (7, 2),
    (10, 2),
    (9, 1),
    (10, 1),
    (7, 2),
    (10, 2),
    (9, 1),
    (10, 1),
    (7, 2),
    (10, 2),
    (9, 1),
    (10, 1),
    (7, 2),
];
const BELL_COUNTER: &[Note] = &[
    (R, 24),
    (14, 2),
    (12, 1),
    (14, 1),
    (10, 2),
    (14, 2),
    (12, 1),
    (14, 1),
    (10, 2),
    (14, 2),
    (12, 1),
    (14, 1),
    (10, 2),
    (14, 2),
    (12, 1),
    (14, 1),
    (10, 2),
    (19, 6),
    (17, 6),
    (15, 6),
    (14, 6),
    (19, 6),
    (17, 6),
    (15, 6),
    (14, 6),
];
const BELL_CHORDS: &[[i8; 4]] = &[
    GM, GM_F, EB, D_MAJ, GM, GM_F, EB, D_MAJ, GM, GM_F, EB, D_MAJ, GM, GM_F, EB, D_MAJ,
];

const SONGS: [Song; 3] = [
    Song {
        eighths_per_min: 132.0,
        bar: 6,
        lead: SILENT_LEAD,
        counter: SILENT_COUNTER,
        chords: SILENT_CHORDS,
        leads: [
            Timbre::Flute,
            Timbre::Strings,
            Timbre::Clarinet,
            Timbre::Horn,
        ],
        counter_timbre: Timbre::Celesta,
        accomp: Accomp::Sustain,
        key: 2,
    },
    Song {
        eighths_per_min: 210.0,
        bar: 8,
        lead: DECK_LEAD,
        counter: DECK_COUNTER,
        chords: DECK_CHORDS,
        leads: [Timbre::Glock, Timbre::Oboe, Timbre::Strings, Timbre::Flute],
        counter_timbre: Timbre::Clarinet,
        accomp: Accomp::Pizz,
        key: 2,
    },
    Song {
        eighths_per_min: 200.0,
        bar: 6,
        lead: BELL_LEAD,
        counter: BELL_COUNTER,
        chords: BELL_CHORDS,
        leads: [Timbre::Celesta, Timbre::Pizz, Timbre::Glock, Timbre::Flute],
        counter_timbre: Timbre::Strings,
        accomp: Accomp::Bells,
        key: 2,
    },
];

/// Where the orchestra is in its program.
#[derive(Default, Clone)]
struct Program {
    song: usize,
    verse: u8,
    /// Songs begun so far, so each time through gets a different lead instrument.
    plays: u32,
    /// Eighth notes into the verse.
    t: f32,
    /// Next note index and its start, for the lead and the counter line.
    cursor: [(usize, f32); 2],
    /// Last bar started.
    bar: i32,
    /// Bars of quiet before the next song.
    rest: f32,
}

/// One mood playing, mixed with any others: its own loudness and pace.
#[derive(Clone)]
pub struct Layer {
    pub mood: Mood,
    pub on: bool,
    /// 0 to 1.
    pub volume: f32,
    /// How fast it plays, 1 as written.
    pub pace: f32,
    clock: f32,
    beat: u32,
    program: Program,
}

/// The chords every generative mood shares (in D), so moods played together agree.
const PROGRESSION: [[i32; 4]; 4] = [
    [0, 4, 7, 11],
    [-3, 0, 4, 7],
    [5, 9, 12, 16],
    [7, 11, 14, 17],
];

pub struct Music {
    rate: f32,
    noise: Noise,
    voices: Vec<Voice>,
    /// The moods, each on or off: piano, cabin strings, warm hum, holiday bells, the
    /// holiday orchestra.
    pub layers: Vec<Layer>,
    /// Where the shared progression is.
    chord: usize,
    /// While the orchestra plays, its chord (in the generative moods' D frame), so the
    /// others follow it.
    song_chord: Option<[i32; 4]>,
    reverb: [Reverb; 2],
    saw: Table,
    soft: Table,
    hum: Table,
    odd: Table,
    reed: Table,
    /// How busy the fire is, 0 to 1, for livelier playing.
    pub energy: f32,
}

impl Music {
    pub fn new(rate: f32) -> Music {
        let layers = Mood::ALL[1..]
            .iter()
            .map(|&mood| Layer {
                mood,
                on: mood == Mood::Piano,
                volume: 0.8,
                pace: 1.0,
                clock: 0.0,
                beat: 0,
                program: Program {
                    rest: 1.0,
                    ..Program::default()
                },
            })
            .collect();
        Music {
            rate,
            noise: Noise(0x2545_F491_4F6C_DD1D),
            voices: Vec::new(),
            layers,
            chord: 0,
            song_chord: None,
            reverb: [Reverb::new(rate, 0), Reverb::new(rate, 23)],
            // Bright bowed strings and a round horn.
            saw: Table::new(|n| (1.0 / n as f32) * (-(n as f32) * 0.12).exp()),
            soft: Table::new(|n| match n {
                1 => 1.0,
                2 => 0.5,
                3 => 0.28,
                4 => 0.12,
                5 => 0.06,
                _ => 0.0,
            }),
            // Almost pure: a warm hum and a flute.
            hum: Table::new(|n| match n {
                1 => 1.0,
                2 => 0.22,
                3 => 0.06,
                _ => 0.0,
            }),
            // Odd harmonics: a clarinet's hollow woody tone.
            odd: Table::new(|n| {
                if n % 2 == 1 {
                    1.0 / (n as f32).powf(1.3)
                } else {
                    0.03
                }
            }),
            // A double reed: the oboe's bright, nasal middle.
            reed: Table::new(|n| match n {
                1 => 0.5,
                2 => 1.0,
                3 => 0.85,
                4 => 0.6,
                5 => 0.4,
                6 => 0.25,
                7 => 0.12,
                _ => 0.0,
            }),
            energy: 0.5,
        }
    }

    /// The one mood playing alone (or none, for quiet).
    pub fn set_mood(&mut self, mood: Mood) {
        for l in &mut self.layers {
            l.on = l.mood == mood;
        }
    }

    /// The first mood playing, or quiet.
    pub fn mood(&self) -> Mood {
        self.layers
            .iter()
            .find(|l| l.on)
            .map(|l| l.mood)
            .unwrap_or(Mood::Off)
    }

    /// Turns a mood on or off, alongside the others.
    pub fn toggle(&mut self, mood: Mood) {
        let rate = self.rate;
        if let Some(l) = self.layers.iter_mut().find(|l| l.mood == mood) {
            l.on = !l.on;
            l.program = Program {
                rest: 1.0,
                ..Program::default()
            };
        }
        // What it was playing fades away.
        for v in &mut self.voices {
            if self.layers.get(v.layer).is_some_and(|l| !l.on) {
                v.hold = v.hold.min(v.age);
                v.release = v.release.min((rate * 1.5) as u32);
            }
        }
    }

    /// Keeps the moods, loudness and pace of another (after the sample rate changes).
    pub fn keep_settings(&mut self, other: &Music) {
        for (a, b) in self.layers.iter_mut().zip(&other.layers) {
            a.on = b.on;
            a.volume = b.volume;
            a.pace = b.pace;
        }
    }

    /// One stereo sample.
    pub fn tick(&mut self, dt: f32) -> (f32, f32) {
        let orchestra = self.layers.iter().any(|l| l.on && l.mood == Mood::Symphony);
        if !orchestra {
            self.song_chord = None;
        }
        let mut lead_done = false;
        for i in 0..self.layers.len() {
            if !self.layers[i].on {
                continue;
            }
            match self.layers[i].mood {
                Mood::Symphony => self.orchestra(i, dt),
                Mood::Off => {}
                _ => {
                    // The first generative mood moves the shared progression along.
                    let leads = !lead_done;
                    lead_done = true;
                    self.generative(i, dt, leads);
                }
            }
        }
        let mut l = 0.0;
        let mut r = 0.0;
        for k in 0..self.voices.len() {
            let s = self.voice(k);
            let v = &self.voices[k];
            let gain = self.layers.get(v.layer).map(|l| l.volume).unwrap_or(1.0);
            l += s * (1.0 - v.pan) * gain;
            r += s * (1.0 + v.pan) * gain;
        }
        self.voices.retain(|v| v.age < v.hold + v.release);
        let wet_l = self.reverb[0].tick(l);
        let wet_r = self.reverb[1].tick(r);
        (l * 0.7 + wet_l * 0.55, r * 0.7 + wet_r * 0.55)
    }

    fn voice(&mut self, k: usize) -> f32 {
        let rate = self.rate;
        let Music {
            voices,
            noise,
            saw,
            soft,
            hum,
            odd,
            reed,
            ..
        } = self;
        let v = &mut voices[k];
        let t = v.age as f32 / rate;
        let let_go = if v.age > v.hold {
            1.0 - (v.age - v.hold) as f32 / v.release.max(1) as f32
        } else {
            1.0
        };
        let s = match v.kind {
            Timbre::Piano => {
                let env = (1.0 - (-t * 200.0).exp()) * (-t * 0.9).exp();
                let mut s = 0.0;
                for (k, ph) in v.phase.iter_mut().enumerate() {
                    let n = (k + 1) as f32;
                    *ph += v.freq * n * (1.0 + 0.0006 * n * n) / rate;
                    s += (*ph * TAU).sin() * (0.6 / n) * (-t * n * 0.8).exp();
                }
                s * env
            }
            Timbre::Bell | Timbre::Celesta | Timbre::Glock | Timbre::Chime => {
                let (ratios, decay, spread) = match v.kind {
                    Timbre::Celesta => ([1.0, 4.0, 2.0, 6.8], 1.6, 3.0),
                    Timbre::Glock => ([1.0, 2.76, 5.4, 8.93], 1.9, 2.5),
                    Timbre::Chime => ([1.0, 2.0, 3.0, 4.2], 0.45, 0.6),
                    _ => ([1.0, 2.76, 5.4, 8.93], 0.9, 1.0),
                };
                let env = (1.0 - (-t * 400.0).exp()) * (-t * decay).exp();
                let mut s = 0.0;
                for (k, ph) in v.phase.iter_mut().enumerate() {
                    *ph += v.freq * ratios[k] / rate;
                    s += (*ph * TAU).sin()
                        * (0.5 / (k as f32 + 1.0))
                        * (-t * (1.0 + k as f32 * spread)).exp();
                }
                s * env
            }
            Timbre::Sleigh => {
                // A shake of little bells: bright noise, shimmering, quickly gone.
                let x = noise.bi();
                let hp = x - v.phase[0];
                v.phase[0] = x;
                let shimmer = 0.6 + 0.4 * (t * TAU * 31.0).sin();
                hp * (-t * 14.0).exp() * shimmer * 0.5
            }
            Timbre::Pad
            | Timbre::Strings
            | Timbre::Horn
            | Timbre::Hum
            | Timbre::Flute
            | Timbre::Clarinet
            | Timbre::Oboe => {
                let (attack, table, voices_n, vib_depth, level) = match v.kind {
                    Timbre::Pad => (1.6, &*saw, 3, 0.0, 0.6),
                    Timbre::Strings => (0.14, &*saw, 3, 0.0035, 0.8),
                    Timbre::Horn => (0.08, &*soft, 1, 0.003, 0.8),
                    Timbre::Hum => (3.5, &*hum, 2, 0.0, 0.7),
                    Timbre::Flute => (0.06, &*hum, 1, 0.005, 0.85),
                    Timbre::Clarinet => (0.05, &*odd, 1, 0.002, 0.7),
                    _ => (0.04, &*reed, 1, 0.004, 0.6),
                };
                let mut env = (t / attack).min(1.0);
                // The hum breathes: slow swells, never quite the same twice.
                if v.kind == Timbre::Hum {
                    env *= 0.72
                        + 0.28 * (t * TAU * (0.05 + 0.03 * v.phase[2]) + v.phase[1] * 6.0).sin();
                }
                // Vibrato that comes in once the note settles.
                let vib = vib_depth * ((t - 0.25) / 0.4).clamp(0.0, 1.0);
                v.phase[3] += 5.3 / rate;
                let wob = 1.0 + vib * (v.phase[3] * TAU).sin();
                let mut s = 0.0;
                let spread = if v.kind == Timbre::Hum {
                    0.0012
                } else {
                    0.0025
                };
                for (k, ph) in v.phase.iter_mut().take(voices_n).enumerate() {
                    let det = 1.0 + (k as f32 - (voices_n as f32 - 1.0) * 0.5) * spread;
                    *ph += v.freq * det * wob / rate;
                    s += table.at(*ph);
                }
                let mut s = s / voices_n as f32 * env * level;
                // A breath of air at the start of a flute note.
                if v.kind == Timbre::Flute {
                    s += noise.bi() * 0.08 * (-t * 12.0).exp() + noise.bi() * 0.015 * env;
                }
                s
            }
            Timbre::Pluck | Timbre::Pizz | Timbre::Harp => {
                // Karplus-Strong: a noise burst through a filtered delay line.
                let n = v.string.len();
                let a = v.string[v.pos];
                let b = v.string[(v.pos + 1) % n];
                let y = (a + b) * 0.5 * v.damp;
                v.string[v.pos] = y;
                v.pos = (v.pos + 1) % n;
                a * 0.8
            }
        };
        v.age += 1;
        s * v.amp * 2.4 * let_go.max(0.0)
    }

    #[allow(clippy::too_many_arguments)]
    fn start(&mut self, layer: usize, freq: f32, amp: f32, kind: Timbre, pan: f32, hold: f32) {
        if self.voices.len() > 36 {
            return;
        }
        let rate = self.rate;
        let (release, damp) = match kind {
            Timbre::Pad => (2.5, 1.0),
            Timbre::Hum => (5.0, 1.0),
            Timbre::Strings => (0.35, 1.0),
            Timbre::Horn | Timbre::Flute | Timbre::Clarinet | Timbre::Oboe => (0.22, 1.0),
            Timbre::Pizz => (0.05, 0.985),
            Timbre::Harp => (0.4, 0.9985),
            Timbre::Pluck => (0.2, 0.997),
            _ => (0.2, 1.0),
        };
        let string = if matches!(kind, Timbre::Pluck | Timbre::Pizz | Timbre::Harp) {
            let n = (rate / freq).max(2.0) as usize;
            (0..n).map(|_| self.noise.bi() * 0.6).collect()
        } else {
            Vec::new()
        };
        let phase = [self.noise.next(), self.noise.next(), self.noise.next(), 0.0];
        self.voices.push(Voice {
            freq,
            amp,
            age: 0,
            hold: (hold * rate) as u32,
            release: (release * rate) as u32,
            phase,
            kind,
            pan,
            string,
            pos: 0,
            damp,
            layer,
        });
    }

    /// The slow generative moods, all in D on one shared progression (or following the
    /// orchestra's chords while it plays).
    fn generative(&mut self, i: usize, dt: f32, leads: bool) {
        let mood = self.layers[i].mood;
        let (bpm, timbre) = match mood {
            Mood::Piano => (72.0, Timbre::Piano),
            Mood::Cabin => (70.0, Timbre::Pluck),
            Mood::Drone => (36.0, Timbre::Hum),
            _ => (64.0, Timbre::Bell),
        };
        let layer = &mut self.layers[i];
        let beat_len = 60.0 / (bpm * layer.pace);
        layer.clock += dt;
        if layer.clock < beat_len {
            return;
        }
        layer.clock -= beat_len;
        layer.beat += 1;
        let beat = layer.beat;
        if leads && beat.is_multiple_of(8) {
            self.chord = (self.chord + 1) % PROGRESSION.len();
        }
        let chord = self.song_chord.unwrap_or(PROGRESSION[self.chord]);
        // Key of D, a little below middle.
        let root = 146.83;
        let note = |semi: i32| root * 2f32.powf(semi as f32 / 12.0);
        let busy = 0.35 + 0.35 * self.energy.min(1.0);
        let bells = mood == Mood::Holiday;
        let up = if bells { 12 } else { 0 };
        if timbre == Timbre::Hum {
            // The hum: an open voicing that swells in slowly and overlaps softly.
            if beat % 4 == 1 {
                let voicing = [chord[0] - 12, chord[0], chord[2], chord[1] + 12];
                for (k, &s) in voicing.iter().enumerate() {
                    self.start(i, note(s), 0.05, Timbre::Hum, -0.4 + 0.27 * k as f32, 6.0);
                }
            }
            return;
        }
        // The chord, softly, at the start of each bar.
        if beat % 4 == 1 {
            for (k, &s) in chord.iter().enumerate() {
                self.start(
                    i,
                    note(s - 12 * (k == 0) as i32 + up),
                    0.06,
                    timbre,
                    -0.3 + 0.2 * k as f32,
                    4.5,
                );
            }
        }
        // A melody note now and then, from the chord and the major pentatonic.
        if self.noise.next() < busy {
            let scale = [0, 2, 4, 7, 9, 12, 14, 16];
            let s = if self.noise.next() < 0.5 {
                chord[(self.noise.next() * 4.0) as usize % 4] + 12
            } else {
                scale[(self.noise.next() * scale.len() as f32) as usize % scale.len()] + 12
            };
            let pan = self.noise.bi() * 0.4;
            self.start(i, note(s + up), 0.09, timbre, pan, 4.5);
        }
    }

    /// The holiday orchestra, working through its carols.
    fn orchestra(&mut self, i: usize, dt: f32) {
        let pace = self.layers[i].pace;
        let p = &mut self.layers[i].program;
        let song = &SONGS[p.song % SONGS.len()];
        let eighths = dt * song.eighths_per_min / 60.0 * pace;
        if p.rest > 0.0 {
            p.rest -= eighths / song.bar as f32;
            if p.rest <= 0.0 {
                p.t = 0.0;
                p.cursor = [(0, 0.0); 2];
                p.bar = -1;
                p.plays += 1;
            }
            return;
        }
        p.t += eighths;
        let t = p.t;
        let pick = (p.verse as u32 + p.plays * 2) as usize % song.leads.len();
        let secs_per_eighth = 60.0 / (song.eighths_per_min * pace);
        let key = song.key as i32;
        let midi = |semi: i8| 261.63 * 2f32.powf((semi as i32 + key) as f32 / 12.0);
        let mut starts: Vec<(f32, f32, Timbre, f32, f32)> = Vec::new();
        let mut new_chord = None;
        // The bar's chord.
        let bar = (t / song.bar as f32) as i32;
        let beat_in_bar = t - bar as f32 * song.bar as f32;
        if bar != p.bar && (bar as usize) < song.chords.len() {
            p.bar = bar;
            let ch = song.chords[bar as usize];
            // For the other moods: the chord in their D frame.
            let d = |s: i8| s as i32 + key + 10;
            new_chord = Some([d(ch[0]) + 12, d(ch[1]), d(ch[2]), d(ch[3])]);
            let bar_secs = song.bar as f32 * secs_per_eighth;
            match song.accomp {
                Accomp::Sustain => {
                    starts.push((midi(ch[0] - 12), 0.07, Timbre::Strings, -0.2, bar_secs));
                    for (k, &s) in ch[1..].iter().enumerate() {
                        starts.push((
                            midi(s - 12),
                            0.045,
                            Timbre::Pad,
                            -0.4 + 0.4 * k as f32,
                            bar_secs,
                        ));
                    }
                }
                Accomp::Bells => {
                    starts.push((midi(ch[0]), 0.07, Timbre::Strings, -0.2, bar_secs));
                    starts.push((midi(ch[0] + 12), 0.05, Timbre::Chime, 0.3, 3.0));
                    for (k, &s) in ch[1..].iter().enumerate() {
                        starts.push((midi(s), 0.03, Timbre::Bell, -0.5 + 0.5 * k as f32, 2.0));
                    }
                }
                Accomp::Pizz => {}
            }
        }
        // Beats inside the bar: harp, plucked strings, sleigh bells.
        let step = if song.bar == 6 { 3.0 } else { 2.0 };
        let beat_now = (beat_in_bar / step).floor();
        let beat_before = ((beat_in_bar - eighths) / step).floor();
        if beat_now != beat_before && (bar as usize) < song.chords.len() {
            let ch = song.chords[bar as usize];
            let k = beat_now as usize;
            match song.accomp {
                Accomp::Sustain => {
                    // A harp rolling up the chord.
                    let s = ch[1 + k % 3];
                    starts.push((midi(s), 0.05, Timbre::Harp, 0.3, 1.0));
                }
                Accomp::Pizz => {
                    starts.push((440.0, 0.035, Timbre::Sleigh, 0.45, 0.2));
                    if k.is_multiple_of(2) {
                        starts.push((midi(ch[0]), 0.09, Timbre::Pizz, -0.2, 0.3));
                    } else {
                        for (j, &s) in ch[1..].iter().enumerate() {
                            starts.push((
                                midi(s - 12),
                                0.035,
                                Timbre::Pizz,
                                -0.3 + 0.3 * j as f32,
                                0.3,
                            ));
                        }
                    }
                }
                Accomp::Bells => {
                    if k == 0 {
                        starts.push((440.0, 0.025, Timbre::Sleigh, -0.45, 0.2));
                    }
                }
            }
        }
        // The lines.
        for line in 0..2 {
            let notes = if line == 0 { song.lead } else { song.counter };
            let (mut idx, mut at) = p.cursor[line];
            while idx < notes.len() && at <= t {
                let (semi, len) = notes[idx];
                if semi != R {
                    let (timbre, amp, octave) = if line == 0 {
                        let tb = song.leads[pick];
                        let up = match tb {
                            Timbre::Celesta | Timbre::Glock | Timbre::Flute => 12,
                            _ => 0,
                        };
                        let amp = match tb {
                            Timbre::Celesta | Timbre::Glock => 0.1,
                            Timbre::Oboe | Timbre::Clarinet => 0.07,
                            _ => 0.085,
                        };
                        (tb, amp, up)
                    } else {
                        (song.counter_timbre, 0.05, 0)
                    };
                    let hold = len as f32 * secs_per_eighth * 0.92;
                    starts.push((
                        midi(semi + octave),
                        amp,
                        timbre,
                        if line == 0 { 0.05 } else { -0.35 },
                        hold,
                    ));
                }
                at += len as f32;
                idx += 1;
            }
            p.cursor[line] = (idx, at);
        }
        let done =
            p.cursor[0].0 >= song.lead.len() && t >= song.chords.len() as f32 * song.bar as f32;
        if done {
            p.verse += 1;
            p.t = 0.0;
            p.cursor = [(0, 0.0); 2];
            p.bar = -1;
            if p.verse >= 2 {
                p.verse = 0;
                p.song = (p.song + 1) % SONGS.len();
                p.rest = 2.0;
            }
        }
        if new_chord.is_some() {
            self.song_chord = new_chord;
        }
        for (f, a, tb, pan, hold) in starts {
            self.start(i, f, a, tb, pan, hold);
        }
    }
}
