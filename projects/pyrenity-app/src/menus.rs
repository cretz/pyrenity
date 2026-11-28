//! What the interface offers. Watching, it is a dock of round buttons that appears when
//! wanted. Doing something, the panels get out of the way: the fire fills the screen with
//! the ghost in it, a small strip of choices at the top and the buttons to go ahead at
//! the bottom. Building a fire from nothing has its own bar.

use glam::Vec2;
use pyrenity_sim::command::Command;
use pyrenity_sim::log::Shape;
use pyrenity_sim::preset::Layout;
use pyrenity_sim::tinder::TinderKind;
use pyrenity_sim::treats::Salt;
use pyrenity_sim::wood::Wood;

use crate::App;
use crate::tend::Action;
use crate::ui::{Icon, Rect, colors, id};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Panel {
    None,
    Fire,
    Tend,
    Music,
    Settings,
}

/// Something only the host can do.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HostRequest {
    /// Let the person pick one of their photos.
    PickPhoto,
    /// Let the person write a note to burn.
    WriteNote,
    /// Go full screen, or back.
    FullScreen,
}

pub struct Menus {
    pub panel: Panel,
    /// The layout and wood for building from a layout.
    pub layout: Layout,
    pub wood: Wood,
    pub requests: Vec<HostRequest>,
    /// Seconds of bellows left.
    pub bellows: f32,
    /// Quality picked by hand, or None for automatic.
    pub quality: Option<u32>,
    /// Sleep timer: seconds left.
    pub sleep: Option<f32>,
    /// A short message shown for a while: text and seconds left.
    pub message: Option<(String, f32)>,
    /// The music is fading out for the night.
    pub fading: bool,
    /// Smoothed frame time, and seconds since quality last changed.
    pub frame_avg: f32,
    pub since_change: f32,
}

impl Default for Menus {
    fn default() -> Menus {
        Menus {
            panel: Panel::None,
            layout: Layout::Teepee,
            wood: Wood::Oak,
            requests: Vec::new(),
            bellows: 0.0,
            quality: None,
            sleep: None,
            message: None,
            fading: false,
            frame_avg: 1.0 / 60.0,
            since_change: 0.0,
        }
    }
}

/// One-tap fires: a name, a layout, a wood.
const QUICK: [(&str, Layout, Wood); 5] = [
    ("Cozy oak", Layout::Classic, Wood::Oak),
    ("Crackling pine", Layout::Teepee, Wood::Pine),
    ("Birch glow", Layout::Cabin, Wood::Birch),
    ("Sweet cherry", Layout::LeanTo, Wood::Cherry),
    ("Sea driftwood", Layout::Star, Wood::Driftwood),
];

fn title_case(s: &str) -> String {
    let mut c = s.chars();
    match c.next() {
        Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
        None => String::new(),
    }
}

fn strings(v: &[&str]) -> Vec<String> {
    v.iter().map(|s| s.to_string()).collect()
}

/// A tile in the tend panel: what it does, its icon and label.
struct TileDef {
    action: TileAction,
    icon: Icon,
    label: &'static str,
}

#[derive(Clone, Copy)]
enum TileAction {
    Do(Action),
    Photo,
    Note,
}

const TEND_TILES: [(&str, &[TileDef]); 4] = [
    (
        "Tend",
        &[
            TileDef {
                action: TileAction::Do(Action::Poke),
                icon: Icon::Poker,
                label: "Poke",
            },
            TileDef {
                action: TileAction::Do(Action::Roll),
                icon: Icon::Turn,
                label: "Turn over",
            },
            TileDef {
                action: TileAction::Do(Action::Move),
                icon: Icon::Move,
                label: "Move",
            },
            TileDef {
                action: TileAction::Do(Action::TakeOut),
                icon: Icon::Out,
                label: "Take out",
            },
        ],
    ),
    (
        "Add",
        &[
            TileDef {
                action: TileAction::Do(Action::AddLog),
                icon: Icon::Log,
                label: "A log",
            },
            TileDef {
                action: TileAction::Do(Action::Kindling),
                icon: Icon::Kindling,
                label: "Kindling",
            },
            TileDef {
                action: TileAction::Do(Action::Tinder),
                icon: Icon::Tinder,
                label: "Tinder",
            },
        ],
    ),
    (
        "Light and air",
        &[
            TileDef {
                action: TileAction::Do(Action::Match),
                icon: Icon::Match,
                label: "Match",
            },
            TileDef {
                action: TileAction::Do(Action::Bellows),
                icon: Icon::Bellows,
                label: "Bellows",
            },
        ],
    ),
    (
        "Fun",
        &[
            TileDef {
                action: TileAction::Photo,
                icon: Icon::Photo,
                label: "A photo",
            },
            TileDef {
                action: TileAction::Note,
                icon: Icon::Paper,
                label: "A note",
            },
            TileDef {
                action: TileAction::Do(Action::Salt),
                icon: Icon::Sparkle,
                label: "Salt",
            },
            TileDef {
                action: TileAction::Do(Action::Marshmallow),
                icon: Icon::Marshmallow,
                label: "Marshmallow",
            },
        ],
    ),
];

