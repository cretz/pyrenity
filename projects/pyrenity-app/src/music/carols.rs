//! The carols the holiday orchestra plays: public domain melodies, written in C (the
//! song's key moves them), each note in semitones from middle C and a length in ticks.

use super::{Accomp, Note, R, Song, Timbre};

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

const DM: [i8; 4] = [-22, 2, 5, 9];
const EM: [i8; 4] = [-20, 4, 7, 11];
const AM: [i8; 4] = [-15, 0, 4, 9];
const E: [i8; 4] = [-20, 4, 8, 11];
const E7: [i8; 4] = [-20, 2, 8, 11];
const D7: [i8; 4] = [-22, 0, 6, 9];
const B7: [i8; 4] = [-13, 3, 6, 9];

// Jingle Bells (Pierpont, 1857), in 4/4: the verse, then the chorus.
#[rustfmt::skip]
const JINGLE_LEAD: &[Note] = &[
    (-5, 2), (4, 2), (2, 2), (0, 2),
    (-5, 6), (-5, 1), (-5, 1),
    (-5, 2), (4, 2), (2, 2), (0, 2),
    (-3, 8),
    (-3, 2), (5, 2), (4, 2), (2, 2),
    (-1, 8),
    (7, 2), (7, 2), (5, 2), (2, 2),
    (4, 8),
    (-5, 2), (4, 2), (2, 2), (0, 2),
    (-5, 8),
    (-5, 2), (4, 2), (2, 2), (0, 2),
    (-3, 6), (-3, 2),
    (-3, 2), (5, 2), (4, 2), (2, 2),
    (7, 2), (7, 2), (7, 2), (7, 2),
    (9, 2), (7, 2), (5, 2), (2, 2),
    (0, 8),
    (4, 2), (4, 2), (4, 4),
    (4, 2), (4, 2), (4, 4),
    (4, 2), (7, 2), (0, 3), (2, 1),
    (4, 8),
    (5, 2), (5, 2), (5, 3), (5, 1),
    (5, 2), (4, 2), (4, 2), (4, 1), (4, 1),
    (4, 2), (2, 2), (2, 2), (4, 2),
    (2, 4), (7, 4),
    (4, 2), (4, 2), (4, 4),
    (4, 2), (4, 2), (4, 4),
    (4, 2), (7, 2), (0, 3), (2, 1),
    (4, 8),
    (5, 2), (5, 2), (5, 3), (5, 1),
    (5, 2), (4, 2), (4, 2), (4, 1), (4, 1),
    (7, 2), (7, 2), (5, 2), (2, 2),
    (0, 8),
];
#[rustfmt::skip]
const JINGLE_COUNTER: &[Note] = &[
    (R, 128),
    (12, 8), (16, 8), (19, 8), (16, 8), (17, 8), (16, 8), (18, 8), (17, 8),
    (12, 8), (16, 8), (19, 8), (16, 8), (17, 8), (16, 8), (14, 8), (12, 8),
];
const JINGLE_CHORDS: &[[i8; 4]] = &[
    C, C, C, F, DM, G, G7, C, C, C, C, F, DM, G, G7, C, C, C, C, C, F, C, D7, G7, C, C, C, C, F, C,
    G7, C,
];

