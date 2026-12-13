//! Wood types and how each one burns, looks and sounds. Values are tuned for how the fire
//! looks and feels, starting from real ones where they help.

/// A kind of wood. New kinds only ever go at the end: saves keep their index.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum Wood {
    Oak,
    Pine,
    Birch,
    Cedar,
    Cherry,
    Driftwood,
}

impl Wood {
    pub const ALL: [Wood; 6] = [
        Wood::Oak,
        Wood::Pine,
        Wood::Birch,
        Wood::Cedar,
        Wood::Cherry,
        Wood::Driftwood,
    ];

    pub fn index(self) -> u32 {
        self as u32
    }

    pub fn from_index(i: u32) -> Option<Wood> {
        Wood::ALL.get(i as usize).copied()
    }

    pub fn name(self) -> &'static str {
        match self {
            Wood::Oak => "oak",
            Wood::Pine => "pine",
            Wood::Birch => "birch",
            Wood::Cedar => "cedar",
            Wood::Cherry => "cherry",
            Wood::Driftwood => "driftwood",
        }
    }

    pub fn from_name(s: &str) -> Option<Wood> {
        Wood::ALL.into_iter().find(|w| w.name() == s)
    }

    pub fn params(self) -> &'static WoodParams {
        &PARAMS[self as usize]
    }
}

/// How a wood burns.
#[derive(Clone, Copy, Debug)]
pub struct WoodParams {
    /// Dry density, kg per cubic meter.
    pub density: f32,
    /// Usual moisture as a fraction of dry mass, for seasoned wood.
    pub moisture: f32,
    /// How readily it gives off burnable gas once hot. 1 is ordinary.
    pub volatility: f32,
    /// How much of the wood is left as char. Oak makes long lasting coals.
    pub char_yield: f32,
    /// Sap and resin: pops, spits and sparks.
    pub resin: f32,
    /// Bark that flares up fast (birch).
    pub bark_flare: f32,
    /// Flame color shift, as (hue offset toward blue-green, strength). Driftwood salt.
    pub flame_tint: (f32, f32),
    /// Crackle character, 0 soft to 1 sharp and busy.
    pub crackle: f32,
}

const PARAMS: [WoodParams; 6] = [
    // Oak: dense, slow, steady, deep coals.
    WoodParams {
        density: 720.0,
        moisture: 0.16,
        volatility: 0.85,
        char_yield: 0.32,
        resin: 0.15,
        bark_flare: 0.1,
        flame_tint: (0.0, 0.0),
        crackle: 0.35,
    },
    // Pine: light, quick, tall flames, pops and sap hiss.
    WoodParams {
        density: 480.0,
        moisture: 0.15,
        volatility: 1.35,
        char_yield: 0.20,
        resin: 1.0,
        bark_flare: 0.25,
        flame_tint: (0.0, 0.0),
        crackle: 0.9,
    },
    // Birch: bark flares bright, clean even burn.
    WoodParams {
        density: 640.0,
        moisture: 0.15,
        volatility: 1.05,
        char_yield: 0.24,
        resin: 0.25,
        bark_flare: 1.0,
        flame_tint: (0.0, 0.0),
        crackle: 0.45,
    },
    // Cedar: very light, aromatic, lively crackle.
    WoodParams {
        density: 380.0,
        moisture: 0.13,
        volatility: 1.25,
        char_yield: 0.18,
        resin: 0.7,
        bark_flare: 0.35,
        flame_tint: (0.0, 0.0),
        crackle: 1.0,
    },
    // Cherry: medium, sweet, soft and gentle.
    WoodParams {
        density: 580.0,
        moisture: 0.15,
        volatility: 1.0,
        char_yield: 0.26,
        resin: 0.2,
        bark_flare: 0.2,
        flame_tint: (0.0, 0.0),
        crackle: 0.25,
    },
    // Driftwood: dry and light, sea salt turns the flames blue and green.
    WoodParams {
        density: 420.0,
        moisture: 0.10,
        volatility: 1.1,
        char_yield: 0.20,
        resin: 0.1,
        bark_flare: 0.0,
        flame_tint: (0.55, 0.65),
        crackle: 0.55,
    },
];
