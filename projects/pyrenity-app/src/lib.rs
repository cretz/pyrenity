//! Pyrenity as one thing a host runs: the fire, how it looks, and what people do with it.
//! Hosts (native window, headless, web page) give it a GPU, time and input.

pub mod audio;
pub mod camera;
pub mod castle;
pub mod gpu;
pub mod menus;
pub mod meshgen;
pub mod music;
pub mod paper;
pub mod render;
pub mod script;
pub mod share;
pub mod tend;
pub mod ui;
pub mod view;

pub use pyrenity_sim as sim;
pub use wgpu;

use glam::Vec3;
use pyrenity_sim::World;
use pyrenity_sim::command::Command;

use crate::camera::Camera;
use crate::paper::Paper;
use crate::render::SheetVertex;
use crate::render::{FrameInput, Quality, Renderer};
use crate::view::View;

/// Looks that can be tuned live with the `tune` command, while finding good values.
#[derive(Clone, Debug)]
pub struct Tune {
    pub light: f32,
    pub flame: f32,
    pub bounce: f32,
    pub ambient: f32,
    pub coal_light: f32,
    pub bloom: f32,
    /// Flame lift and how fast flame fades.
    pub rise: f32,
    pub fade: f32,
    /// Flame look: 0 soft and smooth, 1 lively with separate tongues.
    pub style: u32,
}

impl Default for Tune {
    fn default() -> Tune {
        Tune {
            light: 1.0,
            flame: 1.0,
            bounce: 1.0,
            ambient: 1.0,
            coal_light: 1.0,
            bloom: 1.0,
            rise: 1.0,
            fade: 1.0,
            style: 2,
        }
    }
}

impl Tune {
    pub fn set(&mut self, name: &str, v: f32) -> Result<(), String> {
        match name {
            "light" => self.light = v,
            "flame" => self.flame = v,
            "bounce" => self.bounce = v,
            "ambient" => self.ambient = v,
            "coal-light" => self.coal_light = v,
            "bloom" => self.bloom = v,
            "rise" => self.rise = v,
            "fade" => self.fade = v,
            "style" => self.style = v as u32,
            _ => return Err(format!("unknown tune {name}")),
        }
        Ok(())
    }
}

pub struct App {
    pub tune: Tune,
    pub world: World,
    pub renderer: Renderer,
    pub view: View,
    pub camera: Camera,
    /// Real seconds since start.
    pub time: f32,
    pub exposure: f32,
    pub ui: ui::Ui,
    pub menus: menus::Menus,
    pub tending: tend::Tending,
    /// The sound, shared with whatever plays it (an audio thread, or the page).
    pub synth: std::sync::Arc<std::sync::Mutex<audio::Synth>>,
    /// A script placed the camera: leave it there.
    pub camera_hold: bool,
    /// Pixels per point: the device's scale, for sizing the interface.
    pub ui_scale: f32,
    /// A scripted tap's lift, done on the next frame.
    pub pending_lift: Option<(f32, f32)>,
    /// Photos and notes, and which layers sheets in the fire use.
    pub paper: Paper,
    /// This frame's paper to draw.
    sheet_verts: Vec<SheetVertex>,
    /// Previews of where logs will settle.
    pub ghosts: Vec<render::LogInstance>,
    /// Previews of other things being placed.
    pub ghost_mesh: Option<meshgen::Mesh>,
    /// Tinder, drawn fresh each frame.
    props: meshgen::Mesh,
    /// The view as someone steered it, if they did.
    pub rig: Option<camera::Rig>,
    /// A photo or note being watched up close, by sheet id.
    pub follow: Option<u32>,
    /// A spot being watched for a moment (salt landing), and seconds left.
    pub watch: Option<(Vec3, f32)>,
    /// A press on the scene (not the interface) underway.
    press: Option<Press>,
    /// Heavy work waiting for the sound to fade out first: commands, then seconds to let
    /// the flames catch up, and how long it has waited.
    heavy: Option<(Vec<Command>, f32, f32)>,
    /// Building: the fire there was before (Cancel brings it back), and how much undo
    /// history there was when the build began (undo stops there).
    build_from: Option<World>,
    build_undo: usize,
    /// The lighting step: the fire as built, to go back to.
    light_from: Option<World>,
    /// Where the waves are at the beach, 0 to 1, from the sound.
    wave: f32,
    /// Flames closer to the eye than this are faded (to watch paper burn through them).
    flame_near: f32,
    /// A soft lamp-like fill, 0 to 1: up while building or when the fire is low, so the
    /// room never goes fully dark.
    fill: f32,
    /// The camera eases toward this.
    pub camera_goal: Camera,
    /// The sky outdoors, easing toward the time of day chosen.
    pub sky: render::Sky,
    /// Snapshots from just before each change, newest last.
    pub undo: Vec<World>,
    last_dt: f32,
    /// Sharing this fire with other devices, if it is.
    pub share: Option<share::Share>,
    /// This device's own fire while at someone else's, to come back to.
    kept: Option<Box<Kept>>,
}

