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
    leads: [Timbre; 2],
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
        leads: [Timbre::Strings, Timbre::Horn],
        counter_timbre: Timbre::Celesta,
        accomp: Accomp::Sustain,
        key: 0,
    },
    Song {
        eighths_per_min: 210.0,
        bar: 8,
        lead: DECK_LEAD,
        counter: DECK_COUNTER,
        chords: DECK_CHORDS,
        leads: [Timbre::Celesta, Timbre::Strings],
        counter_timbre: Timbre::Horn,
        accomp: Accomp::Pizz,
        key: 2,
    },
    Song {
        eighths_per_min: 200.0,
        bar: 6,
        lead: BELL_LEAD,
        counter: BELL_COUNTER,
        chords: BELL_CHORDS,
        leads: [Timbre::Celesta, Timbre::Pizz],
        counter_timbre: Timbre::Strings,
        accomp: Accomp::Bells,
        key: 0,
    },
];

/// Where the orchestra is in its program.
#[derive(Default)]
struct Program {
    song: usize,
    verse: u8,
    /// Eighth notes into the verse.
    t: f32,
    /// Next note index and its start, for the lead and the counter line.
    cursor: [(usize, f32); 2],
    /// Last bar started.
    bar: i32,
    /// Bars of quiet before the next song.
    rest: f32,
}

pub struct Music {
    rate: f32,
    noise: Noise,
    voices: Vec<Voice>,
    pub mood: Mood,
    /// How fast it plays, 1 as written.
    pub pace: f32,
    clock: f32,
    beat: u32,
    chord: usize,
    program: Program,
    reverb: [Reverb; 2],
    saw: Table,
    soft: Table,
    /// How busy the fire is, 0 to 1, for livelier playing.
    pub energy: f32,
}

impl Music {
    pub fn new(rate: f32) -> Music {
        Music {
            rate,
            noise: Noise(0x2545_F491_4F6C_DD1D),
            voices: Vec::new(),
            mood: Mood::Piano,
            pace: 1.0,
            clock: 0.0,
            beat: 0,
            chord: 0,
            program: Program::default(),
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
            energy: 0.5,
        }
    }

    pub fn set_mood(&mut self, mood: Mood) {
        if mood != self.mood {
            self.mood = mood;
            self.program = Program {
                rest: 1.0,
                ..Program::default()
            };
            for v in &mut self.voices {
                v.hold = v.hold.min(v.age);
                v.release = v.release.min((self.rate * 1.5) as u32);
            }
        }
    }

    /// One stereo sample.
    pub fn tick(&mut self, dt: f32) -> (f32, f32) {
        match self.mood {
            Mood::Off => {}
            Mood::Symphony => self.orchestra(dt),
            _ => self.generative(dt),
        }
        let mut l = 0.0;
        let mut r = 0.0;
        for k in 0..self.voices.len() {
            let s = self.voice(k);
            let v = &self.voices[k];
            l += s * (1.0 - v.pan);
            r += s * (1.0 + v.pan);
        }
        self.voices.retain(|v| v.age < v.hold + v.release);
        let wet_l = self.reverb[0].tick(l);
        let wet_r = self.reverb[1].tick(r);
        (l * 0.7 + wet_l * 0.55, r * 0.7 + wet_r * 0.55)
    }

