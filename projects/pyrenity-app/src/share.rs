//! A shared fire: several devices watching and tending the same fire.
//!
//! Every device runs the whole fire itself. Only what people do to it is sent, as `Op`s,
//! never the fire. The fire is deterministic and steps at a fixed rate, so devices that
//! do the same things at the same steps stay the same, step for step (lockstep).
//!
//! One device hosts: the one that chose to share. Everything done, by anyone, goes to the
//! host, which sets the step it happens at (a little ahead, `LEAD`, so it reaches
//! everyone in time) and sends it to all. The host also says how far it has got, so
//! others never run past what they have heard. Someone joining gets the whole fire as it
//! is (a snapshot) and the changes already on their way. Now and then everyone compares
//! fingerprints of their fire, and a device that has drifted is sent it again.
//!
//! This holds no connections. The page carries the bytes: `take_outbox` says what to send
//! to whom, and `receive` takes what came.

use std::collections::BTreeMap;

use pyrenity_sim::command::Command;
use pyrenity_sim::sheet::SheetKind;
use pyrenity_sim::{MOTION_STEP, World};
use serde::{Deserialize, Serialize};

use crate::App;
use crate::camera::Rig;
use crate::music::Mix;
use crate::paper::Picture;

/// Changes when devices on different versions could not share a fire.
pub const PROTOCOL: u32 = 5;
/// Steps ahead a change is set for, so it reaches everyone before it is due (150 ms).
pub const LEAD: u64 = 9;
/// Steps between fingerprints (two seconds).
const CHECK_EVERY: u64 = 120;
/// Shared photos and notes have picture ids with this bit set, the rest from the step.
pub const SHARED_PICTURE: u32 = 0x8000_0000;
/// Falling this many steps behind the host (half a minute) asks for the fire again.
const TOO_FAR_BEHIND: u64 = 1800;

/// Something done to the fire, the same on every device.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum Op {
    /// A command, kept as a step to undo.
    Do(Command),
    /// A command that is not a step of its own to undo (pausing while building, say).
    Quiet(Command),
    /// A photo or note tossed in: its picture goes with it.
    Sheet {
        cmd: Command,
        picture: Picture,
    },
    Undo,
    StartBuild,
    CancelBuild,
    StartLighting,
    BackToBuild,
    LightAll,
    FinishBuild,
    /// Someone joined (or drifted apart): everyone's physics is rebuilt after this step,
    /// the undo history starts afresh, and the host sends them the fire.
    Join {
        peer: u32,
    },
}

/// Who a message is for. Peers are numbered by the page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum To {
    Everyone,
    Host,
    Peer(u32),
    /// Everyone but this peer (who said it).
    Others(u32),
}

#[derive(Serialize, Deserialize)]
enum Msg {
    /// A guest to the host: may I join?
    Hello { protocol: u32 },
    /// A guest to the host: please do this.
    Ask(Op),
    /// The host to all: do this at step `at`. `seq` orders changes within a step.
    Do { at: u64, seq: u64, op: Op },
    /// The host to all: it has done the steps before `at`, and no change will come for a
    /// step before `at + LEAD`.
    Tick { at: u64 },
    /// A fingerprint of the fire at step `at`.
    Check { at: u64, hash: u64 },
    /// The host to one: the fire, to join with.
    Welcome(Box<Welcome>),
    /// A guest to the host: my fire is no longer the same as yours.
    Apart,
    /// The music changed (not part of the fire, so not in step: the host's latest wins).
    /// `mine` is 0, or the number a guest gave its own change, when the host passes it
    /// back to them (see `Echo`).
    Mix { mix: Mix, mine: u32 },
    /// Someone steered the view (or let it go back to the rug): everyone looks the same
    /// way, so a phone can steer a TV. Not in step either.
    View { view: Option<Rig>, mine: u32 },
    /// The host to one: we can't share (another version).
    Refuse(String),
}

#[derive(Serialize, Deserialize)]
struct Welcome {
    world: Vec<u8>,
    build_from: Option<Vec<u8>>,
    light_from: Option<Vec<u8>>,
    pictures: Vec<(u32, Picture)>,
    next_seq: u64,
    queue: Vec<(u64, u64, Op)>,
    mix: Mix,
}