/// A fire put aside: the world and its pictures.
pub(crate) struct Kept {
    pub world: World,
    pub pictures: std::collections::HashMap<u32, paper::Picture>,
}

/// How many undo snapshots to keep.
const UNDO_DEPTH: usize = 40;

/// A press on the scene: where it is now, how far it has moved (a drag rather than a tap
/// once far enough), and whether it began on the interface.
#[derive(Clone, Copy, Debug)]
struct Press {
    last: glam::Vec2,
    travel: f32,
    on_ui: bool,
}

impl Press {
    fn dragged(&self) -> bool {
        self.travel > 10.0
    }
}

impl App {
    pub fn new(renderer: Renderer, seed: u64) -> App {
        let aspect = renderer.aspect();
        let mut app = App {
            world: World::new(seed),
            tune: Tune::default(),
            renderer,
            view: View::new(),
            paper: Paper::default(),
            ui: ui::Ui::new(),
            menus: menus::Menus::default(),
            ui_scale: 1.0,
            tending: tend::Tending::default(),
            synth: std::sync::Arc::new(std::sync::Mutex::new(audio::Synth::new(48_000.0))),
            camera_hold: false,
            pending_lift: None,
            sheet_verts: Vec::new(),
            ghosts: Vec::new(),
            ghost_mesh: None,
            props: meshgen::Mesh::default(),
            rig: None,
            follow: None,
            watch: None,
            press: None,
            heavy: None,
            fill: 0.0,
            flame_near: 0.22,
            wave: 0.0,
            build_from: None,
            build_undo: 0,
            light_from: None,
            camera_goal: Camera::rug(aspect),
            sky: render::Sky::at(pyrenity_sim::site::TimeOfDay::Night),
            camera: Camera::rug(aspect),
            time: 0.0,
            exposure: 1.0,
            undo: Vec::new(),
            last_dt: 1.0 / 60.0,
            share: None,
            kept: None,
        };
        app.refresh();
        app
    }

    pub fn resize(&mut self, size: (u32, u32)) {
        self.renderer.resize(size);
        self.camera = self.seat();
        self.camera_goal = self.camera;
    }

    /// Where someone sits by this fire, for this screen.
    pub fn seat(&self) -> Camera {
        Camera::seat(self.world.site, self.renderer.aspect())
    }

    pub fn set_quality(&mut self, tier: u32) {
        self.renderer.set_quality(Quality::tier(tier));
    }

    /// Carries out a command, keeping a snapshot for undo first. While sharing, it goes
    /// to every device and happens a moment later, at its step.
    pub fn apply(&mut self, cmd: &Command) -> Result<(), String> {
        let op = self.op_for(cmd);
        self.exec(op)
    }

    /// A change that is not a step of its own to undo (pausing while building, say).
    pub fn quiet(&mut self, cmd: Command) {
        let _ = self.exec(share::Op::Quiet(cmd));
    }

    /// Carries out a command here and now, keeping a snapshot for undo first.
    fn apply_now(&mut self, cmd: &Command) -> Result<(), String> {
        let before = self.world.clone();
        self.world.apply(cmd)?;
        self.undo.push(before);
        if self.undo.len() > UNDO_DEPTH {
            self.undo.remove(0);
        }
        self.refresh();
        Ok(())
    }