impl App {
    /// Draws the interface for this frame and acts on what was tapped.
    pub fn draw_ui(&mut self, dt: f32) {
        let size = Vec2::new(self.renderer.size().0 as f32, self.renderer.size().1 as f32);
        let placing = self.tending.action.is_some();
        let building = self.tending.building;
        let want = placing
            || building
            || self.follow.is_some()
            || self.menus.panel != Panel::None
            || self.ui.idle < 4.0;
        self.ui.begin(size, self.ui_scale, dt, want);
        if self.ui.shown > 0.0 {
            if placing {
                self.draw_place(size);
            } else if building {
                self.draw_build(size);
            } else {
                self.draw_dock(size);
                match self.menus.panel {
                    Panel::None => self.draw_revive(size),
                    Panel::Fire => self.draw_fire_panel(size),
                    Panel::Tend => self.draw_tend_panel(size),
                    Panel::Music => self.draw_music_panel(size),
                    Panel::Settings => self.draw_settings_panel(size),
                }
                self.draw_corner(size);
            }
            if self.follow.is_some() {
                let w = self.ui.px(190.0);
                let r = Rect::new((size.x - w) * 0.5, self.ui.px(16.0), w, self.ui.px(40.0));
                if self
                    .ui
                    .button(id("leave close", 0), r, "Back to the fire", None, false)
                {
                    self.reset_view();
                }
            }
        }
        // A message, top center, even while the rest is hidden.
        if let Some((text, left)) = self.menus.message.clone() {
            let fade = (left / 0.6).min(1.0);
            let max_w = size.x - self.ui.px(32.0);
            let w = (self.ui.text_width(&text, 15.0) + self.ui.px(40.0)).min(max_w);
            let y = if placing {
                self.ui.px(150.0)
            } else {
                self.ui.px(64.0)
            };
            let r = Rect::new((size.x - w) * 0.5, y, w, self.ui.px(44.0));
            let keep = self.ui.shown;
            self.ui.shown = fade;
            self.ui.card(r);
            self.ui.text_centered(r, 15.0, colors::TEXT, &text);
            self.ui.shown = keep;
        }
        self.ui.end();
        self.tick_menus(dt);
    }

    fn tick_menus(&mut self, dt: f32) {
        if self.menus.bellows > 0.0 {
            self.menus.bellows -= dt;
            if self.menus.bellows <= 0.0 {
                let _ = self.world.apply(&Command::BellowsStop);
            }
        }
        if let Some((_, left)) = &mut self.menus.message {
            *left -= dt;
            if *left <= 0.0 {
                self.menus.message = None;
            }
        }
        if let Some(left) = &mut self.menus.sleep {
            *left -= dt;
            if *left <= 0.0 {
                // Time for bed: stop tending and let it burn down, music fading out.
                self.menus.sleep = None;
                let _ = self.world.apply(&Command::AutoTend { on: false });
                self.menus.fading = true;
            }
        }
        if self.menus.fading
            && let Ok(mut s) = self.synth.lock()
        {
            s.music_volume = (s.music_volume - dt / 60.0).max(0.0);
            if s.music_volume <= 0.0 {
                self.menus.fading = false;
            }
        }
        if let Ok(mut s) = self.synth.lock() {
            s.time_scale = self.world.settings.time_scale;
        }
        // Picture quality on its own: step down when frames come slowly, back up when
        // there is room.
        if self.menus.quality.is_none() && dt > 0.0 {
            self.menus.frame_avg += (dt - self.menus.frame_avg) * 0.02;
            self.menus.since_change += dt;
            let tier = self.renderer.quality.tier;
            if self.menus.since_change > 4.0 {
                if self.menus.frame_avg > 1.0 / 38.0 && tier > 0 {
                    self.set_quality(tier - 1);
                    self.menus.since_change = 0.0;
                } else if self.menus.frame_avg < 1.0 / 58.0
                    && tier < 2
                    && self.menus.since_change > 30.0
                {
                    self.set_quality(tier + 1);
                    self.menus.since_change = 0.0;
                }
            }
        }
    }

    fn dock_y(&self, size: Vec2) -> f32 {
        size.y - self.ui.px(62.0)
    }

    fn draw_dock(&mut self, size: Vec2) {
        let r = self.ui.px(26.0);
        let gap = self.ui.px(80.0).min(size.x / 5.5);
        let y = self.dock_y(size);
        let items: [(Icon, &str, Option<Panel>); 5] = [
            (Icon::Flame, "New fire", Some(Panel::Fire)),
            (Icon::Poker, "Tend", Some(Panel::Tend)),
            (Icon::Music, "Music", Some(Panel::Music)),
            (Icon::Gear, "Settings", Some(Panel::Settings)),
            (Icon::Undo, "Undo", None),
        ];
        let x0 = size.x * 0.5 - gap * (items.len() as f32 - 1.0) * 0.5;
        for (k, (icon, label, panel)) in items.into_iter().enumerate() {
            let c = Vec2::new(x0 + gap * k as f32, y);
            let lit = panel.is_some_and(|p| p == self.menus.panel);
            if self
                .ui
                .round_button(id("dock", k as u32), c, r, icon, label, lit)
            {
                match panel {
                    Some(p) => {
                        self.menus.panel = if self.menus.panel == p {
                            Panel::None
                        } else {
                            p
                        };
                    }
                    None => {
                        if !self.undo() {
                            self.menus.message = Some(("Nothing to undo.".into(), 2.0));
                        }
                    }
                }
            }
        }
    }