/// A guest's own changes to something not in step (music, view), so that all end on the
/// host's last. The host passes each change on to everyone, and back to whoever made it.
/// Until a guest hears its own latest back, the host will put it after anything heard in
/// the meantime, so that is skipped.
#[derive(Default)]
struct Echo {
    sent: u32,
    heard: u32,
}

impl Echo {
    /// Numbers a change about to be sent.
    fn next(&mut self) -> u32 {
        self.sent += 1;
        self.sent
    }

    /// Whether to take a change heard (`mine` as sent). Our own coming back is never
    /// taken: it is already here, or something newer is.
    fn take(&mut self, mine: u32) -> bool {
        if mine != 0 {
            self.heard = self.heard.max(mine);
            return false;
        }
        self.heard >= self.sent
    }
}

/// Where sharing is up to, on this device.
pub struct Share {
    pub host: bool,
    /// A guest has the fire (and is in step).
    pub joined: bool,
    /// Changes waiting for their step, by (step, seq).
    queue: BTreeMap<(u64, u64), Op>,
    next_seq: u64,
    /// A guest: the host's latest step heard, and our clock then.
    heard: u64,
    heard_at: f64,
    clock: f64,
    /// The host: real time not yet stepped.
    pending: f32,
    /// Fingerprints by step: the host's, and ours, until compared.
    theirs: BTreeMap<u64, u64>,
    ours: BTreeMap<u64, u64>,
    /// After this step: rebuild physics, and (the host) welcome these peers.
    reset_after: bool,
    welcome: Vec<u32>,
    /// A guest asked to be sent the fire again.
    asked_again: bool,
    outbox: Vec<(To, Vec<u8>)>,
    /// Things to tell the person, for the page to show.
    pub notes: Vec<String>,
    /// Fingerprints compared and found the same, and times this device fell apart.
    pub matched: u32,
    pub apart_count: u32,
    /// The view last sent or heard, and seconds until another may be sent.
    view: Option<Rig>,
    view_wait: f32,
    /// The view was reset here: everyone's goes back too, even if it already looked so
    /// here (close in on paper, which each device does itself).
    pub(crate) view_reset: bool,
    mix_echo: Echo,
    view_echo: Echo,
}

impl Share {
    fn new(host: bool) -> Share {
        Share {
            host,
            joined: host,
            queue: BTreeMap::new(),
            next_seq: 1,
            heard: 0,
            heard_at: 0.0,
            clock: 0.0,
            pending: 0.0,
            theirs: BTreeMap::new(),
            ours: BTreeMap::new(),
            reset_after: false,
            welcome: Vec::new(),
            asked_again: false,
            outbox: Vec::new(),
            notes: Vec::new(),
            matched: 0,
            apart_count: 0,
            view: None,
            view_wait: 0.0,
            view_reset: false,
            mix_echo: Echo::default(),
            view_echo: Echo::default(),
        }
    }

    /// Sends music or a view changed here: a guest to the host, numbered, the host to all.
    fn send_mix(&mut self, mix: Mix) {
        if self.host {
            self.send(To::Everyone, &Msg::Mix { mix, mine: 0 });
        } else if self.joined {
            let mine = self.mix_echo.next();
            self.send(To::Host, &Msg::Mix { mix, mine });
        }
    }

    fn send_view(&mut self, view: Option<Rig>) {
        if self.host {
            self.send(To::Everyone, &Msg::View { view, mine: 0 });
        } else {
            let mine = self.view_echo.next();
            self.send(To::Host, &Msg::View { view, mine });
        }
    }

    fn send(&mut self, to: To, msg: &Msg) {
        let bytes = postcard::to_stdvec(msg).expect("messages always serialize");
        self.outbox.push((to, bytes));
    }

    /// A guest asks to be sent the fire again (once until it comes).
    fn ask_again(&mut self) {
        if !self.asked_again {
            self.asked_again = true;
            self.apart_count += 1;
            self.send(To::Host, &Msg::Apart);
        }
    }