// What Child Is This (Greensleeves, English traditional), in 6/8, counted in sixteenths.
#[rustfmt::skip]
const SLEEVES_LEAD: &[Note] = &[
    (R, 10), (9, 2),
    (12, 4), (14, 2), (16, 3), (17, 1), (16, 2),
    (14, 4), (11, 2), (7, 3), (9, 1), (11, 2),
    (12, 4), (9, 2), (9, 3), (8, 1), (9, 2),
    (11, 4), (8, 2), (4, 4), (9, 2),
    (12, 4), (14, 2), (16, 3), (17, 1), (16, 2),
    (14, 4), (11, 2), (7, 3), (9, 1), (11, 2),
    (12, 3), (11, 1), (9, 2), (8, 3), (6, 1), (8, 2),
    (9, 12),
    (19, 6), (19, 3), (18, 1), (16, 2),
    (14, 4), (11, 2), (7, 3), (9, 1), (11, 2),
    (12, 4), (9, 2), (9, 3), (8, 1), (9, 2),
    (11, 4), (8, 2), (4, 6),
    (19, 6), (19, 3), (18, 1), (16, 2),
    (14, 4), (11, 2), (7, 3), (9, 1), (11, 2),
    (12, 3), (11, 1), (9, 2), (8, 3), (6, 1), (8, 2),
    (9, 12),
];
const SLEEVES_CHORDS: &[[i8; 4]] = &[AM, AM, G, F, E, AM, G, E, AM, C, G, F, E, C, G, E, AM];

// The First Noel (English traditional), in 3/4: the verse twice, then the refrain.
#[rustfmt::skip]
const NOEL_LEAD: &[Note] = &[
    (R, 4), (4, 1), (2, 1),
    (0, 3), (2, 1), (4, 1), (5, 1),
    (7, 4), (9, 1), (11, 1),
    (12, 2), (11, 2), (9, 2),
    (7, 4), (9, 1), (11, 1),
    (12, 2), (11, 2), (9, 2),
    (7, 2), (9, 2), (11, 2),
    (12, 2), (7, 2), (5, 2),
    (4, 4), (4, 1), (2, 1),
    (0, 3), (2, 1), (4, 1), (5, 1),
    (7, 4), (9, 1), (11, 1),
    (12, 2), (11, 2), (9, 2),
    (7, 4), (9, 1), (11, 1),
    (12, 2), (11, 2), (9, 2),
    (7, 2), (9, 2), (11, 2),
    (12, 2), (7, 2), (5, 2),
    (4, 4), (4, 1), (2, 1),
    (0, 3), (2, 1), (4, 1), (5, 1),
    (7, 4), (12, 1), (11, 1),
    (9, 4), (9, 2),
    (7, 4), (9, 1), (11, 1),
    (12, 2), (11, 2), (9, 2),
    (7, 2), (9, 2), (11, 2),
    (12, 2), (7, 2), (5, 2),
    (4, 6),
];
#[rustfmt::skip]
const NOEL_COUNTER: &[Note] = &[
    (R, 102),
    (16, 6), (14, 6), (12, 6), (16, 6), (16, 6), (14, 6), (17, 6), (16, 6),
];
const NOEL_CHORDS: &[[i8; 4]] = &[
    C, C, G, F, C, AM, G, F, C, C, G, F, C, AM, G, F, C, C, G, F, C, AM, G, F, C,
];

// Joy to the World (after Handel, arranged by Mason, 1839), in 2/4, counted in sixteenths.
#[rustfmt::skip]
const JOY_LEAD: &[Note] = &[
    (12, 4), (11, 3), (9, 1),
    (7, 6), (5, 2),
    (4, 4), (2, 4),
    (0, 6), (7, 2),
    (9, 6), (9, 2),
    (11, 6), (11, 2),
    (12, 6), (12, 2),
    (12, 2), (11, 2), (9, 2), (7, 2),
    (7, 3), (5, 1), (4, 4),
    (4, 2), (4, 2), (4, 2), (4, 1), (5, 1),
    (7, 6), (5, 1), (4, 1),
    (2, 2), (2, 2), (2, 2), (2, 1), (4, 1),
    (5, 6), (4, 1), (2, 1),
    (0, 2), (12, 4), (9, 2),
    (7, 3), (5, 1), (4, 2), (5, 2),
    (4, 4), (2, 4),
    (0, 8),
];
#[rustfmt::skip]
const JOY_COUNTER: &[Note] = &[
    (R, 72),
    (16, 8), (19, 8), (17, 8), (14, 8), (17, 8), (16, 8), (14, 8), (12, 8),
];
const JOY_CHORDS: &[[i8; 4]] = &[C, C, G7, C, F, G, C, C, C, C, C, G7, G7, F, C, G7, C];