    /// Small buttons in the top corner: full screen, and back to the usual view.
    fn draw_corner(&mut self, size: Vec2) {
        let r = self.ui.px(20.0);
        let mut c = Vec2::new(size.x - self.ui.px(32.0), self.ui.px(32.0));
        if self.ui.icon_button(id("corner", 0), c, r, Icon::FullScreen) {
            self.menus.requests.push(HostRequest::FullScreen);
        }
        if self.rig.is_some() && self.follow.is_none() {
            c.x -= self.ui.px(50.0);
            if self.ui.icon_button(id("corner", 1), c, r, Icon::Home) {
                self.reset_view();
            }
        }
    }

    /// A dying fire: an easy way to bring it back, just above the dock.
    fn draw_revive(&mut self, size: Vec2) {
        if !self.world.needs_revive() || self.busy() {
            return;
        }
        let w = self.ui.px(210.0);
        let r = Rect::new(
            (size.x - w) * 0.5,
            self.dock_y(size) - self.ui.px(96.0),
            w,
            self.ui.px(44.0),
        );
        if self.ui.button(
            id("revive", 0),
            r,
            "Revive the fire",
            Some(Icon::Flame),
            true,
        ) {
            let _ = self.apply(&Command::Revive);
        }
    }

    /// The panel's card, above the dock. Returns the inner area to fill.
    fn panel_card(&mut self, size: Vec2, height_pt: f32, title: &str) -> Rect {
        let w = self.ui.px(560.0).min(size.x - self.ui.px(20.0));
        let bottom = self.dock_y(size) - self.ui.px(44.0);
        let h = self.ui.px(height_pt).min(bottom - self.ui.px(10.0));
        let r = Rect::new((size.x - w) * 0.5, bottom - h, w, h);
        self.ui.card(r);
        let pad = self.ui.px(16.0);
        self.ui.text(
            Vec2::new(r.x + pad, r.y + pad * 0.8),
            18.0,
            colors::TEXT,
            title,
        );
        let close = self.ui.px(16.0);
        let cc = Vec2::new(r.x + r.w - pad - close * 0.3, r.y + pad * 0.8 + close * 0.6);
        let cr = Rect::new(cc.x - close, cc.y - close, close * 2.0, close * 2.0);
        if self.ui.chip(id("close", 0), cr, "", false) {
            self.menus.panel = Panel::None;
        }
        self.ui
            .icon(cr.shrink(close * 0.6), Icon::Close, colors::TEXT_DIM);
        Rect::new(
            r.x + pad,
            r.y + pad * 0.8 + self.ui.px(34.0),
            r.w - pad * 2.0,
            r.h - pad * 1.6 - self.ui.px(34.0),
        )
    }

    /// Lays chips out in rows. Returns the y after them and which was tapped.
    fn chip_rows(
        &mut self,
        area: Rect,
        y: f32,
        name: &str,
        labels: &[String],
        selected: Option<usize>,
    ) -> (f32, Option<usize>) {
        let h = self.ui.px(32.0);
        let gap = self.ui.px(7.0);
        let mut x = area.x;
        let mut y = y;
        let mut hit = None;
        for (k, label) in labels.iter().enumerate() {
            let w = self.ui.text_width(label, 14.0) + self.ui.px(26.0);
            if x + w > area.x + area.w && x > area.x {
                x = area.x;
                y += h + gap;
            }
            if self.ui.chip(
                id(name, k as u32),
                Rect::new(x, y, w, h),
                label,
                selected == Some(k),
            ) {
                hit = Some(k);
            }
            x += w + gap;
        }
        (y + h + gap, hit)
    }

    /// How tall chip rows will be, in points, for a width in pixels.
    fn chip_rows_height(&mut self, width: f32, labels: &[String]) -> f32 {
        let gap = self.ui.px(7.0);
        let mut x = 0.0;
        let mut rows = 1.0;
        for label in labels {
            let w = self.ui.text_width(label, 14.0) + self.ui.px(26.0);
            if x + w > width && x > 0.0 {
                x = 0.0;
                rows += 1.0;
            }
            x += w + gap;
        }
        rows * 39.0
    }

    /// A labeled group of choices, one of which is picked: the label on its own line.
    fn choice_group(
        &mut self,
        area: Rect,
        y: f32,
        label: &str,
        name: &str,
        labels: &[String],
        selected: Option<usize>,
    ) -> (f32, Option<usize>) {
        self.ui
            .text(Vec2::new(area.x, y), 12.5, colors::TEXT_DIM, label);
        self.chip_rows(area, y + self.ui.px(19.0), name, labels, selected)
    }