    /// Compares fingerprints both sides have. True if they differ.
    fn apart(&mut self) -> bool {
        let mut apart = false;
        let both: Vec<u64> = self
            .ours
            .keys()
            .filter(|k| self.theirs.contains_key(k))
            .copied()
            .collect();
        for k in &both {
            if self.ours[k] != self.theirs[k] {
                apart = true;
            } else {
                self.matched += 1;
            }
        }
        // Old ones never to be matched go.
        if let Some(&last) = both.last() {
            self.ours.retain(|k, _| *k > last);
            self.theirs.retain(|k, _| *k > last);
        }
        while self.ours.len() > 32 {
            self.ours.pop_first();
        }
        while self.theirs.len() > 32 {
            self.theirs.pop_first();
        }
        apart
    }
}

impl App {
    /// Starts sharing this fire, as its host. Anyone who joins sees and tends it too.
    pub fn share_host(&mut self) {
        let mut s = Share::new(true);
        // Shared pictures are numbered by seq: start past any kept from before.
        s.next_seq = self.paper.last_shared() as u64 + 1;
        self.share = Some(s);
        self.kept = None;
        self.menus.message = Some(("Your fire is shared.".into(), 3.0));
    }

    /// Starts joining someone's fire. Their fire comes once the host answers `share_hello`.
    pub fn share_guest(&mut self) {
        // This device's own fire, exactly as it is, for when they leave (kept through
        // rejoining after a lost link).
        if self.kept.is_none() {
            let world = match (&self.build_from, self.tending.building) {
                (Some(before), true) => before.clone(),
                _ => self.world.clone(),
            };
            self.kept = Some(Box::new(crate::Kept {
                world,
                pictures: self.paper.pictures.clone(),
            }));
        }
        self.end_action();
        self.tending.building = false;
        self.tending.lighting = false;
        self.share = Some(Share::new(false));
    }

    /// A guest has reached the host: asks to join.
    pub fn share_hello(&mut self) {
        if let Some(s) = self.share.as_mut()
            && !s.host
        {
            s.send(To::Host, &Msg::Hello { protocol: PROTOCOL });
        }
    }

    /// Stops sharing. This device keeps the fire as it is.
    pub fn share_stop(&mut self) {
        self.share = None;
    }

    pub fn sharing(&self) -> bool {
        self.share.is_some()
    }

    /// What to send, and to whom.
    pub fn share_take_outbox(&mut self) -> Vec<(To, Vec<u8>)> {
        self.share
            .as_mut()
            .map(|s| std::mem::take(&mut s.outbox))
            .unwrap_or_default()
    }

    /// Things to tell the person.
    pub fn share_take_notes(&mut self) -> Vec<String> {
        self.share
            .as_mut()
            .map(|s| std::mem::take(&mut s.notes))
            .unwrap_or_default()
    }

    /// Does a change: right away when not sharing, else through the host, at its step.
    pub fn exec(&mut self, op: Op) -> Result<(), String> {
        let Some(s) = self.share.as_mut() else {
            return self.run_op(op, 0);
        };
        if s.host {
            let at = self.world.steps + LEAD;
            let seq = s.next_seq;
            s.next_seq += 1;
            s.send(
                To::Everyone,
                &Msg::Do {
                    at,
                    seq,
                    op: op.clone(),
                },
            );
            s.queue.insert((at, seq), op);
        } else if s.joined {
            s.send(To::Host, &Msg::Ask(op));
        } else {
            self.menus.message = Some(("Still joining the fire...".into(), 2.0));
        }
        Ok(())
    }

    /// Someone here changed the music: everyone else hears it too.
    pub fn mix_changed(&mut self) {
        let Some(s) = self.share.as_mut() else {
            return;
        };
        let Some(mix) = self.synth.lock().ok().map(|m| m.music.mix()) else {
            return;
        };
        s.send_mix(mix);
    }