    /// Puts everything back as it was just before the last change. While building, never
    /// back past the start of the build.
    pub fn undo(&mut self) -> bool {
        if self.tending.lighting {
            self.menus.message = Some(("Go back to building to change things.".into(), 3.0));
            return true;
        }
        if self.tending.building && self.undo.len() <= self.build_undo {
            self.menus.message = Some(("That's where this build began.".into(), 3.0));
            return true;
        }
        if self.undo.is_empty() {
            return false;
        }
        let _ = self.exec(share::Op::Undo);
        true
    }

    fn undo_now(&mut self) {
        if let Some(w) = self.undo.pop() {
            self.restore(w);
            self.refresh();
        }
    }

    /// Brings back an earlier fire (undo, cancel). The clock runs on: a shared fire keeps
    /// time by it.
    fn restore(&mut self, w: World) {
        let (steps, pending) = self.world.clock();
        self.world = w;
        self.world.set_clock(steps, pending);
    }

    /// Re-reads the world into the view and burn tiles at once.
    fn refresh(&mut self) {
        if self.renderer.site != self.world.site {
            self.renderer.set_site(self.world.site);
            self.view.set_site(self.world.site);
            self.rig = None;
            self.camera = self.seat();
        }
        for t in self.view.tiles(&self.world) {
            self.renderer.upload_tile(&t);
        }
        self.view.update(&self.world);
        self.refresh_paper();
    }

    /// Paper moves every frame: its shape, and its burn state.
    fn refresh_paper(&mut self) {
        let mut sheets = self.world.sheets.clone();
        if let Some(g) = self.ghost_sheet() {
            sheets.push(g);
        }
        for (layer, pic) in self.paper.assign(&sheets) {
            self.renderer.upload_picture(layer, pic.w, pic.h, &pic.rgba);
        }
        self.sheet_verts.clear();
        for s in &sheets {
            if self.paper.vertices(s, &mut self.sheet_verts)
                && let Some(layer) = self.paper.layer_of(s.id)
            {
                self.renderer
                    .upload_sheet_burn(layer, &paper::burn_texels(s));
            }
        }
    }

    /// Adds a picture of your own, ready to toss in. Returns its id.
    pub fn add_photo(&mut self, w: u32, h: u32, rgba: Vec<u8>) -> u32 {
        self.paper
            .add_picture(paper::polaroid(paper::Picture { w, h, rgba }))
    }

    /// Starts laying a photo on the fire: its ghost shows lying on top, to drag into place.
    pub fn toss_photo(&mut self, image: u32) -> Result<(), String> {
        if !self.paper.pictures.contains_key(&image) {
            return Err("no such photo".into());
        }
        self.menus.panel = menus::Panel::None;
        self.begin(tend::Action::Photo { image });
        Ok(())
    }

    /// Writes a note and starts laying it on the fire.
    pub fn toss_note(&mut self, text: &str) -> Result<(), String> {
        let note = self.paper.add_picture(paper::note_picture(text));
        self.menus.panel = menus::Panel::None;
        self.begin(tend::Action::Note { note });
        Ok(())
    }

    /// Runs heavy work (building a whole fire, say) once the sound has faded out, so it
    /// never stutters, then brings the sound back.
    pub fn run_heavy(&mut self, cmds: Vec<Command>, settle: f32) {
        if let Ok(mut s) = self.synth.lock() {
            s.set_ducked(true);
        }
        self.heavy = Some((cmds, settle, 0.0));
    }

    fn step_heavy(&mut self, dt: f32) {
        let Some((_, _, waited)) = &mut self.heavy else {
            return;
        };
        *waited += dt;
        let quiet = self.synth.lock().map(|s| s.is_quiet()).unwrap_or(true);
        if !quiet && *waited < 0.6 {
            return;
        }
        let (cmds, settle, _) = self.heavy.take().expect("just checked");
        for c in &cmds {
            let _ = self.apply(c);
        }
        // While sharing, the flames catch up when the fire arrives (see `App::after`).
        if settle > 0.0 && self.share.is_none() {
            self.settle_flames(settle);
        }
        if let Ok(mut s) = self.synth.lock() {
            s.set_ducked(false);
        }
    }

    /// Whether heavy work is waiting.
    pub fn busy(&self) -> bool {
        self.heavy.is_some()
    }