    fn draw_fire_panel(&mut self, size: Vec2) {
        let w = self.ui.px(560.0).min(size.x - self.ui.px(20.0)) - self.ui.px(32.0);
        let quick: Vec<String> = QUICK.iter().map(|q| q.0.to_string()).collect();
        let sites: Vec<String> = pyrenity_sim::site::Site::ALL
            .iter()
            .map(|s| s.label().to_string())
            .collect();
        let h =
            34.0 + 19.0 + 39.0 + 8.0 + 56.0 + 30.0 + self.chip_rows_height(w, &quick) + 56.0 + 20.0;
        let area = self.panel_card(size, h, "A new fire");
        let mut y = area.y;
        let sel = pyrenity_sim::site::Site::ALL
            .iter()
            .position(|s| *s == self.world.site);
        let (ny, hit) = self.choice_group(area, y, "Where", "site", &sites, sel);
        if let Some(k) = hit {
            let site = pyrenity_sim::site::Site::ALL[k];
            if site != self.world.site {
                // Somewhere new, with a fire already going there.
                self.run_heavy(
                    vec![
                        Command::SetSite { site },
                        Command::Build {
                            layout: Layout::Classic,
                            wood: Wood::Oak,
                            warm: Some(1200.0),
                        },
                    ],
                    2.0,
                );
                self.menus.panel = Panel::None;
            }
        }
        y = ny + self.ui.px(8.0);
        let bh = self.ui.px(48.0);
        if self.ui.button(
            id("build new", 0),
            Rect::new(area.x, y, area.w, bh),
            "Build your own fire",
            Some(Icon::Build),
            true,
        ) {
            let _ = self.apply(&Command::Clear);
            self.reset_view();
            self.tending.building = true;
            self.menus.panel = Panel::None;
        }
        y += bh + self.ui.px(12.0);
        self.ui.text(
            Vec2::new(area.x, y),
            12.5,
            colors::TEXT_DIM,
            "Or start one already burning:",
        );
        y += self.ui.px(20.0);
        let (ny, hit) = self.chip_rows(area, y, "quick", &quick, None);
        y = ny + self.ui.px(6.0);
        if let Some(k) = hit {
            let (_, layout, wood) = QUICK[k];
            self.run_heavy(
                vec![
                    Command::Clear,
                    Command::Build {
                        layout,
                        wood,
                        warm: Some(1200.0),
                    },
                ],
                2.0,
            );
            self.menus.panel = Panel::None;
        }
        if self.ui.button(
            id("sweep", 0),
            Rect::new(area.x, y, area.w, self.ui.px(40.0)),
            "Sweep out the fireplace",
            None,
            false,
        ) {
            let _ = self.apply(&Command::Clear);
        }
    }

    /// Tiles in a grid: returns the y after them and which tile was tapped.
    fn tile_grid(
        &mut self,
        area: Rect,
        y: f32,
        name: &str,
        tiles: &[TileDef],
        cols: usize,
    ) -> (f32, Option<usize>) {
        let gap = self.ui.px(8.0);
        let w = (area.w - gap * (cols as f32 - 1.0)) / cols as f32;
        let h = self.ui.px(62.0);
        let mut hit = None;
        for (k, t) in tiles.iter().enumerate() {
            let (cx, cy) = (k % cols, k / cols);
            let r = Rect::new(
                area.x + cx as f32 * (w + gap),
                y + cy as f32 * (h + gap),
                w,
                h,
            );
            let (enabled, label) = self.tile_state(t);
            if self
                .ui
                .tile(id(name, k as u32), r, t.icon, label, false, enabled)
            {
                hit = Some(k);
            }
        }
        let rows = tiles.len().div_ceil(cols);
        (y + rows as f32 * (h + gap), hit)
    }

    /// Whether a tile can be used now, and its label (which says why not, if not).
    fn tile_state(&self, t: &TileDef) -> (bool, &'static str) {
        let no_logs = self.world.logs.is_empty();
        match t.action {
            TileAction::Do(Action::AddLog | Action::Kindling)
                if !crate::tend::room_for_log(&self.world) =>
            {
                (false, "Fire's full")
            }
            TileAction::Do(Action::Poke | Action::Roll | Action::Move | Action::TakeOut)
                if no_logs =>
            {
                (false, t.label)
            }
            _ => (true, t.label),
        }
    }

    fn tend_cols(&self, width: f32) -> usize {
        ((width / self.ui.px(84.0)) as usize).clamp(3, 6)
    }