    /// Each frame: if the view was steered here, everyone else looks that way too (at most
    /// 20 times a second). Views that follow paper or salt are not sent: every device
    /// does those itself.
    pub(crate) fn share_view(&mut self, dt: f32) {
        let Some(s) = self.share.as_mut() else {
            return;
        };
        s.view_wait -= dt;
        if s.view_reset && s.joined {
            s.view_reset = false;
            s.view = None;
            s.view_wait = 0.05;
            s.send_view(None);
            return;
        }
        if self.follow.is_some()
            || self.watch.is_some()
            || self.camera_hold
            || self.rig == s.view
            || s.view_wait > 0.0
            || !s.joined
        {
            return;
        }
        s.view = self.rig;
        s.view_wait = 0.05;
        s.send_view(self.rig);
    }

    fn play_mix(&mut self, mix: &Mix) {
        if let Ok(mut m) = self.synth.lock() {
            m.music.set_mix(mix);
        }
    }

    /// The op for a command, with the picture of a photo or note when shared.
    pub(crate) fn op_for(&self, cmd: &Command) -> Op {
        if self.share.is_some()
            && let Command::AddSheet { kind, .. } = cmd
        {
            let (SheetKind::Photo { image } | SheetKind::Note { note: image }) = *kind;
            if let Some(picture) = self.paper.pictures.get(&image) {
                return Op::Sheet {
                    cmd: cmd.clone(),
                    picture: picture.clone(),
                };
            }
        }
        Op::Do(cmd.clone())
    }

    /// Carries out a change, the same on every device. `seq` is its place in the shared
    /// order (0 when not shared).
    pub(crate) fn run_op(&mut self, op: Op, seq: u64) -> Result<(), String> {
        match op {
            Op::Do(cmd) => {
                self.apply_now(&cmd)?;
                self.after(&cmd);
            }
            Op::Quiet(cmd) => self.world.apply(&cmd)?,
            Op::Sheet { mut cmd, picture } => {
                let id = SHARED_PICTURE | (seq as u32 & !SHARED_PICTURE);
                self.paper.insert_picture(id, picture);
                if let Command::AddSheet { kind, .. } = &mut cmd {
                    *kind = match *kind {
                        SheetKind::Photo { .. } => SheetKind::Photo { image: id },
                        SheetKind::Note { .. } => SheetKind::Note { note: id },
                    };
                }
                self.apply_now(&cmd)?;
                self.after(&cmd);
            }
            Op::Undo => self.undo_now(),
            Op::StartBuild => self.start_build_now(),
            Op::CancelBuild => self.cancel_build_now(),
            Op::StartLighting => self.light_from = Some(self.world.clone()),
            Op::BackToBuild => self.back_to_build_now(),
            Op::LightAll => self.light_all_now(),
            Op::FinishBuild => self.finish_build_now(),
            Op::Join { peer } => {
                self.undo.clear();
                self.build_undo = 0;
                if let Some(s) = self.share.as_mut() {
                    s.reset_after = true;
                    if s.host {
                        s.welcome.push(peer);
                    }
                }
            }
        }
        Ok(())
    }

    /// What everyone sees after a change: close in on paper tossed in, a burst of salt.
    fn after(&mut self, cmd: &Command) {
        match *cmd {
            Command::AddSheet { .. } => {
                self.rig = None;
                self.follow = self.world.sheets.last().map(|s| s.id);
            }
            Command::Sprinkle { salt, at } => self.salt_burst(salt, at),
            // A warm fire built elsewhere: let the flames catch up here too.
            Command::Build { warm: Some(_), .. } if self.share.is_some() => {
                self.view.update(&self.world);
                self.settle_flames(1.0);
            }
            _ => {}
        }
    }

