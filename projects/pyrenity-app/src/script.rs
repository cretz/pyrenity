//! Text commands, for debugging by hand and for scripted runs (headless screenshots and
//! checks). One command per line; `#` starts a comment.
//!
//!   build LAYOUT WOOD [warm SECS]   clear   light [X Y Z]   skip SECS   wait SECS
//!   scale X   damper X   bellows X Y Z DX DY DZ POWER [SECS] | bellows off   quality N
//!   exposure X   camera EX EY EZ TX TY TZ [FOV]   camera rug   undo   status
//!   time sunrise|day|dusk|night   (outdoors)
//!   add-log WOOD SHAPE R LEN X Y Z [YAW] [PITCH]   remove ID   settle SECS
//!   expect-power MIN [MAX]   (fails the script when the fire's power is outside)
//!   do ACTION   (poke, roll, move, take-out, log, kindling, tinder, match, bellows, salt,
//!   marshmallow, photo, note: shows its ghost)   aim X Y   (pixels)   turn   confirm
//!   cancel   building on|light|back|light-all|done|cancel   lean on|off   tinder-size N
//!   orbit DX DY   zoom F   reset-view
//! Host commands the host carries out: shot NAME, size W H, quit.

use glam::{Quat, Vec3};
use pyrenity_sim::command::Command;
use pyrenity_sim::log::Shape;
use pyrenity_sim::preset::Layout;
use pyrenity_sim::wood::Wood;

use crate::App;
use crate::camera::Camera;

pub enum Output {
    Log(String),
    Host(Vec<String>),
}

pub struct Script {
    lines: Vec<String>,
    at: usize,
    wait: f32,
    pub failures: u32,
}

impl Script {
    pub fn new(text: &str) -> Script {
        Script {
            lines: text
                .lines()
                .map(|l| l.split('#').next().unwrap_or("").trim().to_string())
                .filter(|l| !l.is_empty())
                .collect(),
            at: 0,
            wait: 0.0,
            failures: 0,
        }
    }

    pub fn done(&self) -> bool {
        self.at >= self.lines.len() && self.wait <= 0.0
    }

    /// Runs lines until one waits. `dt` is the frame just passed.
    pub fn update(&mut self, app: &mut App, dt: f32) -> Vec<Output> {
        let mut out = Vec::new();
        if self.wait > 0.0 {
            self.wait -= dt;
            if self.wait > 0.0 {
                return out;
            }
        }
        while self.at < self.lines.len() {
            let line = self.lines[self.at].clone();
            self.at += 1;
            let words: Vec<String> = line.split_whitespace().map(str::to_string).collect();
            match words[0].as_str() {
                "wait" => {
                    self.wait = words.get(1).and_then(|w| w.parse().ok()).unwrap_or(1.0);
                    return out;
                }
                // The host carries these out before the script goes on, in order.
                "shot" | "size" | "quit" => {
                    out.push(Output::Host(words));
                    return out;
                }
                _ => match app.command(&words) {
                    Ok(Some(msg)) => out.push(Output::Log(msg)),
                    Ok(None) => {}
                    Err(e) => {
                        self.failures += 1;
                        out.push(Output::Log(format!("FAIL {line}: {e}")));
                    }
                },
            }
        }
        out
    }
}

fn num(words: &[String], i: usize) -> Result<f32, String> {
    words
        .get(i)
        .ok_or_else(|| format!("missing value {i}"))?
        .parse()
        .map_err(|e| format!("bad number: {e}"))
}