    fn draw_tend_panel(&mut self, size: Vec2) {
        let w = self.ui.px(560.0).min(size.x - self.ui.px(20.0)) - self.ui.px(32.0);
        let cols = self.tend_cols(w);
        let mut h = 34.0 + 20.0 + 44.0;
        for (_, tiles) in TEND_TILES.iter() {
            h += 20.0 + tiles.len().div_ceil(cols) as f32 * 70.0 + 4.0;
        }
        let area = self.panel_card(size, h, "Tend the fire");
        let mut y = area.y;
        let mut chosen = None;
        for (k, (label, tiles)) in TEND_TILES.iter().enumerate() {
            self.ui
                .text(Vec2::new(area.x, y), 12.5, colors::TEXT_DIM, label);
            y += self.ui.px(20.0);
            let (ny, hit) = self.tile_grid(area, y, &format!("tend {k}"), tiles, cols);
            if let Some(i) = hit {
                chosen = Some(tiles[i].action);
            }
            y = ny + self.ui.px(4.0);
        }
        // The damper: how freely air goes up the chimney.
        self.ui.text(
            Vec2::new(area.x, y + self.ui.px(7.0)),
            13.5,
            colors::TEXT,
            "Damper",
        );
        let lw = self.ui.px(80.0);
        let draft = self.world.air.draft;
        if let Some(v) = self.ui.slider(
            id("damper", 0),
            Rect::new(
                area.x + lw,
                y,
                area.w - lw - self.ui.px(10.0),
                self.ui.px(30.0),
            ),
            draft,
        ) {
            self.world.air.draft = v;
        }
        match chosen {
            Some(TileAction::Do(a)) => {
                self.menus.panel = Panel::None;
                self.begin(a);
            }
            Some(TileAction::Photo) => {
                self.menus.requests.push(HostRequest::PickPhoto);
                self.menus.panel = Panel::None;
            }
            Some(TileAction::Note) => {
                self.menus.requests.push(HostRequest::WriteNote);
                self.menus.panel = Panel::None;
            }
            None => {}
        }
    }

    /// Doing something: a small strip of choices at the top, the fire and its ghost
    /// filling the screen, and the buttons to go ahead at the bottom.
    fn draw_place(&mut self, size: Vec2) {
        let Some(action) = self.tending.action else {
            return;
        };
        let roasting = action == Action::Marshmallow && self.world.marshmallow.is_some();
        // Top strip.
        let w = self.ui.px(540.0).min(size.x - self.ui.px(16.0));
        let inner = w - self.ui.px(28.0);
        let options = self.place_options(action, inner);
        let h = self.ui.px(58.0) + options;
        let top = Rect::new((size.x - w) * 0.5, self.ui.px(10.0), w, h);
        self.ui.card(top);
        let pad = self.ui.px(14.0);
        let area = Rect::new(top.x + pad, top.y + pad * 0.7, inner, h - pad);
        self.ui.text(
            Vec2::new(area.x, area.y),
            16.0,
            colors::TEXT,
            action.title(),
        );
        let hint = if roasting {
            match self.world.marshmallow {
                Some(m) if m.burning > 0.0 => "It's on fire! Enjoy it or drop it.",
                Some(m) if m.toast > 0.45 => "Golden brown and gooey. Perfect now.",
                Some(m) if m.toast > 0.15 => "Toasting nicely. Drag it to move it.",
                _ => "Warming up. Closer to the coals toasts faster.",
            }
        } else {
            action.hint()
        };
        self.ui.text(
            Vec2::new(area.x, area.y + self.ui.px(22.0)),
            12.5,
            colors::TEXT_DIM,
            hint,
        );
        let y = area.y + self.ui.px(46.0);
        self.draw_place_options(action, area, y);

        // Bottom bar.
        let bh = self.ui.px(50.0);
        let gap = self.ui.px(10.0);
        let bw = self.ui.px(560.0).min(size.x - self.ui.px(20.0));
        let x0 = (size.x - bw) * 0.5;
        let y = size.y - bh - self.ui.px(22.0);
        let turn = action.is_log() && !roasting;
        let n = if turn { 3.0 } else { 2.0 };
        let unit = (bw - gap * (n - 1.0)) / (n + 0.5);
        let mut x = x0;
        let back = if roasting {
            "Drop it"
        } else if action.repeats() {
            "Done"
        } else {
            "Cancel"
        };
        if self.ui.button(
            id("place", 0),
            Rect::new(x, y, unit, bh),
            back,
            Some(Icon::Close),
            false,
        ) {
            if roasting {
                let _ = self.apply(&Command::MarshmallowOut);
            }
            self.end_action();
            return;
        }
        x += unit + gap;
        if turn {
            if self.ui.button(
                id("place", 1),
                Rect::new(x, y, unit, bh),
                "Turn",
                Some(Icon::Turn),
                false,
            ) {
                self.turn_ghost();
            }
            x += unit + gap;
        }
        let ok = self.tending.problem.is_none() && !self.tending.dragging;
        let verb = if roasting { "Enjoy it" } else { action.verb() };
        if self.ui.button_ex(
            id("place", 2),
            Rect::new(x, y, unit * 1.5, bh),
            verb,
            Some(Icon::Check),
            true,
            ok || roasting,
        ) {
            if roasting {
                if let Some(m) = self.world.marshmallow {
                    self.menus.message = Some((m.verdict().to_string(), 4.5));
                }
                let _ = self.apply(&Command::MarshmallowOut);
                self.end_action();
            } else {
                self.confirm();
            }
            return;
        }
        // Why it can't go ahead, just above the buttons.
        if let Some(problem) = self.tending.problem {
            let tw = self.ui.text_width(problem, 13.5) + self.ui.px(28.0);
            let tw = tw.min(size.x - self.ui.px(20.0));
            let r = Rect::new(
                (size.x - tw) * 0.5,
                y - self.ui.px(46.0),
                tw,
                self.ui.px(36.0),
            );
            self.ui.card(r);
            self.ui
                .text_centered(r, 13.5, [1.0, 0.78, 0.68, 1.0], problem);
        }
    }