    /// Advances time by `dt` real seconds.
    pub fn advance(&mut self, dt: f32) {
        // A shared fire keeps up with real time even through long frames (a page out of
        // sight), so others are not left waiting.
        let most = if self.share.is_some() { 1.0 } else { 0.1 };
        let dt = dt.clamp(0.0, most);
        self.time += dt;
        self.last_dt = dt;
        let ticks = if self.share.is_some() {
            self.share_advance(dt)
        } else {
            self.world.advance(dt)
        };
        // Logs move with the physics between burn ticks: keep their pictures following.
        if ticks == 0 && (!self.world.actions.is_empty() || !self.world.physics.resting()) {
            self.view.update(&self.world);
        }
        self.step_heavy(dt);
        self.update_camera_goal();
        self.share_view(dt);
        let sky = render::Sky::at(self.world.settings.time_of_day);
        self.sky.ease(&sky, (dt * 0.8).min(1.0));
        let low = (1.0 - self.view.fire_power() / 0.3).clamp(0.0, 1.0);
        let working = self.tending.building || self.tending.action.is_some();
        let fill_goal = low * if working { 1.0 } else { 0.5 };
        self.fill += (fill_goal - self.fill) * (dt * 1.2).min(1.0);
        // The camera glides to where it is going, quickly when steered by hand.
        let k = (dt * if self.rig.is_some() { 9.0 } else { 3.0 }).min(1.0);
        self.camera.eye = self.camera.eye.lerp(self.camera_goal.eye, k);
        self.camera.target = self.camera.target.lerp(self.camera_goal.target, k);
        self.camera.fov_y += (self.camera_goal.fov_y - self.camera.fov_y) * k;
        if ticks > 0 {
            for t in self.view.tiles(&self.world) {
                self.renderer.upload_tile(&t);
            }
            self.view.update(&self.world);
        }
        let events = std::mem::take(&mut self.world.events);
        self.feed_sound(&events);
        let mut sparks = self.view.sparks(&events, dt);
        // Flakes of paper ash drift up, glowing faintly.
        for p in std::mem::take(&mut self.world.flakes) {
            sparks.push(crate::render::Spark {
                pos: [p.x, p.y, p.z, 2.5],
                vel: [0.0, 0.35, 0.0, 700.0],
            });
        }
        self.renderer.spawn_sparks(&sparks);
        self.update_ghosts(dt);
        if !self.world.sheets.is_empty()
            || !self.sheet_verts.is_empty()
            || self.ghost_sheet().is_some()
        {
            self.refresh_paper();
        }
        self.props.verts.clear();
        self.props.indices.clear();
        for t in &self.world.tinder {
            meshgen::tinder(
                &mut self.props,
                t.kind,
                t.pos,
                t.rot,
                t.burnt,
                t.seed,
                t.scale,
            );
        }
        // Fireflies come out at dusk and stay the night.
        if self.world.site == pyrenity_sim::site::Site::Campfire && self.sky.day < 0.5 {
            fireflies(&mut self.props, self.time);
        }
    }

    /// Where the camera should be: as steered, close on paper being watched, near while
    /// doing things, or on the rug.
    fn update_camera_goal(&mut self) {
        if self.camera_hold {
            return;
        }
        if let Some((at, left)) = &mut self.watch {
            *left -= self.last_dt;
            let at = *at;
            if *left <= 0.0 {
                self.watch = None;
                self.rig = None;
            } else if self.follow.is_none() {
                self.rig.get_or_insert(camera::Rig {
                    target: at + Vec3::Y * 0.12,
                    yaw: 0.15,
                    pitch: 0.35,
                    dist: 0.8,
                    fov_y: 40f32.to_radians(),
                    site: self.world.site,
                });
            }
        }
        if let Some(id) = self.follow {
            match self.world.sheets.iter().find(|s| s.id == id) {
                Some(sheet) if sheet.gone_share() < 0.97 => {
                    let c = sheet.center();
                    let rig = self.rig.get_or_insert(camera::Rig {
                        target: c,
                        yaw: 0.0,
                        pitch: 0.78,
                        // Narrow screens stand back a little to fit it across.
                        dist: 0.4 * (1.0 / self.renderer.aspect()).clamp(1.0, 2.2).powf(0.8),
                        fov_y: 40f32.to_radians(),
                        site: self.world.site,
                    });
                    rig.target = rig.target.lerp(c, 0.05);
                }
                _ => {
                    self.follow = None;
                    self.rig = None;
                }
            }
        }
        // Watching paper up close: see it through the flames in front.
        let near = match (self.follow, self.rig) {
            (Some(_), Some(r)) => r.dist * 0.8,
            _ => 0.22,
        };
        self.flame_near += (near - self.flame_near) * 0.1;
        self.camera_goal = match self.rig {
            Some(r) => r.camera(),
            None if self.tending.action.is_some() || self.tending.building => self.tend_camera(),
            None => self.seat(),
        };
    }