// Auld Lang Syne (Scottish traditional), in 4/4: the verse, then the chorus.
#[rustfmt::skip]
const AULD_LEAD: &[Note] = &[
    (R, 6), (-5, 2),
    (0, 3), (0, 1), (0, 2), (4, 2),
    (2, 3), (0, 1), (2, 2), (4, 2),
    (0, 3), (0, 1), (4, 2), (7, 2),
    (9, 6), (9, 2),
    (7, 3), (4, 1), (4, 2), (0, 2),
    (2, 3), (0, 1), (2, 2), (4, 2),
    (0, 3), (-3, 1), (-3, 2), (-5, 2),
    (0, 6), (9, 2),
    (7, 3), (4, 1), (4, 2), (0, 2),
    (2, 3), (0, 1), (2, 2), (4, 2),
    (0, 3), (0, 1), (4, 2), (7, 2),
    (9, 6), (9, 2),
    (7, 3), (4, 1), (4, 2), (0, 2),
    (2, 3), (0, 1), (2, 2), (4, 2),
    (0, 3), (-3, 1), (-3, 2), (-5, 2),
    (0, 8),
];
#[rustfmt::skip]
const AULD_COUNTER: &[Note] = &[
    (R, 72),
    (12, 8), (11, 8), (16, 8), (17, 8), (16, 8), (14, 8), (12, 8), (12, 8),
];
const AULD_CHORDS: &[[i8; 4]] = &[C, C, G, C, F, C, G, F, C, C, G, C, F, C, G, F, C];

// We Wish You a Merry Christmas (English traditional), in 3/4.
#[rustfmt::skip]
const WISH_LEAD: &[Note] = &[
    (R, 4), (7, 2),
    (12, 2), (12, 1), (14, 1), (12, 1), (11, 1),
    (9, 2), (9, 2), (9, 2),
    (14, 2), (14, 1), (16, 1), (14, 1), (12, 1),
    (11, 2), (7, 2), (7, 2),
    (16, 2), (16, 1), (17, 1), (16, 1), (14, 1),
    (12, 2), (9, 2), (7, 1), (7, 1),
    (9, 2), (14, 2), (11, 2),
    (12, 4), (7, 2),
    (12, 2), (12, 2), (12, 2),
    (11, 4), (11, 2),
    (12, 2), (11, 2), (9, 2),
    (7, 4), (14, 2),
    (16, 2), (14, 2), (12, 2),
    (12, 2), (9, 2), (7, 1), (7, 1),
    (9, 2), (14, 2), (11, 2),
    (12, 6),
];
#[rustfmt::skip]
const WISH_COUNTER: &[Note] = &[
    (R, 54),
    (16, 6), (14, 6), (18, 6), (19, 6), (19, 6), (16, 6), (17, 6), (16, 6),
];
const WISH_CHORDS: &[[i8; 4]] = &[C, C, F, D7, G, E7, AM, G7, C, C, G, D7, G, C, AM, G7, C];

// Good King Wenceslas (the spring carol Tempus adest floridum, 1582), in 4/4.
#[rustfmt::skip]
const KING_LEAD: &[Note] = &[
    (12, 2), (12, 2), (12, 2), (14, 2),
    (12, 2), (12, 2), (7, 4),
    (9, 2), (7, 2), (9, 2), (11, 2),
    (12, 4), (12, 4),
    (12, 2), (12, 2), (12, 2), (14, 2),
    (12, 2), (12, 2), (7, 4),
    (9, 2), (7, 2), (9, 2), (11, 2),
    (12, 4), (12, 4),
    (19, 2), (17, 2), (16, 2), (14, 2),
    (16, 2), (14, 2), (12, 4),
    (9, 2), (7, 2), (9, 2), (11, 2),
    (12, 4), (12, 4),
    (7, 2), (7, 2), (9, 2), (11, 2),
    (12, 2), (12, 2), (14, 4),
    (19, 2), (17, 2), (16, 2), (14, 2),
    (12, 4), (17, 4),
    (12, 8),
];
#[rustfmt::skip]
const KING_COUNTER: &[Note] = &[
    (R, 64),
    (11, 8), (7, 8), (14, 8), (16, 8), (16, 8), (11, 8), (11, 8), (9, 8), (16, 8),
];
const KING_CHORDS: &[[i8; 4]] = &[C, C, G, C, C, C, G, C, G7, C, G, C, C, G, G7, F, C];