    /// How tall an action's choices are, in pixels.
    fn place_options(&mut self, action: Action, width: f32) -> f32 {
        let group = |me: &mut App, labels: &[String]| {
            let rows = me.chip_rows_height(width, labels);
            me.ui.px(19.0 + rows)
        };
        match action {
            Action::AddLog => {
                let woods: Vec<String> = Wood::ALL.iter().map(|w| title_case(w.name())).collect();
                group(self, &woods)
                    + group(self, &strings(&["Round", "Split in half", "Quarter"]))
                    + group(self, &strings(&["Small", "Medium", "Big", "Damp"]))
            }
            Action::Kindling => group(self, &strings(&["Pine", "Cedar", "Birch", "Driftwood"])),
            Action::Tinder => {
                let kinds: Vec<String> = TinderKind::ALL
                    .iter()
                    .map(|k| k.label().to_string())
                    .collect();
                group(self, &kinds)
            }
            Action::Salt => {
                let salts: Vec<String> = Salt::ALL
                    .iter()
                    .map(|s| crate::tend::salt_color(*s).1.to_string())
                    .collect();
                group(self, &salts)
            }
            _ => 0.0,
        }
    }

    fn draw_place_options(&mut self, action: Action, area: Rect, y: f32) {
        let mut y = y;
        let mut changed = false;
        match action {
            Action::AddLog => {
                let woods: Vec<String> = Wood::ALL.iter().map(|w| title_case(w.name())).collect();
                let sel = Wood::ALL.iter().position(|w| *w == self.tending.wood);
                let (ny, hit) = self.choice_group(area, y, "Wood", "add wood", &woods, sel);
                if let Some(k) = hit {
                    self.tending.wood = Wood::ALL[k];
                    changed = true;
                }
                y = ny;
                let shapes = [Shape::Round, Shape::Half, Shape::Quarter];
                let sel = shapes.iter().position(|s| *s == self.tending.shape);
                let (ny, hit) = self.choice_group(
                    area,
                    y,
                    "Shape",
                    "add shape",
                    &strings(&["Round", "Split in half", "Quarter"]),
                    sel,
                );
                if let Some(k) = hit {
                    self.tending.shape = shapes[k];
                    changed = true;
                }
                y = ny;
                // Size: one of three. Damp: on or off, set apart.
                self.ui
                    .text(Vec2::new(area.x, y), 12.5, colors::TEXT_DIM, "Size");
                let sizes = strings(&["Small", "Medium", "Big"]);
                let (_, hit) = self.chip_rows(
                    Rect::new(area.x, area.y, area.w * 0.68, area.h),
                    y + self.ui.px(19.0),
                    "add size",
                    &sizes,
                    Some(self.tending.size as usize),
                );
                if let Some(k) = hit {
                    self.tending.size = k as u32;
                    changed = true;
                }
                let dw = self.ui.text_width("Damp", 14.0) + self.ui.px(26.0);
                let dx = area.x + area.w - dw;
                self.ui
                    .text(Vec2::new(dx, y), 12.5, colors::TEXT_DIM, "Wet wood");
                if self.ui.chip(
                    id("add damp", 0),
                    Rect::new(dx, y + self.ui.px(19.0), dw, self.ui.px(32.0)),
                    "Damp",
                    self.tending.damp,
                ) {
                    self.tending.damp = !self.tending.damp;
                    changed = true;
                }
            }
            Action::Kindling => {
                let woods = [Wood::Pine, Wood::Cedar, Wood::Birch, Wood::Driftwood];
                let sel = woods.iter().position(|w| *w == self.tending.wood);
                let (_, hit) = self.choice_group(
                    area,
                    y,
                    "Wood",
                    "kindling wood",
                    &strings(&["Pine", "Cedar", "Birch", "Driftwood"]),
                    sel,
                );
                if let Some(k) = hit {
                    self.tending.wood = woods[k];
                    changed = true;
                }
            }
            Action::Tinder => {
                let kinds: Vec<String> = TinderKind::ALL
                    .iter()
                    .map(|k| k.label().to_string())
                    .collect();
                let sel = TinderKind::ALL
                    .iter()
                    .position(|k| *k == self.tending.tinder);
                let (_, hit) = self.choice_group(area, y, "What", "tinder kind", &kinds, sel);
                if let Some(k) = hit {
                    self.tending.tinder = TinderKind::ALL[k];
                    changed = true;
                }
            }
            Action::Salt => {
                let salts: Vec<String> = Salt::ALL
                    .iter()
                    .map(|s| crate::tend::salt_color(*s).1.to_string())
                    .collect();
                let sel = Salt::ALL.iter().position(|s| *s == self.tending.salt);
                let (_, hit) = self.choice_group(area, y, "Color", "salt", &salts, sel);
                if let Some(k) = hit {
                    self.tending.salt = Salt::ALL[k];
                }
            }
            _ => {}
        }
        if changed {
            self.tending.stale = true;
            self.tending.settled = None;
        }
    }