    /// Starts building a fire from nothing. The fire there now is kept, to come back to
    /// if the build is cancelled. Nothing burns while building.
    pub fn start_build(&mut self) {
        self.renderer.snap_exposure();
        self.end_action();
        let _ = self.exec(share::Op::StartBuild);
        self.reset_view();
        self.tending.building = true;
        self.tending.lighting = false;
        self.menus.panel = menus::Panel::None;
    }

    fn start_build_now(&mut self) {
        self.build_from = Some(self.world.clone());
        let _ = self.apply_now(&Command::Clear);
        let _ = self.world.apply(&Command::Pause { on: true });
        self.build_undo = self.undo.len();
        self.light_from = None;
    }

    /// Gives up on the build: the fire from before comes back, as it was.
    pub fn cancel_build(&mut self) {
        self.renderer.snap_exposure();
        self.end_action();
        let _ = self.exec(share::Op::CancelBuild);
        self.tending.building = false;
        self.tending.lighting = false;
    }

    fn cancel_build_now(&mut self) {
        if let Some(w) = self.build_from.take() {
            self.restore(w);
            self.undo.truncate(self.build_undo.saturating_sub(1));
        }
        let _ = self.world.apply(&Command::Pause { on: false });
        self.light_from = None;
        self.refresh();
    }

    /// From building to lighting: what was built is kept to go back to.
    pub fn start_lighting(&mut self) {
        self.end_action();
        let _ = self.exec(share::Op::StartLighting);
        self.tending.lighting = true;
    }

    /// Back from lighting to building: flames out, everything as it was left.
    pub fn back_to_build(&mut self) {
        self.renderer.snap_exposure();
        self.end_action();
        let _ = self.exec(share::Op::BackToBuild);
        self.tending.lighting = false;
    }

    fn back_to_build_now(&mut self) {
        if let Some(w) = self.light_from.take() {
            self.restore(w);
        }
        let _ = self.world.apply(&Command::Pause { on: true });
        self.refresh();
    }

    /// Lights every bit of tinder (or the middle, if there is none).
    pub fn light_all(&mut self) {
        let _ = self.exec(share::Op::LightAll);
    }

    fn light_all_now(&mut self) {
        let _ = self.world.apply(&Command::Pause { on: false });
        let mut spots: Vec<Vec3> = self.world.tinder.iter().map(|t| t.pos).collect();
        if spots.is_empty() {
            let c = self.world.site.center();
            spots.push(Vec3::new(c.x, self.world.site.bed_y() + 0.03, c.z + 0.06));
        }
        for at in spots {
            let _ = self.apply_now(&Command::Light { at });
        }
    }

    /// The build is finished: on with the fire.
    pub fn finish_build(&mut self) {
        self.renderer.snap_exposure();
        self.end_action();
        let _ = self.exec(share::Op::FinishBuild);
        self.tending.building = false;
        self.tending.lighting = false;
    }

    fn finish_build_now(&mut self) {
        let _ = self.world.apply(&Command::Pause { on: false });
        self.build_from = None;
        self.light_from = None;
    }

    /// Back to the usual view.
    pub fn reset_view(&mut self) {
        self.renderer.snap_exposure();
        self.rig = None;
        self.follow = None;
        self.watch = None;
    }

    fn steer(&mut self) -> &mut camera::Rig {
        let cam = self.camera;
        let site = self.world.site;
        self.rig
            .get_or_insert_with(|| camera::Rig::from_camera(&cam, site))
    }

    /// Two fingers: pinch to come closer (`zoom` over 1) and slide to move the view.
    pub fn gesture(&mut self, zoom: f32, dx: f32, dy: f32) {
        self.press = None;
        self.tending.dragging = false;
        self.ui.idle = 0.0;
        let h = self.renderer.size().1 as f32;
        let r = self.steer();
        r.zoom(1.0 / zoom.clamp(0.5, 2.0));
        r.pan(dx, dy, h);
    }