// Angels We Have Heard on High (French traditional), in 4/4: the verse, then the
// Gloria twice.
#[rustfmt::skip]
const ANGELS_LEAD: &[Note] = &[
    (4, 2), (4, 2), (4, 2), (7, 2),
    (7, 3), (5, 1), (4, 4),
    (4, 2), (2, 2), (4, 2), (7, 2),
    (4, 3), (2, 1), (0, 4),
    (4, 2), (4, 2), (4, 2), (7, 2),
    (7, 3), (5, 1), (4, 4),
    (4, 2), (2, 2), (4, 2), (7, 2),
    (4, 3), (2, 1), (0, 4),
    (7, 4), (9, 1), (7, 1), (5, 1), (4, 1),
    (5, 4), (7, 1), (5, 1), (4, 1), (2, 1),
    (4, 4), (5, 1), (4, 1), (2, 1), (0, 1),
    (2, 3), (-5, 1), (-5, 4),
    (0, 2), (2, 2), (4, 2), (5, 2),
    (4, 4), (2, 4),
    (0, 8),
    (7, 4), (9, 1), (7, 1), (5, 1), (4, 1),
    (5, 4), (7, 1), (5, 1), (4, 1), (2, 1),
    (4, 4), (5, 1), (4, 1), (2, 1), (0, 1),
    (2, 3), (-5, 1), (-5, 4),
    (0, 2), (2, 2), (4, 2), (5, 2),
    (4, 4), (2, 4),
    (0, 8),
];
#[rustfmt::skip]
const ANGELS_COUNTER: &[Note] = &[
    (R, 120),
    (16, 8), (17, 8), (16, 8), (14, 8), (12, 8), (14, 8), (12, 8),
];
const ANGELS_CHORDS: &[[i8; 4]] = &[
    C, C, EM, C, C, C, EM, C, C, G7, AM, G, F, G, C, C, G7, AM, G, F, G, C,
];

// Dance of the Sugar Plum Fairy (Tchaikovsky's Nutcracker, 1892), in 2/4: the celesta's
// tune over plucked strings.
#[rustfmt::skip]
const PLUM_LEAD: &[Note] = &[
    (11, 1), (7, 1), (11, 1), (10, 1),
    (6, 1), (10, 1), (9, 1), (8, 1),
    (7, 1), (6, 1), (5, 1), (6, 1),
    (4, 2), (R, 2),
    (11, 1), (7, 1), (11, 1), (10, 1),
    (6, 1), (10, 1), (9, 1), (8, 1),
    (7, 1), (6, 1), (5, 1), (6, 1),
    (4, 2), (R, 2),
    (16, 1), (12, 1), (16, 1), (15, 1),
    (11, 1), (15, 1), (14, 1), (13, 1),
    (12, 1), (11, 1), (10, 1), (11, 1),
    (9, 2), (R, 2),
    (11, 1), (7, 1), (11, 1), (10, 1),
    (6, 1), (10, 1), (9, 1), (8, 1),
    (7, 1), (6, 1), (4, 1), (3, 1),
    (4, 4),
];
const PLUM_CHORDS: &[[i8; 4]] = &[
    EM, B7, EM, EM, EM, B7, EM, EM, AM, E7, AM, AM, EM, B7, B7, EM,
];