impl App {
    /// Carries out one text command. Returns a message to show, if any.
    pub fn command(&mut self, words: &[String]) -> Result<Option<String>, String> {
        let w = |i: usize| words.get(i).map(String::as_str).unwrap_or("");
        match w(0) {
            "build" => {
                let layout = Layout::from_name(w(1)).ok_or("unknown layout")?;
                let wood = Wood::from_name(w(2)).unwrap_or(Wood::Oak);
                let warm = if w(3) == "warm" {
                    Some(num(words, 4)?)
                } else {
                    None
                };
                self.apply(&Command::Build { layout, wood, warm })?;
                if warm.is_some() {
                    self.settle_flames(2.0);
                }
            }
            "clear" => self.apply(&Command::Clear)?,
            "start" => self.start_cozy(),
            "light" => {
                if words.len() >= 4 {
                    let at = Vec3::new(num(words, 1)?, num(words, 2)?, num(words, 3)?);
                    self.apply(&Command::Light { at })?;
                } else {
                    let spots: Vec<Vec3> = self.world.tinder.iter().map(|t| t.pos).collect();
                    for at in spots {
                        self.apply(&Command::Light { at })?;
                    }
                }
            }
            "skip" => {
                let secs = num(words, 1)?;
                self.world.fast_forward(secs);
                self.advance(0.0);
                for t in self.view.tiles(&self.world) {
                    self.renderer.upload_tile(&t);
                }
                self.view.update(&self.world);
                self.settle_flames(1.5);
            }
            "settle" => self.settle_flames(num(words, 1)?),
            "scale" => self.apply(&Command::TimeScale {
                scale: num(words, 1)?,
            })?,
            "time" => self.apply(&Command::TimeOfDay {
                at: pyrenity_sim::site::TimeOfDay::parse(w(1))
                    .ok_or("time of day: sunrise, day, dusk or night")?,
            })?,
            "damper" => self.apply(&Command::Damper {
                open: num(words, 1)?,
            })?,
            "bellows" => {
                if w(1) == "off" {
                    self.apply(&Command::BellowsStop)?;
                } else {
                    let at = Vec3::new(num(words, 1)?, num(words, 2)?, num(words, 3)?);
                    let dir = Vec3::new(num(words, 4)?, num(words, 5)?, num(words, 6)?);
                    // Seconds, else the longest a shared fire allows (or until `bellows off`).
                    let secs = num(words, 8).unwrap_or(pyrenity_sim::command::LONGEST_PUFF);
                    self.apply(&Command::Bellows {
                        at,
                        dir,
                        power: num(words, 7)?,
                        secs,
                    })?;
                }
            }
            "quality" => self.set_quality(num(words, 1)? as u32),
            "exposure" => self.exposure = num(words, 1)?,
            "camera" => {
                if w(1) == "rug" {
                    self.camera = self.seat();
                } else {
                    self.camera = Camera {
                        eye: Vec3::new(num(words, 1)?, num(words, 2)?, num(words, 3)?),
                        target: Vec3::new(num(words, 4)?, num(words, 5)?, num(words, 6)?),
                        fov_y: num(words, 7).unwrap_or(38.0).to_radians(),
                    };
                }
                self.camera_goal = self.camera;
                self.camera_hold = w(1) != "rug";
            }
            "undo" => {
                if !self.undo() {
                    return Err("nothing to undo".into());
                }
            }
            "status" => return Ok(Some(self.status())),
            "message" => self.menus.message = Some((words[1..].join(" "), 4.0)),
            // A tap at a point on screen, in pixels: press now, lift a moment later.
            "tap" => {
                let (x, y) = (num(words, 1)?, num(words, 2)?);
                self.pointer_move(x, y);
                self.pointer_down(x, y);
                self.pending_lift = Some((x, y));
            }
            "point" => self.pointer_move(num(words, 1)?, num(words, 2)?),
            "panel" => {
                use crate::menus::Panel;
                self.menus.panel = match w(1) {
                    "fire" => Panel::Fire,
                    "tend" => Panel::Tend,
                    "music" => Panel::Music,
                    "settings" => Panel::Settings,
                    "about" => Panel::About,
                    _ => Panel::None,
                };
                self.ui.pointer_move(glam::Vec2::new(1.0, 1.0));
            }
            "do" => {
                use crate::tend::Action;
                let action = match w(1) {
                    "poke" => Action::Poke,
                    "roll" => Action::Roll,
                    "move" => Action::Move,
                    "take-out" => Action::TakeOut,
                    "log" => Action::AddLog,
                    "kindling" => Action::Kindling,
                    "tinder" => Action::Tinder,
                    "match" => Action::Match,
                    "bellows" => Action::Bellows,
                    "salt" => Action::Salt,
                    "marshmallow" => Action::Marshmallow,
                    "photo" => Action::Photo {
                        image: self
                            .paper
                            .add_picture(crate::paper::polaroid(crate::paper::sample_photo())),
                    },
                    "note" => Action::Note {
                        note: self
                            .paper
                            .add_picture(crate::paper::note_picture("Thank you for this year.")),
                    },
                    other => return Err(format!("unknown action {other}")),
                };
                self.menus.panel = crate::menus::Panel::None;
                self.begin(action);
                self.update_ghosts(0.0);
            }
            "aim" => {
                let p = glam::Vec2::new(num(words, 1)?, num(words, 2)?);
                self.aim(p, true);
                self.update_ghosts(0.0);
            }
            "turn" => {
                self.turn_ghost();
                self.update_ghosts(0.0);
            }
            "confirm" => {
                if let Some(p) = self.tending.problem {
                    return Err(p.to_string());
                }
                self.confirm();
            }
            "cancel" => self.end_action(),
            "building" => match w(1) {
                "off" | "done" => self.finish_build(),
                "cancel" => self.cancel_build(),
                "light" => self.start_lighting(),
                "back" => self.back_to_build(),
                "light-all" => self.light_all(),
                _ => self.start_build(),
            },
            "lay" => {
                self.tending.lay =
                    crate::tend::Lay::from_name(w(1)).ok_or_else(|| format!("no lay {}", w(1)))?;
                self.tending.group.clear();
                self.tending.stale = true;
                self.update_ghosts(0.0);
            }
            "lean" => {
                self.tending.lean = w(1) != "off";
                self.tending.stale = true;
            }
            "tinder-size" => {
                self.tending.tinder_size = num(words, 1)? as u32;
                self.tending.stale = true;
            }
            "orbit" => {
                let (dx, dy) = (num(words, 1)?, num(words, 2)?);
                let cam = self.camera;
                let site = self.world.site;
                self.rig
                    .get_or_insert_with(|| crate::camera::Rig::from_camera(&cam, site))
                    .orbit(dx, dy);
                self.camera_hold = false;
            }
            "zoom" => {
                let f = num(words, 1)?;
                let cam = self.camera;
                let site = self.world.site;
                self.rig
                    .get_or_insert_with(|| crate::camera::Rig::from_camera(&cam, site))
                    .zoom(f);
                self.camera_hold = false;
            }
            "reset-view" => {
                self.reset_view();
                self.camera_hold = false;
            }
            "snap" => {
                // The camera jumps to where it is going (for screenshots).
                self.advance(0.0);
                self.camera = self.camera_goal;
            }
            "salt" => self.apply(&Command::Sprinkle {
                salt: pyrenity_sim::treats::Salt::from_name(w(1)).ok_or("unknown salt")?,
                at: Vec3::new(0.0, 0.2, -0.2),
            })?,
            "revive" => self.apply(&Command::Revive)?,
            "site" => {
                let site = pyrenity_sim::site::Site::from_name(w(1)).ok_or("unknown site")?;
                self.apply(&Command::SetSite { site })?;
            }
            "marshmallow" => {
                let at = Vec3::new(num(words, 1)?, num(words, 2)?, num(words, 3)?);
                self.apply(&Command::Marshmallow { at })?;
            }
            "marshmallow-out" => {
                let v = self.world.marshmallow.map(|m| m.verdict().to_string());
                self.apply(&Command::MarshmallowOut)?;
                return Ok(v);
            }
            "photo" => {
                let id = match words.get(1).and_then(|w| w.parse().ok()) {
                    Some(id) => id,
                    None => self
                        .paper
                        .add_picture(crate::paper::polaroid(crate::paper::sample_photo())),
                };
                self.toss_photo(id)?;
                self.update_ghosts(0.0);
                self.confirm();
            }
            "note" => {
                let text = words[1..].join(" ");
                self.toss_note(if text.is_empty() {
                    "Thank you for this year."
                } else {
                    &text
                })?;
                self.update_ghosts(0.0);
                self.confirm();
            }
            "fire-stats" => return Ok(Some(self.renderer.fire_stats())),
            "tune" => self.tune.set(w(1), num(words, 2)?)?,
            "add-log" => {
                let wood = Wood::from_name(w(1)).ok_or("unknown wood")?;
                let shape = Shape::from_name(w(2)).ok_or("unknown shape")?;
                let pos = Vec3::new(num(words, 5)?, num(words, 6)?, num(words, 7)?);
                let yaw = num(words, 8).unwrap_or(0.0).to_radians();
                let pitch = num(words, 9).unwrap_or(0.0).to_radians();
                self.apply(&Command::AddLog {
                    wood,
                    shape,
                    radius: num(words, 3)?,
                    length: num(words, 4)?,
                    moisture: wood.params().moisture,
                    pos,
                    rot: Quat::from_rotation_y(yaw) * Quat::from_rotation_z(pitch),
                })?;
            }
            "remove" => self.apply(&Command::Remove {
                id: num(words, 1)? as u32,
            })?,
            "poke" => {
                let at = Vec3::new(num(words, 1)?, num(words, 2)?, num(words, 3)?);
                self.apply(&Command::Poke {
                    at,
                    dir: Vec3::new(0.0, -0.5, -1.0),
                    hard: w(4) == "hard",
                })?;
            }
            "roll" => self.apply(&Command::Roll {
                id: num(words, 1)? as u32,
                away: w(2) != "toward",
            })?,
            "take-out" => self.apply(&Command::TakeOut {
                id: num(words, 1)? as u32,
            })?,
            "logs" => {
                let list: Vec<String> = self
                    .world
                    .logs
                    .iter()
                    .map(|l| {
                        format!(
                            "{} {} {} r{:.3} at {:.2},{:.2},{:.2}",
                            l.id,
                            l.wood.name(),
                            l.shape.name(),
                            l.radius,
                            l.pos.x,
                            l.pos.y,
                            l.pos.z
                        )
                    })
                    .collect();
                return Ok(Some(list.join(
                    "
",
                )));
            }
            "expect-power" => {
                let p = self.world.power();
                let lo = num(words, 1)? * 1000.0;
                let hi = num(words, 2).unwrap_or(1e9) * 1000.0;
                if p < lo || p > hi {
                    return Err(format!("power {:.1} kW", p / 1000.0));
                }
            }
            other => return Err(format!("unknown command {other}")),
        }
        Ok(None)
    }
}