    /// A mouse wheel: closer for negative `delta`.
    pub fn wheel(&mut self, delta: f32) {
        self.steer().zoom((delta * 0.0015).exp());
    }

    /// Dragging with the other mouse button: moves the view.
    pub fn pan_drag(&mut self, dx: f32, dy: f32) {
        let h = self.renderer.size().1 as f32;
        self.steer().pan(dx, dy, h);
    }

    /// The pointer (mouse or a finger) moved, in pixels.
    pub fn pointer_move(&mut self, x: f32, y: f32) {
        let p = glam::Vec2::new(x, y);
        self.ui.pointer_move(p);
        let Some(mut press) = self.press else {
            return;
        };
        let d = p - press.last;
        press.travel += d.length();
        press.last = p;
        self.press = Some(press);
        if press.on_ui || !press.dragged() {
            return;
        }
        if self.tending.action.is_some() {
            self.tending.dragging = true;
            self.aim(p, false);
        } else if press.travel > self.ui.px(28.0) {
            // Only a clear, deliberate drag moves the view.
            self.steer().orbit(d.x, d.y);
        }
    }

    pub fn pointer_down(&mut self, x: f32, y: f32) {
        let p = glam::Vec2::new(x, y);
        // The very bottom edge is where phones swipe between apps: ignore it.
        if y > self.renderer.size().1 as f32 - self.ui.px(14.0) {
            return;
        }
        let on_ui = self.ui.over_at(p);
        self.ui.pointer_down(p);
        self.press = Some(Press {
            last: p,
            travel: 0.0,
            on_ui,
        });
        if !on_ui && self.tending.action.is_some() {
            self.aim(p, true);
        }
    }

    pub fn pointer_up(&mut self, x: f32, y: f32) {
        let p = glam::Vec2::new(x, y);
        self.ui.pointer_up(p);
        if let Some(press) = self.press.take()
            && !press.on_ui
        {
            if self.tending.action.is_some() {
                if self.tending.dragging {
                    self.tending.dragging = false;
                    self.tending.stale = true;
                } else {
                    self.aim(p, false);
                }
            } else if !press.dragged() && self.menus.panel != menus::Panel::None {
                // A tap on the fire closes a panel.
                self.menus.panel = menus::Panel::None;
            }
        }
        // Act on the tap now, so a host can answer what it asks for (such as opening a
        // file picker) while still inside the tap, as browsers require.
        self.draw_ui(0.0);
    }

    /// A touch was taken away (by a second finger, or the system).
    pub fn pointer_cancel(&mut self) {
        self.press = None;
        self.tending.dragging = false;
        self.ui.pointer_leave();
    }

    /// Takes what the host is asked to do (pick a photo, write a note).
    pub fn take_requests(&mut self) -> Vec<menus::HostRequest> {
        std::mem::take(&mut self.menus.requests)
    }

    pub fn render(&mut self, target: &wgpu::TextureView) {
        let dt = self.last_dt;
        self.draw_ui(dt);
        if let Some((x, y)) = self.pending_lift.take() {
            self.pointer_up(x, y);
        }
        let f = frame_input(
            &self.view,
            &self.world,
            &self.tune,
            &self.sheet_verts,
            &self.ghosts,
            self.ghost_mesh.as_ref(),
            self.ghost_sheet().is_some(),
            &self.props,
            self.camera,
            self.time,
            self.last_dt,
            self.exposure,
            self.fill,
            self.flame_near,
            self.wave,
            &self.sky,
        );
        let mut enc = self.renderer.encode(target, &f);
        self.renderer.draw_ui(&mut enc, target, &mut self.ui);
        self.renderer.queue.submit([enc.finish()]);
    }

    /// Draws a frame and returns it as RGBA bytes.
    pub fn capture(&mut self) -> Vec<u8> {
        self.draw_ui(0.0);
        let f = frame_input(
            &self.view,
            &self.world,
            &self.tune,
            &self.sheet_verts,
            &self.ghosts,
            self.ghost_mesh.as_ref(),
            self.ghost_sheet().is_some(),
            &self.props,
            self.camera,
            self.time,
            self.last_dt,
            self.exposure,
            self.fill,
            self.flame_near,
            self.wave,
            &self.sky,
        );
        self.renderer.capture_with(&f, Some(&mut self.ui))
    }