// Jesu, Joy of Man's Desiring (Bach, 1723), in 9/8: the flowing line of triplets.
#[rustfmt::skip]
const JESU_LEAD: &[Note] = &[
    (7, 1), (9, 1), (11, 1), (14, 1), (12, 1), (12, 1), (16, 1), (14, 1), (14, 1),
    (19, 1), (18, 1), (19, 1), (14, 1), (11, 1), (7, 1), (9, 1), (11, 1), (12, 1),
    (14, 1), (16, 1), (14, 1), (12, 1), (11, 1), (9, 1), (11, 1), (7, 1), (6, 1),
    (7, 1), (9, 1), (2, 1), (6, 1), (9, 1), (12, 1), (11, 1), (9, 1), (11, 1),
    (7, 1), (9, 1), (11, 1), (14, 1), (12, 1), (12, 1), (16, 1), (14, 1), (14, 1),
    (19, 1), (18, 1), (19, 1), (14, 1), (11, 1), (7, 1), (9, 1), (11, 1), (12, 1),
    (16, 1), (14, 1), (12, 1), (11, 1), (9, 1), (7, 1), (14, 1), (7, 1), (6, 1),
    (7, 9),
];
#[rustfmt::skip]
const JESU_COUNTER: &[Note] = &[
    (R, 36),
    (2, 9), (4, 9), (6, 9), (2, 9),
];
const JESU_CHORDS: &[[i8; 4]] = &[G, EM, D, D7, G, EM, D7, G];