    /// Building a fire from nothing: what to lay, and a way to light it.
    fn draw_build(&mut self, size: Vec2) {
        // Top: how it goes, and laying it all at once from a layout.
        let w = self.ui.px(540.0).min(size.x - self.ui.px(16.0));
        let inner = w - self.ui.px(28.0);
        let layouts: Vec<String> = Layout::ALL.iter().map(|l| title_case(l.name())).collect();
        let woods: Vec<String> = Wood::ALL.iter().map(|w| title_case(w.name())).collect();
        let lh = self.chip_rows_height(inner, &layouts);
        let wh = self.chip_rows_height(inner, &woods);
        let h = self.ui.px(64.0 + 19.0 + lh + 19.0 + wh);
        let top = Rect::new((size.x - w) * 0.5, self.ui.px(10.0), w, h);
        self.ui.card(top);
        let pad = self.ui.px(14.0);
        let area = Rect::new(top.x + pad, top.y + pad * 0.7, inner, h - pad);
        self.ui.text(
            Vec2::new(area.x, area.y),
            16.0,
            colors::TEXT,
            "Build a fire",
        );
        self.ui.text_wrapped(
            Vec2::new(area.x, area.y + self.ui.px(22.0)),
            area.w,
            12.5,
            colors::TEXT_DIM,
            "Tinder first, kindling over it, then logs. Or lay a whole layout at once:",
        );
        let y = area.y + self.ui.px(56.0);
        let sel = Layout::ALL.iter().position(|l| *l == self.menus.layout);
        let (ny, hit) = self.choice_group(area, y, "Layout", "build layout", &layouts, sel);
        let mut lay = None;
        if let Some(k) = hit {
            self.menus.layout = Layout::ALL[k];
            lay = Some(self.menus.layout);
        }
        let sel = Wood::ALL.iter().position(|w| *w == self.menus.wood);
        let (_, hit) = self.choice_group(area, ny, "Wood", "build wood", &woods, sel);
        if let Some(k) = hit {
            self.menus.wood = Wood::ALL[k];
            self.tending.wood = self.menus.wood;
        }
        if let Some(layout) = lay {
            self.run_heavy(
                vec![
                    Command::Clear,
                    Command::Build {
                        layout,
                        wood: self.menus.wood,
                        warm: None,
                    },
                ],
                0.0,
            );
        }

        // Bottom: things to lay, then undo, done and light.
        let bw = self.ui.px(560.0).min(size.x - self.ui.px(20.0));
        let x0 = (size.x - bw) * 0.5;
        let gap = self.ui.px(8.0);
        let th = self.ui.px(60.0);
        let bh = self.ui.px(48.0);
        let y2 = size.y - bh - self.ui.px(20.0);
        let y1 = y2 - th - gap;
        let tiles: [(Icon, &str, Action); 5] = [
            (Icon::Tinder, "Tinder", Action::Tinder),
            (Icon::Kindling, "Kindling", Action::Kindling),
            (Icon::Log, "A log", Action::AddLog),
            (Icon::Move, "Move", Action::Move),
            (Icon::Out, "Take out", Action::TakeOut),
        ];
        let tw = (bw - gap * 4.0) / 5.0;
        let room = crate::tend::room_for_log(&self.world);
        let no_logs = self.world.logs.is_empty();
        for (k, (icon, label, action)) in tiles.into_iter().enumerate() {
            let enabled = match action {
                Action::AddLog | Action::Kindling => room,
                Action::Move | Action::TakeOut => !no_logs,
                _ => true,
            };
            let r = Rect::new(x0 + k as f32 * (tw + gap), y1, tw, th);
            if self
                .ui
                .tile(id("build tile", k as u32), r, icon, label, false, enabled)
            {
                self.begin(action);
            }
        }
        let uw = (bw - gap * 2.0) / 3.5;
        if self.ui.button(
            id("build bar", 0),
            Rect::new(x0, y2, uw, bh),
            "Undo",
            Some(Icon::Undo),
            false,
        ) && !self.undo()
        {
            self.menus.message = Some(("Nothing to undo.".into(), 2.0));
        }
        if self.ui.button(
            id("build bar", 1),
            Rect::new(x0 + uw + gap, y2, uw, bh),
            "Done",
            None,
            false,
        ) {
            self.tending.building = false;
        }
        let ready = !self.world.tinder.is_empty() || !self.world.logs.is_empty();
        if self.ui.button_ex(
            id("build bar", 2),
            Rect::new(x0 + (uw + gap) * 2.0, y2, uw * 1.5, bh),
            "Light it",
            Some(Icon::Match),
            true,
            ready,
        ) {
            self.tending.building = false;
            self.begin(Action::Match);
        }
    }

