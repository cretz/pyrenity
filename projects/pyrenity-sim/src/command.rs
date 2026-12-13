//! Everything that changes the fire from outside comes in as a command: from a person, the
//! auto-tender, a script, or one day another device. Commands are plain data so they can
//! be sent, saved and replayed.

use glam::{Quat, Vec3};

use crate::World;
use crate::log::{Log, Shape};
use crate::preset::Layout;
use crate::sheet::{Sheet, SheetKind};
use crate::tinder::{Tinder, TinderKind};
use crate::wood::Wood;

#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum Command {
    /// Clears the fireplace.
    Clear,
    /// Builds a layout. With `warm`, it is lit and has already burned that many sim seconds.
    Build {
        layout: Layout,
        wood: Wood,
        warm: Option<f32>,
    },
    /// Puts a log somewhere (after the hand has carried it there).
    AddLog {
        wood: Wood,
        shape: Shape,
        radius: f32,
        length: f32,
        moisture: f32,
        pos: Vec3,
        rot: Quat,
    },
    AddTinder {
        kind: TinderKind,
        pos: Vec3,
        /// 1 is the usual size.
        scale: f32,
    },
    /// Tosses a photo or note onto the fire: it is let go at `at`, held as `rot`, and
    /// falls and drapes from there.
    AddSheet {
        kind: SheetKind,
        size: glam::Vec2,
        at: Vec3,
        rot: Quat,
    },
    /// Takes a log out.
    Remove {
        id: u32,
    },
    /// Sets a log down somewhere else.
    Place {
        id: u32,
        pos: Vec3,
        rot: Quat,
    },
    /// Strikes a match and holds it at a point.
    Light {
        at: Vec3,
    },
    /// Opens or closes the damper, 0 to 1.
    Damper {
        open: f32,
    },
    /// Blows air in with the bellows from `at` along `dir`, power 0 to 1.
    Bellows {
        at: Vec3,
        dir: Vec3,
        power: f32,
    },
    /// Stops blowing.
    BellowsStop,
    /// Rakes coals from one spot toward another.
    Rake {
        from: Vec3,
        to: Vec3,
    },
    /// Jabs the poker at a point.
    Poke {
        at: Vec3,
        dir: Vec3,
        hard: bool,
    },
    /// Levers a log over with the poker: away from you, or toward you.
    Roll {
        id: u32,
        away: bool,
    },
    /// Carries a log from where it is to somewhere else in the fire.
    Carry {
        id: u32,
        pos: Vec3,
        rot: Quat,
    },
    /// Lifts a log out of the fire and away.
    TakeOut {
        id: u32,
    },
    /// Brings a new log from the basket and sets it down.
    Bring {
        wood: Wood,
        shape: Shape,
        radius: f32,
        length: f32,
        pos: Vec3,
        rot: Quat,
        /// Fresh cut or rained on: it hisses and steams before it burns.
        damp: bool,
    },
    TimeScale {
        scale: f32,
    },
    /// Sunrise, day, dusk or night, outdoors.
    TimeOfDay {
        at: crate::site::TimeOfDay,
    },
    /// Tosses a pinch of colorful salt onto the flames from above `at`.
    Sprinkle {
        salt: crate::treats::Salt,
        at: Vec3,
    },
    /// Holds a marshmallow on a stick at a point in front of the flames, or moves it.
    Marshmallow {
        at: Vec3,
    },
    /// Takes the marshmallow out (to eat, or blow out).
    MarshmallowOut,
    AutoTend {
        on: bool,
    },
    /// Moves to another place for the fire (the fireplace, a campfire), empty.
    SetSite {
        site: crate::site::Site,
    },
    /// Stops or starts burning (a fire being built does not burn yet).
    Pause {
        on: bool,
    },
    /// An unseen prop to lean sticks on while building (where a teepee's sticks meet).
    Prop {
        at: Vec3,
        radius: f32,
    },
    /// Photos, notes and treats at real speed, or at the fire's time scale.
    TreatsRealTime {
        on: bool,
    },
    /// Brings a dying or dead fire back: a fire starter and paper tucked under the wood,
    /// lit, and a puff of air on the coals.
    Revive,
}