/// The program, mixing slow carols with quick ones.
pub(super) const SONGS: [Song; 13] = [
    Song {
        ticks_per_min: 132.0,
        bar: 6,
        beat: 3,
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
        ticks_per_min: 380.0,
        bar: 8,
        beat: 2,
        lead: JINGLE_LEAD,
        counter: JINGLE_COUNTER,
        chords: JINGLE_CHORDS,
        leads: [Timbre::Glock, Timbre::Clarinet, Timbre::Flute, Timbre::Oboe],
        counter_timbre: Timbre::Strings,
        accomp: Accomp::Pizz,
        key: 7,
    },
    Song {
        ticks_per_min: 324.0,
        bar: 12,
        beat: 6,
        lead: SLEEVES_LEAD,
        counter: &[],
        chords: SLEEVES_CHORDS,
        leads: [
            Timbre::Flute,
            Timbre::Oboe,
            Timbre::Strings,
            Timbre::Clarinet,
        ],
        counter_timbre: Timbre::Celesta,
        accomp: Accomp::Sustain,
        key: 0,
    },
    Song {
        ticks_per_min: 210.0,
        bar: 8,
        beat: 2,
        lead: DECK_LEAD,
        counter: DECK_COUNTER,
        chords: DECK_CHORDS,
        leads: [Timbre::Glock, Timbre::Oboe, Timbre::Strings, Timbre::Flute],
        counter_timbre: Timbre::Clarinet,
        accomp: Accomp::Pizz,
        key: 2,
    },
    Song {
        ticks_per_min: 150.0,
        bar: 4,
        beat: 2,
        lead: PLUM_LEAD,
        counter: &[],
        chords: PLUM_CHORDS,
        leads: [
            Timbre::Celesta,
            Timbre::Celesta,
            Timbre::Glock,
            Timbre::Celesta,
        ],
        counter_timbre: Timbre::Clarinet,
        accomp: Accomp::Plucked,
        key: 0,
    },
    Song {
        ticks_per_min: 190.0,
        bar: 6,
        beat: 2,
        lead: NOEL_LEAD,
        counter: NOEL_COUNTER,
        chords: NOEL_CHORDS,
        leads: [
            Timbre::Strings,
            Timbre::Flute,
            Timbre::Horn,
            Timbre::Clarinet,
        ],
        counter_timbre: Timbre::Celesta,
        accomp: Accomp::Sustain,
        key: 2,
    },
    Song {
        ticks_per_min: 400.0,
        bar: 8,
        beat: 4,
        lead: JOY_LEAD,
        counter: JOY_COUNTER,
        chords: JOY_CHORDS,
        leads: [Timbre::Horn, Timbre::Strings, Timbre::Flute, Timbre::Glock],
        counter_timbre: Timbre::Strings,
        accomp: Accomp::Bells,
        key: 2,
    },
    Song {
        ticks_per_min: 200.0,
        bar: 6,
        beat: 3,
        lead: BELL_LEAD,
        counter: BELL_COUNTER,
        chords: BELL_CHORDS,
        leads: [Timbre::Celesta, Timbre::Pizz, Timbre::Glock, Timbre::Flute],
        counter_timbre: Timbre::Strings,
        accomp: Accomp::Bells,
        key: 2,
    },
    Song {
        ticks_per_min: 160.0,
        bar: 8,
        beat: 2,
        lead: AULD_LEAD,
        counter: AULD_COUNTER,
        chords: AULD_CHORDS,
        leads: [
            Timbre::Strings,
            Timbre::Clarinet,
            Timbre::Horn,
            Timbre::Flute,
        ],
        counter_timbre: Timbre::Celesta,
        accomp: Accomp::Sustain,
        key: 5,
    },
    Song {
        ticks_per_min: 200.0,
        bar: 9,
        beat: 3,
        lead: JESU_LEAD,
        counter: JESU_COUNTER,
        chords: JESU_CHORDS,
        leads: [
            Timbre::Oboe,
            Timbre::Strings,
            Timbre::Flute,
            Timbre::Clarinet,
        ],
        counter_timbre: Timbre::Horn,
        accomp: Accomp::Sustain,
        key: 0,
    },
    Song {
        ticks_per_min: 330.0,
        bar: 6,
        beat: 2,
        lead: WISH_LEAD,
        counter: WISH_COUNTER,
        chords: WISH_CHORDS,
        leads: [
            Timbre::Clarinet,
            Timbre::Glock,
            Timbre::Oboe,
            Timbre::Strings,
        ],
        counter_timbre: Timbre::Celesta,
        accomp: Accomp::Pizz,
        key: 0,
    },
    Song {
        ticks_per_min: 200.0,
        bar: 8,
        beat: 2,
        lead: KING_LEAD,
        counter: KING_COUNTER,
        chords: KING_CHORDS,
        leads: [
            Timbre::Oboe,
            Timbre::Horn,
            Timbre::Clarinet,
            Timbre::Strings,
        ],
        counter_timbre: Timbre::Flute,
        accomp: Accomp::Sustain,
        key: 0,
    },
    Song {
        ticks_per_min: 200.0,
        bar: 8,
        beat: 2,
        lead: ANGELS_LEAD,
        counter: ANGELS_COUNTER,
        chords: ANGELS_CHORDS,
        leads: [
            Timbre::Horn,
            Timbre::Celesta,
            Timbre::Strings,
            Timbre::Glock,
        ],
        counter_timbre: Timbre::Strings,
        accomp: Accomp::Bells,
        key: 5,
    },
];

#[cfg(test)]
mod tests {
    use super::*;

    /// Every line fits its chords exactly, so verses and the chord changes stay in step.
    #[test]
    fn lines_fill_their_bars() {
        for (i, s) in SONGS.iter().enumerate() {
            let bars = s.chords.len() as u32 * s.bar as u32;
            let lead: u32 = s.lead.iter().map(|n| n.1 as u32).sum();
            let counter: u32 = s.counter.iter().map(|n| n.1 as u32).sum();
            assert_eq!(lead, bars, "song {i} lead");
            assert!(counter == 0 || counter == bars, "song {i} counter");
            assert_eq!(s.bar % s.beat, 0, "song {i} beat");
        }
    }
}