    fn draw_music_panel(&mut self, size: Vec2) {
        let (mood, fx, music, pace) = match self.synth.lock() {
            Ok(s) => (s.mood(), s.fx_volume, s.music_volume, s.music.pace),
            Err(_) => return,
        };
        let w = self.ui.px(560.0).min(size.x - self.ui.px(20.0)) - self.ui.px(32.0);
        let moods: Vec<String> = crate::audio::Mood::ALL
            .iter()
            .map(|m| m.label().to_string())
            .collect();
        let h = 34.0 + self.chip_rows_height(w, &moods) + 8.0 + 3.0 * 42.0 + 16.0;
        let area = self.panel_card(size, h, "Music and sound");
        let mut y = area.y;
        let sel = crate::audio::Mood::ALL.iter().position(|m| *m == mood);
        let (ny, hit) = self.chip_rows(area, y, "mood", &moods, sel);
        if let Some(k) = hit
            && let Ok(mut s) = self.synth.lock()
        {
            s.set_mood(crate::audio::Mood::ALL[k]);
        }
        y = ny + self.ui.px(8.0);
        let label_w = self.ui.px(110.0);
        // Pace: from half again as slow to half again as fast.
        let pace_v = ((pace - 0.6) / 1.0).clamp(0.0, 1.0);
        for (k, (label, value)) in [
            ("Fire sounds", fx),
            ("Music", music),
            ("Music pace", pace_v),
        ]
        .into_iter()
        .enumerate()
        {
            self.ui.text(
                Vec2::new(area.x, y + self.ui.px(6.0)),
                14.0,
                colors::TEXT,
                label,
            );
            if let Some(v) = self.ui.slider(
                id("volume", k as u32),
                Rect::new(
                    area.x + label_w,
                    y,
                    area.w - label_w - self.ui.px(10.0),
                    self.ui.px(30.0),
                ),
                value,
            ) && let Ok(mut s) = self.synth.lock()
            {
                match k {
                    0 => s.fx_volume = v,
                    1 => s.music_volume = v,
                    _ => s.music.pace = 0.6 + v,
                }
            }
            y += self.ui.px(42.0);
        }
    }

    fn draw_settings_panel(&mut self, size: Vec2) {
        let w = self.ui.px(560.0).min(size.x - self.ui.px(20.0)) - self.ui.px(32.0);
        let groups: [&[&str]; 5] = [
            &["Real time", "10 times", "60 times"],
            &["No, I'll tend it", "Yes please"],
            &["Soft", "Lively"],
            &["Auto", "Gentle", "Good", "Great", "Best"],
            &["Off", "30 min", "1 hour", "2 hours"],
        ];
        let mut h = 34.0 + 8.0;
        for g in groups {
            h += 19.0 + self.chip_rows_height(w, &strings(g)) + 4.0;
        }
        let area = self.panel_card(size, h, "Settings");
        let mut y = area.y;
        let speeds = [1.0f32, 10.0, 60.0];
        let sel = speeds
            .iter()
            .position(|s| (*s - self.world.settings.time_scale).abs() < 0.01);
        let (ny, hit) = self.choice_group(
            area,
            y,
            "How fast the wood burns",
            "speed",
            &strings(groups[0]),
            sel,
        );
        if let Some(k) = hit {
            let _ = self.apply(&Command::TimeScale { scale: speeds[k] });
        }
        y = ny + self.ui.px(4.0);
        let sel = Some(if self.world.settings.auto_tend { 1 } else { 0 });
        let (ny, hit) = self.choice_group(
            area,
            y,
            "Keep the fire going for me",
            "auto",
            &strings(groups[1]),
            sel,
        );
        if let Some(k) = hit {
            let _ = self.apply(&Command::AutoTend { on: k == 1 });
        }
        y = ny + self.ui.px(4.0);
        let sel = Some(self.tune.style as usize);
        let (ny, hit) = self.choice_group(area, y, "Flames", "style", &strings(groups[2]), sel);
        if let Some(k) = hit {
            self.tune.style = k as u32;
        }
        y = ny + self.ui.px(4.0);
        let sel = match self.menus.quality {
            None => 0,
            Some(t) => t as usize + 1,
        };
        let (ny, hit) = self.choice_group(
            area,
            y,
            "Picture quality",
            "quality",
            &strings(groups[3]),
            Some(sel),
        );
        if let Some(k) = hit {
            self.menus.quality = if k == 0 { None } else { Some(k as u32 - 1) };
            if let Some(t) = self.menus.quality {
                self.set_quality(t);
            }
        }
        y = ny + self.ui.px(4.0);
        let times = [
            None,
            Some(30.0 * 60.0),
            Some(60.0 * 60.0),
            Some(120.0 * 60.0),
        ];
        let sel = if self.menus.sleep.is_none() {
            Some(0)
        } else {
            None
        };
        let (_, hit) = self.choice_group(
            area,
            y,
            "Sleep timer: let it burn down",
            "sleep",
            &strings(groups[4]),
            sel,
        );
        if let Some(k) = hit {
            self.menus.sleep = times[k];
        }
    }
}