    /// Lets the flame grid catch up with the fire (after building a warm fire, say).
    pub fn settle_flames(&mut self, secs: f32) {
        let f = frame_input(
            &self.view,
            &self.world,
            &self.tune,
            &self.sheet_verts,
            &self.ghosts,
            self.ghost_mesh.as_ref(),
            self.ghost_sheet().is_some(),
            &self.props,
            self.camera,
            self.time,
            self.last_dt,
            self.exposure,
            self.fill,
            self.flame_near,
            self.wave,
            &self.sky,
        );
        self.renderer.warm_fire(&f, secs);
    }

    /// Tells the sound what the fire is doing.
    fn feed_sound(&mut self, events: &[pyrenity_sim::burn::Event]) {
        // Crackle character from what is flaming, weighted by how much.
        let mut sharp = 0.0;
        let mut weight = 0.0;
        for l in &self.world.logs {
            let f = l.cells.iter().filter(|c| c.flame > 0.1).count() as f32;
            sharp += l.wood.params().crackle * f;
            weight += f;
        }
        let sharp = if weight > 0.0 { sharp / weight } else { 0.4 };
        let hiss = events
            .iter()
            .filter_map(|e| match e {
                pyrenity_sim::burn::Event::Hiss { level, .. } => Some(*level),
                _ => None,
            })
            .sum::<f32>()
            .min(1.0);
        if let Ok(mut s) = self.synth.lock() {
            s.set_fire(self.view.fire_power(), hiss, sharp);
            s.waves = self.world.site == pyrenity_sim::site::Site::Beach;
            // Crickets and owls, from dusk.
            s.night = self.world.site == pyrenity_sim::site::Site::Campfire && self.sky.day < 0.5;
            self.wave = s.wave_phase();
            s.hear(events, sharp);
        }
    }

    /// The fire as text, to keep between visits.
    pub fn save_text(&self) -> String {
        pyrenity_sim::save::to_base64(&self.world.save_bytes())
    }

    /// Brings back a kept fire. It has burned on while away for `away` real seconds (at
    /// its time scale, up to six hours of it).
    pub fn load_text(&mut self, text: &str, away: f32) -> Result<(), String> {
        let bytes = pyrenity_sim::save::from_base64(text)?;
        let mut world = pyrenity_sim::World::load_bytes(&bytes)?;
        let catch_up = (away.max(0.0) * world.settings.time_scale).min(6.0 * 3600.0);
        if catch_up > 1.0 {
            world.fast_forward(catch_up);
        }
        world.settle(2.0);
        self.world = world;
        self.sky = render::Sky::at(self.world.settings.time_of_day);
        self.undo.clear();
        self.refresh();
        self.settle_flames(1.5);
        Ok(())
    }

    /// After leaving someone's fire: this device's own comes back, exactly as it was, and
    /// burns on for the `away` seconds since. False if there is none kept here (the page
    /// reloaded while away, say).
    pub fn restore_own(&mut self, away: f32) -> bool {
        let Some(kept) = self.kept.take() else {
            return false;
        };
        let mut world = kept.world;
        let catch_up = (away.max(0.0) * world.settings.time_scale).min(6.0 * 3600.0);
        if catch_up > 1.0 {
            world.fast_forward(catch_up);
        }
        world.settle(2.0);
        self.world = world;
        self.paper.restore(kept.pictures);
        self.build_from = None;
        self.light_from = None;
        self.tending.building = false;
        self.tending.lighting = false;
        self.sky = render::Sky::at(self.world.settings.time_of_day);
        self.undo.clear();
        self.build_undo = 0;
        self.end_action();
        self.rig = None;
        self.follow = None;
        self.watch = None;
        self.refresh();
        self.settle_flames(1.5);
        true
    }

    /// What someone first sees: a cozy oak fire, already burning nicely.
    pub fn start_cozy(&mut self) {
        let _ = self.world.apply(&Command::Build {
            layout: pyrenity_sim::preset::Layout::Classic,
            wood: pyrenity_sim::wood::Wood::Oak,
            warm: Some(1500.0),
        });
        self.refresh();
        self.settle_flames(2.0);
    }