impl World {
    /// Carries out a command. Returns an error for one that cannot apply (an unknown id).
    pub fn apply(&mut self, cmd: &Command) -> Result<(), String> {
        match cmd {
            Command::Clear => {
                let settings = self.settings.clone();
                let rng = self.rng.clone();
                let draft = self.air.draft;
                let site = self.site;
                let (steps, pending) = self.clock();
                *self = World::at_site(0, site);
                self.set_clock(steps, pending);
                self.rng = rng;
                self.settings = settings;
                self.air.draft = draft;
            }
            Command::SetSite { site } => {
                let settings = self.settings.clone();
                let rng = self.rng.clone();
                let (steps, pending) = self.clock();
                *self = World::at_site(0, *site);
                self.set_clock(steps, pending);
                self.rng = rng;
                self.settings = settings;
            }
            Command::Build { layout, wood, warm } => {
                self.build(*layout, *wood);
                self.settle(3.0);
                if let Some(secs) = warm {
                    for t in &self.tinder.clone() {
                        self.light(t.pos, 6.0);
                    }
                    self.fast_forward(*secs);
                }
            }
            Command::AddLog {
                wood,
                shape,
                radius,
                length,
                moisture,
                pos,
                rot,
            } => {
                let id = self.take_id();
                let seed = self.rng.next_u64() as u32;
                let mut log = Log::new(id, *wood, *shape, *radius, *length, seed, *moisture);
                log.pos = *pos;
                log.rot = *rot;
                self.logs.push(log);
            }
            Command::AddTinder { kind, pos, scale } => {
                let id = self.take_id();
                let seed = self.rng.next_u64() as u32;
                self.tinder
                    .push(Tinder::sized(id, *kind, *pos, seed, *scale));
            }
            Command::AddSheet {
                kind,
                size,
                at,
                rot,
            } => {
                let id = self.take_id();
                let seed = self.rng.next_u64() as u32;
                self.sheets
                    .push(Sheet::new(id, *kind, *size, *at, *rot, seed));
            }
            Command::Remove { id } => {
                let before = self.logs.len();
                self.logs.retain(|l| l.id != *id);
                if self.logs.len() == before {
                    return Err(format!("no log {id}"));
                }
            }
            Command::Place { id, pos, rot } => {
                let log = self
                    .logs
                    .iter_mut()
                    .find(|l| l.id == *id)
                    .ok_or_else(|| format!("no log {id}"))?;
                log.pos = *pos;
                log.rot = *rot;
                log.placed = true;
            }
            Command::Light { at } => self.light(*at, 8.0),
            Command::Damper { open } => self.air.draft = open.clamp(0.0, 1.0),
            Command::Bellows { at, dir, power } => {
                self.air.blow = Some((*at, dir.normalize_or(Vec3::NEG_Z), power.clamp(0.0, 1.0)))
            }
            Command::BellowsStop => self.air.blow = None,
            Command::Rake { from, to } => self.coals.rake(*from, *to, 0.6),
            Command::Poke { at, dir, hard } => {
                self.actions.push(crate::action::Action::new(
                    crate::action::ActionKind::Poke {
                        at: *at,
                        dir: dir.normalize_or(Vec3::NEG_Z),
                        hard: *hard,
                    },
                ));
            }
            Command::Roll { id, away } => {
                if !self.logs.iter().any(|l| l.id == *id) {
                    return Err(format!("no log {id}"));
                }
                self.actions.push(crate::action::Action::new(
                    crate::action::ActionKind::Roll {
                        id: *id,
                        away: *away,
                    },
                ));
            }
            Command::Carry { id, pos, rot } => {
                let log = self
                    .logs
                    .iter()
                    .find(|l| l.id == *id)
                    .ok_or_else(|| format!("no log {id}"))?;
                let from = (log.pos, log.rot);
                self.actions.push(crate::action::Action::new(
                    crate::action::ActionKind::Carry {
                        id: *id,
                        from,
                        to: (*pos, *rot),
                        remove: false,
                    },
                ));
            }
            Command::TakeOut { id } => {
                let log = self
                    .logs
                    .iter()
                    .find(|l| l.id == *id)
                    .ok_or_else(|| format!("no log {id}"))?;
                let from = (log.pos, log.rot);
                let to = (Vec3::new(log.pos.x * 0.5, 0.55, 0.45), log.rot);
                self.actions.push(crate::action::Action::new(
                    crate::action::ActionKind::Carry {
                        id: *id,
                        from,
                        to,
                        remove: true,
                    },
                ));
            }
            Command::Bring {
                wood,
                shape,
                radius,
                length,
                pos,
                rot,
                damp,
            } => {
                let id = self.take_id();
                let seed = self.rng.next_u64() as u32;
                let moisture = if *damp { 0.42 } else { wood.params().moisture };
                let mut log = Log::new(id, *wood, *shape, *radius, *length, seed, moisture);
                // From the basket by the hearth.
                let from = (
                    Vec3::new(1.2, 0.2, 0.35),
                    Quat::from_rotation_y(std::f32::consts::FRAC_PI_2),
                );
                log.pos = from.0;
                log.rot = from.1;
                log.held = true;
                self.logs.push(log);
                self.actions.push(crate::action::Action::new(
                    crate::action::ActionKind::Carry {
                        id,
                        from,
                        to: (*pos, *rot),
                        remove: false,
                    },
                ));
            }
            Command::Sprinkle { salt, at } => {
                self.salted = Some(crate::treats::Salted {
                    salt: *salt,
                    strength: 1.0,
                    at: Vec3::new(at.x, 0.15, at.z),
                });
                // A shower of bright sparks where it lands.
                for k in 0..3 {
                    let x = at.x - 0.05 + 0.05 * k as f32;
                    self.events.push(crate::burn::Event::Pop {
                        at: Vec3::new(x, 0.18, at.z),
                        size: 0.8,
                    });
                }
            }
            Command::Marshmallow { at } => match &mut self.marshmallow {
                Some(m) => m.at = *at,
                None => {
                    self.marshmallow = Some(crate::treats::Marshmallow {
                        at: *at,
                        toast: 0.0,
                        burning: 0.0,
                        turn: 0.0,
                        held: 0.0,
                    })
                }
            },
            Command::MarshmallowOut => self.marshmallow = None,
            Command::TimeScale { scale } => self.settings.time_scale = scale.clamp(0.0, 600.0),
            Command::TimeOfDay { at } => self.settings.time_of_day = *at,
            Command::AutoTend { on } => self.settings.auto_tend = *on,
            Command::Revive => self.revive(),
            Command::Pause { on } => {
                self.settings.paused = *on;
                // Lit: what held sticks up while building lets go.
                if !*on {
                    self.props.clear();
                }
            }
            Command::Prop { at, radius } => self.props.push((*at, *radius)),
            Command::TreatsRealTime { on } => self.settings.treats_real_time = *on,
        }
        Ok(())
    }
}