    /// Takes a message from peer `from` (for a guest, always the host).
    pub fn share_receive(&mut self, from: u32, bytes: &[u8]) {
        let Ok(msg) = postcard::from_bytes::<Msg>(bytes) else {
            return;
        };
        let Some(s) = self.share.as_mut() else {
            return;
        };
        match msg {
            Msg::Hello { protocol } if s.host => {
                if protocol == PROTOCOL {
                    let _ = self.exec(Op::Join { peer: from });
                } else {
                    s.send(
                        To::Peer(from),
                        &Msg::Refuse("This fire is on another version. Reload both pages.".into()),
                    );
                }
            }
            Msg::Ask(op) if s.host => {
                // Joining is the host's to decide, a picture must be whole, and numbers
                // in reason (one huge one could stall every device).
                let ok = match &op {
                    Op::Join { .. } => false,
                    Op::Sheet { cmd, picture } => picture.valid() && cmd.sane(),
                    Op::Do(cmd) | Op::Quiet(cmd) => cmd.sane(),
                    _ => true,
                };
                if ok {
                    let _ = self.exec(op);
                }
            }
            Msg::Apart if s.host => {
                let _ = self.exec(Op::Join { peer: from });
            }
            Msg::Check { at, hash } if !s.host => {
                s.theirs.insert(at, hash);
                if s.apart() {
                    s.ask_again();
                }
            }
            Msg::Do { at, seq, op } if !s.host => {
                if !s.joined || seq < s.next_seq {
                    return;
                }
                s.next_seq = seq + 1;
                if at < self.world.steps {
                    // Too late to do in step: ask for the fire again.
                    s.ask_again();
                    return;
                }
                s.queue.insert((at, seq), op);
            }
            Msg::Tick { at } if !s.host => {
                if at >= s.heard {
                    s.heard = at;
                    s.heard_at = s.clock;
                }
            }
            Msg::Mix { mix, mine } => {
                if s.host {
                    // Everyone ends on the host's last: back to the guest too.
                    s.send(
                        To::Peer(from),
                        &Msg::Mix {
                            mix: mix.clone(),
                            mine,
                        },
                    );
                    s.send(
                        To::Others(from),
                        &Msg::Mix {
                            mix: mix.clone(),
                            mine: 0,
                        },
                    );
                } else if !s.mix_echo.take(mine) {
                    return;
                }
                self.play_mix(&mix);
            }
            Msg::View { view, mine } => {
                // A view that would break the camera is let go.
                if view.is_some_and(|v| !v.sane()) {
                    return;
                }
                if s.host {
                    s.send(To::Peer(from), &Msg::View { view, mine });
                    s.send(To::Others(from), &Msg::View { view, mine: 0 });
                } else if !s.view_echo.take(mine) {
                    return;
                }
                s.view = view;
                self.rig = view;
                self.follow = None;
                self.watch = None;
            }
            Msg::Welcome(w) if !s.host => self.welcomed(*w),
            Msg::Refuse(why) if !s.host => s.notes.push(why),
            _ => {}
        }
    }

    /// A guest takes the host's fire.
    fn welcomed(&mut self, w: Welcome) {
        let load = |b: &[u8]| World::from_snapshot(b);
        let Ok(world) = load(&w.world) else {
            return;
        };
        self.build_from = w.build_from.as_deref().and_then(|b| load(b).ok());
        self.light_from = w.light_from.as_deref().and_then(|b| load(b).ok());
        for (id, p) in w.pictures {
            self.paper.insert_picture(id, p);
        }
        self.world = world;
        self.sky = crate::render::Sky::at(self.world.settings.time_of_day);
        self.play_mix(&w.mix);
        self.undo.clear();
        self.build_undo = 0;
        self.end_action();
        self.rig = None;
        self.follow = None;
        let steps = self.world.steps;
        if let Some(s) = self.share.as_mut() {
            s.queue = w
                .queue
                .into_iter()
                .map(|(at, seq, op)| ((at, seq), op))
                .collect();
            s.next_seq = w.next_seq;
            s.joined = true;
            s.asked_again = false;
            s.heard = steps;
            s.heard_at = s.clock;
            s.reset_after = false;
            s.ours.clear();
            s.theirs.clear();
            s.view = None;
            // Anything of ours not heard back by now never will be.
            s.mix_echo.heard = s.mix_echo.sent;
            s.view_echo.heard = s.view_echo.sent;
        }
        self.refresh();
        self.settle_flames(1.0);
        self.menus.message = Some(("You're at a shared fire.".into(), 3.0));
    }