    fn voice(&mut self, k: usize) -> f32 {
        let rate = self.rate;
        let v = &mut self.voices[k];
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
            Timbre::Bell | Timbre::Celesta => {
                let celesta = v.kind == Timbre::Celesta;
                let env = (1.0 - (-t * 400.0).exp()) * (-t * if celesta { 1.6 } else { 0.9 }).exp();
                let ratios = if celesta {
                    [1.0, 4.0, 2.0, 6.8]
                } else {
                    [1.0, 2.76, 5.4, 8.93]
                };
                let mut s = 0.0;
                for (k, ph) in v.phase.iter_mut().enumerate() {
                    *ph += v.freq * ratios[k] / rate;
                    s += (*ph * TAU).sin()
                        * (0.5 / (k as f32 + 1.0))
                        * (-t * (1.0 + k as f32 * if celesta { 3.0 } else { 1.0 })).exp();
                }
                s * env
            }
            Timbre::Pad | Timbre::Strings | Timbre::Horn => {
                let (attack, table) = match v.kind {
                    Timbre::Pad => (1.6, &self.saw),
                    Timbre::Strings => (0.14, &self.saw),
                    _ => (0.08, &self.soft),
                };
                let env = (t / attack).min(1.0);
                // Vibrato that comes in once the note settles.
                let vib = if v.kind == Timbre::Pad {
                    0.0
                } else {
                    0.0035 * ((t - 0.25) / 0.4).clamp(0.0, 1.0)
                };
                v.phase[3] += 5.3 / rate;
                let wob = 1.0 + vib * (v.phase[3] * TAU).sin();
                let mut s = 0.0;
                let n = if v.kind == Timbre::Horn { 1 } else { 3 };
                for (k, ph) in v.phase.iter_mut().take(n).enumerate() {
                    let det = 1.0 + (k as f32 - 1.0) * 0.0025;
                    *ph += v.freq * det * wob / rate;
                    s += table.at(*ph);
                }
                s / n as f32 * env * if v.kind == Timbre::Pad { 0.6 } else { 0.8 }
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

    fn start(&mut self, freq: f32, amp: f32, kind: Timbre, pan: f32, hold: f32) {
        if self.voices.len() > 30 {
            return;
        }
        let rate = self.rate;
        let (release, damp) = match kind {
            Timbre::Pad => (2.5, 1.0),
            Timbre::Strings => (0.35, 1.0),
            Timbre::Horn => (0.25, 1.0),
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
        });
    }

    /// The slow generative moods.
    fn generative(&mut self, dt: f32) {
        let (bpm, timbre, chords): (f32, Timbre, &[[i32; 4]]) = match self.mood {
            Mood::Piano => (
                72.0,
                Timbre::Piano,
                &[
                    [0, 4, 7, 11],
                    [-3, 0, 4, 7],
                    [5, 9, 12, 16],
                    [7, 11, 14, 17],
                ],
            ),
            Mood::Cabin => (
                70.0,
                Timbre::Pluck,
                &[
                    [0, 4, 7, 12],
                    [5, 9, 12, 17],
                    [0, 4, 7, 12],
                    [7, 11, 14, 19],
                ],
            ),
            Mood::Drone => (
                40.0,
                Timbre::Pad,
                &[
                    [0, 7, 12, 16],
                    [-2, 5, 10, 14],
                    [-4, 3, 8, 12],
                    [-2, 5, 10, 14],
                ],
            ),
            _ => (
                64.0,
                Timbre::Bell,
                &[
                    [7, 11, 14, 19],
                    [4, 7, 11, 16],
                    [9, 12, 16, 19],
                    [2, 6, 9, 14],
                ],
            ),
        };
        let beat_len = 60.0 / (bpm * self.pace);
        self.clock += dt;
        if self.clock < beat_len {
            return;
        }
        self.clock -= beat_len;
        self.beat += 1;
        if self.beat.is_multiple_of(8) {
            self.chord = (self.chord + 1) % chords.len();
        }
        let chord = chords[self.chord];
        // Key of D, a little below middle.
        let root = 146.83;
        let note = |semi: i32| root * 2f32.powf(semi as f32 / 12.0);
        let busy = 0.35 + 0.35 * self.energy.min(1.0);
        let pad = timbre == Timbre::Pad;
        // The chord, softly, at the start of each bar.
        if self.beat % 4 == 1 {
            let hold = if pad { 12.0 } else { 4.5 };
            for (k, &s) in chord.iter().enumerate() {
                let amp = if pad { 0.08 } else { 0.06 };
                self.start(
                    note(s - 12 * (k == 0) as i32),
                    amp,
                    timbre,
                    -0.3 + 0.2 * k as f32,
                    hold,
                );
            }
        }
        // A melody note now and then, from the chord and the major pentatonic.
        if !pad && self.noise.next() < busy {
            let scale = [0, 2, 4, 7, 9, 12, 14, 16];
            let s = if self.noise.next() < 0.5 {
                chord[(self.noise.next() * 4.0) as usize % 4] + 12
            } else {
                scale[(self.noise.next() * scale.len() as f32) as usize % scale.len()] + 12
            };
            let pan = self.noise.bi() * 0.4;
            self.start(note(s), 0.09, timbre, pan, 4.5);
        }
    }

    /// The holiday orchestra, working through its carols.
    fn orchestra(&mut self, dt: f32) {
        let p = &mut self.program;
        let song = &SONGS[p.song % SONGS.len()];
        let eighths = dt * song.eighths_per_min / 60.0 * self.pace;
        if p.rest > 0.0 {
            p.rest -= eighths / song.bar as f32;
            if p.rest <= 0.0 {
                p.t = 0.0;
                p.cursor = [(0, 0.0); 2];
                p.bar = -1;
            }
            return;
        }
        p.t += eighths;
        let t = p.t;
        let verse = p.verse;
        let secs_per_eighth = 60.0 / (song.eighths_per_min * self.pace);
        let midi = |semi: i8| 261.63 * 2f32.powf((semi as i32 + song.key as i32) as f32 / 12.0);
        let mut starts: Vec<(f32, f32, Timbre, f32, f32)> = Vec::new();
        // The bar's chord.
        let bar = (t / song.bar as f32) as i32;
        let beat_in_bar = t - bar as f32 * song.bar as f32;
        if bar != p.bar && (bar as usize) < song.chords.len() {
            p.bar = bar;
            let ch = song.chords[bar as usize];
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
                    for (k, &s) in ch[1..].iter().enumerate() {
                        starts.push((midi(s), 0.03, Timbre::Bell, -0.5 + 0.5 * k as f32, 2.0));
                    }
                }
                Accomp::Pizz => {}
            }
        }
        // Beats inside the bar: harp or plucked strings.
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
                Accomp::Bells => {}
            }
        }
        // The lines.
        for line in 0..2 {
            let notes = if line == 0 { song.lead } else { song.counter };
            let (mut i, mut at) = p.cursor[line];
            while i < notes.len() && at <= t {
                let (semi, len) = notes[i];
                if semi != R {
                    let (timbre, amp, octave) = if line == 0 {
                        let tb = song.leads[(verse % 2) as usize];
                        let up = if tb == Timbre::Celesta { 12 } else { 0 };
                        (tb, if tb == Timbre::Celesta { 0.1 } else { 0.085 }, up)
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
                    // Celesta doubles the horn's tune softly an octave up.
                    if timbre == Timbre::Horn {
                        starts.push((midi(semi + 12), 0.03, Timbre::Celesta, 0.3, hold));
                    }
                }
                at += len as f32;
                i += 1;
            }
            p.cursor[line] = (i, at);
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
        for (f, a, tb, pan, hold) in starts {
            self.start(f, a, tb, pan, hold);
        }
    }
}