    pub fn status(&self) -> String {
        self.world.summary()
    }
}

/// Fireflies drifting among the trees round the campfire, each blinking on its own.
fn fireflies(m: &mut meshgen::Mesh, time: f32) {
    use pyrenity_sim::rng::hash01;
    let c = pyrenity_sim::site::BED_CENTER;
    for k in 0..36u32 {
        let h = |i: u32| hash01(k, i);
        // Mostly behind the fire and off to the sides, where the view looks.
        let a = std::f32::consts::PI * (1.05 + 0.9 * h(1));
        let r = 1.4 + 2.4 * h(2);
        let speed = 0.05 + 0.08 * h(3);
        let wander = Vec3::new(
            (time * speed + h(4) * 9.0).sin() * 0.5,
            (time * speed * 1.7 + h(5) * 9.0).sin() * 0.25,
            (time * speed * 1.3 + h(6) * 9.0).cos() * 0.5,
        );
        let at = Vec3::new(c.x + a.cos() * r, 0.3 + 0.9 * h(7), c.z + a.sin() * r) + wander
            - Vec3::Y * 0.2 * h(10);
        // A slow blink: on for about half a second every few seconds.
        let period = 2.5 + 3.0 * h(8);
        let t = (time / period + h(9)).fract() * period;
        let on = if t < 0.9 {
            (std::f32::consts::PI * t / 0.9).sin().powi(2)
        } else {
            0.0
        };
        if on > 0.02 {
            m.glow_sphere(at, 0.014, on);
        }
    }
}

fn frame_input<'a>(
    view: &'a View,
    world: &World,
    tune: &Tune,
    sheets: &'a [SheetVertex],
    ghosts: &'a [render::LogInstance],
    ghost_mesh: Option<&'a meshgen::Mesh>,
    ghost_sheet: bool,
    props: &'a meshgen::Mesh,
    camera: Camera,
    time: f32,
    dt: f32,
    exposure: f32,
    fill: f32,
    flame_near: f32,
    wave: f32,
    sky: &render::Sky,
) -> FrameInput<'a> {
    let power = view.fire_power();
    // Indoors it is always evening by the fire.
    let sky = if world.site.outdoors() {
        *sky
    } else {
        render::Sky::at(pyrenity_sim::site::TimeOfDay::Night)
    };
    FrameInput {
        camera,
        time,
        dt,
        lights: view.lights(time).map(|mut l| {
            l.color *= tune.light;
            l
        }),
        ambient: (match world.site {
            pyrenity_sim::site::Site::Hearth => Vec3::new(0.010, 0.011, 0.016),
            // A big dim hall, a little candlelight.
            pyrenity_sim::site::Site::Castle => Vec3::new(0.014, 0.012, 0.011),
            // The sky: moonlight at night.
            pyrenity_sim::site::Site::Campfire | pyrenity_sim::site::Site::Beach => sky.ambient,
        } + Vec3::new(0.42, 0.33, 0.24) * fill)
            * tune.ambient,
        bounce: 0.14 * power * tune.bounce,
        flame: tune.flame,
        bloom: tune.bloom,
        rise: tune.rise,
        fade: tune.fade,
        style: tune.style,
        flame_near,
        wave,
        sky,
        covers: {
            let mut c: Vec<_> = world
                .sheets
                .iter()
                .map(|s| (s.center, s.size.x.max(s.size.y) * 0.5, s.cover()))
                .filter(|c| c.1 > 0.0 && c.2 > 0.0)
                .collect();
            // The most whole first, as the fire shader takes only so many.
            c.sort_by(|a, b| b.2.total_cmp(&a.2));
            c
        },
        fire_power: power,
        logs: &view.instances,
        sheets,
        ghosts,
        ghost_mesh,
        ghost_sheet,
        props: Some(props),
        tool: world.tool,
        marshmallow: world
            .marshmallow
            .map(|m| (m.at, m.toast, m.burning, m.turn)),
        emitters: &view.emitters,
        tongues: &view.tongues,
        occluders: &view.occluders,
        draft: world.air.draft,
        blow: world.air.blow,
        exposure,
    }
}