    /// The host sends the fire to someone joining (right after a step, physics rebuilt).
    fn send_welcome(&mut self, peers: Vec<u32>) {
        let snap = |w: &World| w.snapshot_bytes();
        let mut pictures = Vec::new();
        let worlds = [
            Some(&self.world),
            self.build_from.as_ref(),
            self.light_from.as_ref(),
        ];
        for w in worlds.into_iter().flatten() {
            for sheet in &w.sheets {
                let (SheetKind::Photo { image } | SheetKind::Note { note: image }) = sheet.kind;
                if let Some(p) = self.paper.pictures.get(&image)
                    && !pictures.iter().any(|(id, _)| *id == image)
                {
                    pictures.push((image, p.clone()));
                }
            }
        }
        let mix = self.synth.lock().ok().map(|m| m.music.mix());
        let Some(s) = self.share.as_mut() else {
            return;
        };
        let Some(mix) = mix else {
            return;
        };
        let welcome = Welcome {
            world: snap(&self.world),
            build_from: self.build_from.as_ref().map(snap),
            light_from: self.light_from.as_ref().map(snap),
            pictures,
            next_seq: s.next_seq,
            queue: s
                .queue
                .iter()
                .map(|(&(at, seq), op)| (at, seq, op.clone()))
                .collect(),
            mix,
        };
        let msg = Msg::Welcome(Box::new(welcome));
        // And the way everyone is looking.
        let view = Msg::View {
            view: s.view,
            mine: 0,
        };
        for p in peers {
            s.send(To::Peer(p), &msg);
            s.send(To::Peer(p), &view);
        }
    }

    /// Steps the fire while sharing, as far as it may go this frame. Returns burn ticks.
    pub(crate) fn share_advance(&mut self, dt: f32) -> u32 {
        let Some(s) = self.share.as_mut() else {
            return 0;
        };
        s.clock += dt as f64;
        let (todo, cap) = if s.host {
            s.pending += dt.min(1.0);
            let n = (s.pending / MOTION_STEP) as u64;
            s.pending -= n as f32 * MOTION_STEP;
            (n, 60)
        } else if s.joined {
            // Keep up with where the host must be now, never past what has been heard.
            let est = s.heard + ((s.clock - s.heard_at) / MOTION_STEP as f64) as u64;
            let goal = est.min(s.heard + LEAD);
            let behind = goal.saturating_sub(self.world.steps);
            if est.saturating_sub(self.world.steps) > TOO_FAR_BEHIND {
                s.ask_again();
            }
            // Catch up quickly when behind (a tab that was away), smoothly otherwise.
            (behind, if behind > 6 { 30 } else { 2 })
        } else {
            return 0;
        };
        let mut ticks = 0;
        for _ in 0..todo.min(cap) {
            if self.share_step() {
                ticks += 1;
            }
        }
        if let Some(s) = self.share.as_mut()
            && s.host
            && todo > 0
        {
            let at = self.world.steps;
            s.send(To::Everyone, &Msg::Tick { at });
        }
        ticks
    }

    /// One shared step: the changes due now, in order, then the step itself.
    fn share_step(&mut self) -> bool {
        let now = self.world.steps;
        loop {
            let next = self
                .share
                .as_mut()
                .and_then(|s| match s.queue.first_key_value() {
                    Some((&(at, _), _)) if at <= now => s.queue.pop_first(),
                    _ => None,
                });
            let Some(((_, seq), op)) = next else { break };
            let _ = self.run_op(op, seq);
        }
        let burned = self.world.step();
        let Some(s) = self.share.as_mut() else {
            return burned;
        };
        if s.reset_after {
            s.reset_after = false;
            self.world.reset_physics();
            let peers = std::mem::take(&mut s.welcome);
            if !peers.is_empty() {
                self.send_welcome(peers);
            }
        }
        let at = self.world.steps;
        if at.is_multiple_of(CHECK_EVERY) {
            let hash = self.world.state_hash();
            if let Some(s) = self.share.as_mut() {
                if s.host {
                    s.send(To::Everyone, &Msg::Check { at, hash });
                } else {
                    s.ours.insert(at, hash);
                    if s.apart() {
                        s.ask_again();
                    }
                }
            }
        }
        burned
    }
}
