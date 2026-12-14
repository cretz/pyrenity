//! What the interface offers. Watching, it is a dock of round buttons that appears when
//! wanted. Doing something, the panels get out of the way: the fire fills the screen with
//! the ghost in it, a small strip of choices at the top and the buttons to go ahead at
//! the bottom. Building a fire from nothing has its own bar.

use glam::Vec2;
use pyrenity_sim::command::Command;
use pyrenity_sim::log::Shape;
use pyrenity_sim::preset::Layout;
use pyrenity_sim::site::TimeOfDay;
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
    About,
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
    /// Open a web page (in a new tab, or the browser).
    Open(String),
    /// Show sharing: start sharing this fire, or see who is here.
    Share,
}

pub struct Menus {
    pub panel: Panel,
    /// The host can share the fire with other devices (the web page can).
    pub can_share: bool,
    /// The layout and wood for building from a layout.
    pub layout: Layout,
    pub wood: Wood,
    pub requests: Vec<HostRequest>,
    /// Seconds of bellows left.
    /// Quality picked by hand, or None for automatic.
    pub quality: Option<u32>,
    /// Sleep timer: seconds left.
    pub sleep: Option<f32>,
    /// A short message shown for a while: text and seconds left.
    pub message: Option<(String, f32)>,
    /// The music is fading out for the night.
    pub fading: bool,
    /// The layout picker is open while building.
    pub show_layouts: bool,
    /// Smoothed frame time, and seconds since quality last changed.
    pub frame_avg: f32,
    pub since_change: f32,
}

impl Default for Menus {
    fn default() -> Menus {
        Menus {
            panel: Panel::None,
            can_share: false,
            layout: Layout::Teepee,
            wood: Wood::Oak,
            requests: Vec::new(),
            quality: None,
            sleep: None,
            message: None,
            fading: false,
            show_layouts: false,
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

/// Tinder kinds, then kindling, as choices.
/// How new logs go in: one (lying or leaning in), or a few laid together.
fn lay_labels() -> Vec<String> {
    strings(&[
        "One, lying",
        "One, leaning in",
        "A pair",
        "Pair + one across",
        "Cabin square",
        "Teepee of three",
    ])
}

fn tinder_labels() -> Vec<String> {
    let mut v: Vec<String> = TinderKind::ALL
        .iter()
        .map(|k| k.label().to_string())
        .collect();
    v.push("Kindling".into());
    v
}

fn strings(v: &[&str]) -> Vec<String> {
    v.iter().map(|s| s.to_string()).collect()
}

/// A tile in the tend panel: what it does, its icon and label.
#[derive(Clone, Copy)]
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
                action: TileAction::Do(Action::Tinder),
                icon: Icon::Tinder,
                label: "Tinder, kindling",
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
                    Panel::About => self.draw_about(size),
                }
                self.draw_corner(size);
            }
            // The view was moved (by hand, or close in on paper): one tap puts it back.
            if self.rig.is_some() && !placing {
                let w = self.ui.px(170.0);
                let y = if building {
                    self.ui.px(130.0)
                } else {
                    self.ui.px(16.0)
                };
                let r = Rect::new((size.x - w) * 0.5, y, w, self.ui.px(40.0));
                if self.ui.button(
                    id("reset camera", 0),
                    r,
                    "Reset camera",
                    Some(Icon::Home),
                    false,
                ) {
                    self.reset_view();
                    if let Some(s) = self.share.as_mut() {
                        s.view_reset = true;
                    }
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
                self.quiet(Command::AutoTend { on: false });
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
        c.x -= self.ui.px(50.0);
        if self.ui.icon_button(id("corner", 1), c, r, Icon::Help) {
            self.menus.panel = if self.menus.panel == Panel::About {
                Panel::None
            } else {
                Panel::About
            };
        }
        // Sharing is the page's (it holds the connections), where there is one.
        if self.menus.can_share {
            c.x -= self.ui.px(50.0);
            if self.ui.icon_button(id("corner", 2), c, r, Icon::Share) {
                self.menus.requests.push(HostRequest::Share);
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
        self.panel_card_w(size, w, height_pt, title)
    }

    /// A panel card `w` pixels wide.
    fn panel_card_w(&mut self, size: Vec2, w: f32, height_pt: f32, title: &str) -> Rect {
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
            self.start_build();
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
        tile_pt: f32,
    ) -> (f32, Option<usize>) {
        let gap = self.ui.px(8.0);
        let w = (area.w - gap * (cols as f32 - 1.0)) / cols as f32;
        let h = self.ui.px(tile_pt);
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
        let narrow = self.ui.px(560.0).min(size.x - self.ui.px(20.0));
        let cols = self.tend_cols(narrow - self.ui.px(32.0));
        let mut h = 34.0 + 20.0 + 44.0;
        for (_, tiles) in TEND_TILES.iter() {
            h += 20.0 + tiles.len().div_ceil(cols) as f32 * 70.0 + 4.0;
        }
        // A short screen (a phone on its side) can't fit the sections one under another:
        // they go side by side in one row, as wide as the screen.
        let room = (self.dock_y(size) - self.ui.px(54.0)) / self.ui.px(1.0);
        let short = h > room;
        // Side by side, each section under its name, if the screen is wide enough for every
        // tile in one row. Else one grid of them all, without the names.
        let n: usize = TEND_TILES.iter().map(|(_, t)| t.len()).sum();
        let sections = TEND_TILES.len();
        let gap = self.ui.px(8.0);
        let between = self.ui.px(16.0);
        let wide = size.x - self.ui.px(20.0);
        let inner = wide - self.ui.px(32.0);
        let row_tile =
            (inner - gap * (n - sections) as f32 - between * (sections - 1) as f32) / n as f32;
        let one_row = short && row_tile >= self.ui.px(74.0);
        let grid_cols = (((inner + gap) / (self.ui.px(74.0) + gap)) as usize).clamp(3, n);
        // Shorter still (the smallest phones on their side): the damper goes up beside the
        // title, and the tiles shrink to fit.
        let grid_rows = n.div_ceil(grid_cols) as f32;
        let tight = short && !one_row && 34.0 + grid_rows * 70.0 + 4.0 + 44.0 > room;
        let tile_pt = if tight {
            ((room - 60.0) / grid_rows - 8.0).clamp(36.0, 62.0)
        } else {
            62.0
        };
        let (w, h) = if one_row {
            (wide, 34.0 + 20.0 + 70.0 + 4.0 + 44.0)
        } else if tight {
            (wide, room)
        } else if short {
            (
                wide,
                34.0 + n.div_ceil(grid_cols) as f32 * 70.0 + 4.0 + 44.0,
            )
        } else {
            (narrow, h)
        };
        let area = self.panel_card_w(size, w, h, "Tend the fire");
        let mut y = area.y;
        let mut chosen = None;
        if one_row {
            let mut x = area.x;
            let mut bottom = y;
            for (k, (label, tiles)) in TEND_TILES.iter().enumerate() {
                let sw = row_tile * tiles.len() as f32 + gap * (tiles.len() - 1) as f32;
                self.ui.text(Vec2::new(x, y), 12.5, colors::TEXT_DIM, label);
                let part = Rect::new(x, area.y, sw, area.h);
                let (ny, hit) = self.tile_grid(
                    part,
                    y + self.ui.px(20.0),
                    &format!("tend {k}"),
                    tiles,
                    tiles.len(),
                    62.0,
                );
                if let Some(i) = hit {
                    chosen = Some(tiles[i].action);
                }
                bottom = bottom.max(ny);
                x += sw + between;
            }
            y = bottom + self.ui.px(4.0);
        } else if short {
            let all: Vec<TileDef> = TEND_TILES
                .iter()
                .flat_map(|(_, t)| t.iter().copied())
                .collect();
            let (ny, hit) = self.tile_grid(area, y, "tend all", &all, grid_cols, tile_pt);
            if let Some(i) = hit {
                chosen = Some(all[i].action);
            }
            y = ny + self.ui.px(4.0);
        } else {
            for (k, (label, tiles)) in TEND_TILES.iter().enumerate() {
                self.ui
                    .text(Vec2::new(area.x, y), 12.5, colors::TEXT_DIM, label);
                y += self.ui.px(20.0);
                let (ny, hit) = self.tile_grid(area, y, &format!("tend {k}"), tiles, cols, 62.0);
                if let Some(i) = hit {
                    chosen = Some(tiles[i].action);
                }
                y = ny + self.ui.px(4.0);
            }
        }
        // The damper: how freely air goes up the chimney. Under the tiles, or (tight) on
        // the title's line, between it and the close button.
        let (left, top, right) = if tight {
            let px = |v| self.ui.px(v);
            (area.x + px(140.0), area.y - px(42.0), px(44.0))
        } else {
            (area.x, y, self.ui.px(10.0))
        };
        self.ui.text(
            Vec2::new(left, top + self.ui.px(7.0)),
            13.5,
            colors::TEXT,
            "Damper",
        );
        let lw = self.ui.px(if tight { 64.0 } else { 80.0 });
        let draft = self.world.air.draft;
        if let Some(v) = self.ui.slider(
            id("damper", 0),
            Rect::new(
                left + lw,
                top,
                area.x + area.w - left - lw - right,
                self.ui.px(30.0),
            ),
            draft,
        ) {
            // Through the shared path, so everyone's damper moves.
            let _ = self.exec(crate::share::Op::Quiet(Command::Damper { open: v }));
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
        // How full the fire is, for wood.
        if action.is_log() && action != Action::Move {
            let full = (crate::tend::fullness(&self.world) * 100.0)
                .round()
                .min(100.0);
            let label = format!("Wood {full:.0}% full");
            let lw = self.ui.text_width(&label, 12.5);
            self.ui.text(
                Vec2::new(area.x + area.w - lw, area.y + self.ui.px(3.0)),
                12.5,
                if full >= 100.0 {
                    [1.0, 0.7, 0.6, 1.0]
                } else {
                    colors::TEXT_DIM
                },
                &label,
            );
        }
        let y = area.y + self.ui.px(46.0);
        self.draw_place_options(action, area, y);

        // Bottom bar, held clear of the very bottom edge (where phones swipe).
        let bh = self.ui.px(50.0);
        let gap = self.ui.px(10.0);
        let bw = self.ui.px(560.0).min(size.x - self.ui.px(20.0));
        let x0 = (size.x - bw) * 0.5;
        let y = size.y - bh - self.ui.px(40.0);
        let turn = action.is_log() && !roasting;
        let n = if turn { 3.0 } else { 2.0 };
        let unit = (bw - gap * (n - 1.0)) / (n + 0.5);
        let mut x = x0;
        let back = if roasting {
            "Drop it"
        } else if action.repeats() || self.tending.building {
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
        // Why it can't go ahead, plainly, just above the buttons.
        if let Some(problem) = self.tending.problem {
            let max_w = size.x - self.ui.px(24.0);
            let tw = (self.ui.text_width(problem, 14.5) + self.ui.px(36.0)).min(max_w);
            let r = Rect::new(
                (size.x - tw) * 0.5,
                y - self.ui.px(54.0),
                tw,
                self.ui.px(42.0),
            );
            self.ui.shadow(r, self.ui.px(14.0));
            self.ui.rect(r, self.ui.px(14.0), [0.42, 0.12, 0.08, 0.94]);
            self.ui
                .text_centered(r, 14.5, [1.0, 0.9, 0.84, 1.0], problem);
        }
    }

    /// How tall an action's choices are, in pixels.
    fn place_options(&mut self, action: Action, width: f32) -> f32 {
        let group = |me: &mut App, labels: &[String]| {
            let rows = me.chip_rows_height(width, labels);
            me.ui.px(19.0 + rows)
        };
        let lie = strings(&["Lying", "Leaning in"]);
        match action {
            Action::AddLog => {
                let woods: Vec<String> = Wood::ALL.iter().map(|w| title_case(w.name())).collect();
                group(self, &woods)
                    + group(self, &strings(&["Round", "Split in half", "Quarter"]))
                    + group(self, &strings(&["Small", "Medium", "Big", "Damp"]))
                    + group(self, &lay_labels())
            }
            Action::Kindling | Action::Tinder => {
                group(self, &tinder_labels())
                    + group(self, &strings(&["Small", "Medium", "Large"]))
                    + if action == Action::Kindling {
                        group(self, &lie)
                    } else {
                        0.0
                    }
            }
            Action::Match => group(self, &strings(&["Match", "Long lighter"])),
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
        let lie = strings(&["Lying", "Leaning in"]);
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
                let (ny, hit) = self.chip_rows(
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
                y = ny;
                // One log lying or leaning, or a few laid together.
                let sel = match self.tending.lay {
                    crate::tend::Lay::One => self.tending.lean as usize,
                    lay => {
                        crate::tend::Lay::ALL
                            .iter()
                            .position(|l| *l == lay)
                            .unwrap_or(0)
                            + 1
                    }
                };
                let (_, hit) = self.choice_group(
                    area,
                    y,
                    "How they go in",
                    "add lay",
                    &lay_labels(),
                    Some(sel),
                );
                if let Some(k) = hit {
                    if k < 2 {
                        self.tending.lay = crate::tend::Lay::One;
                        self.tending.lean = k == 1;
                    } else {
                        self.tending.lay = crate::tend::Lay::ALL[k - 1];
                        self.tending.lean = false;
                    }
                    self.tending.group.clear();
                    self.tending.stale = true;
                    changed = true;
                }
            }
            Action::Kindling | Action::Tinder => {
                let labels = tinder_labels();
                let sel = if action == Action::Kindling {
                    Some(TinderKind::ALL.len())
                } else {
                    TinderKind::ALL
                        .iter()
                        .position(|k| *k == self.tending.tinder)
                };
                let (ny, hit) = self.choice_group(area, y, "What", "tinder kind", &labels, sel);
                if let Some(k) = hit {
                    let next = if k == TinderKind::ALL.len() {
                        Action::Kindling
                    } else {
                        self.tending.tinder = TinderKind::ALL[k];
                        Action::Tinder
                    };
                    if next != action {
                        // The same spot, as the other kind.
                        let spot = self.tending.spot;
                        self.begin(next);
                        if spot.is_some() {
                            self.tending.spot = spot;
                        }
                    }
                    changed = true;
                }
                y = ny;
                let (ny, hit) = self.choice_group(
                    area,
                    y,
                    "Size",
                    "tinder size",
                    &strings(&["Small", "Medium", "Large"]),
                    Some(self.tending.tinder_size as usize),
                );
                if let Some(k) = hit {
                    self.tending.tinder_size = k as u32;
                    changed = true;
                }
                if self.tending.action == Some(Action::Kindling) {
                    let (_, hit) = self.choice_group(
                        area,
                        ny,
                        "How it sits",
                        "kindling lean",
                        &lie,
                        Some(self.tending.lean as usize),
                    );
                    if let Some(k) = hit {
                        self.tending.lean = k == 1;
                        changed = true;
                    }
                }
            }
            Action::Match => {
                let (_, hit) = self.choice_group(
                    area,
                    y,
                    "With",
                    "light with",
                    &strings(&["Match", "Long lighter"]),
                    Some(self.tending.lighter as usize),
                );
                if let Some(k) = hit {
                    self.tending.lighter = k == 1;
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

    /// Building a fire from nothing, then lighting it: each its own step. Nothing burns
    /// while building.
    fn draw_build(&mut self, size: Vec2) {
        if self.tending.lighting {
            self.draw_lighting(size);
            return;
        }
        let w = self.ui.px(540.0).min(size.x - self.ui.px(16.0));
        let inner = w - self.ui.px(28.0);
        let layouts: Vec<String> = Layout::ALL.iter().map(|l| title_case(l.name())).collect();
        let woods: Vec<String> = Wood::ALL.iter().map(|w| title_case(w.name())).collect();
        let picking = self.menus.show_layouts;
        let h = if picking {
            let lh = self.chip_rows_height(inner, &layouts);
            let wh = self.chip_rows_height(inner, &woods);
            self.ui.px(56.0 + 19.0 + lh + 19.0 + wh + 52.0)
        } else {
            self.ui.px(96.0)
        };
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
        let full = (crate::tend::fullness(&self.world) * 100.0)
            .round()
            .min(100.0);
        let label = format!("Wood {full:.0}% full");
        let lw = self.ui.text_width(&label, 12.5);
        self.ui.text(
            Vec2::new(area.x + area.w - lw, area.y + self.ui.px(3.0)),
            12.5,
            colors::TEXT_DIM,
            &label,
        );
        self.ui.text(
            Vec2::new(area.x, area.y + self.ui.px(22.0)),
            12.5,
            colors::TEXT_DIM,
            "Tinder first, kindling over it, then logs.",
        );
        let y = area.y + self.ui.px(44.0);
        if !picking {
            let bw = self.ui.text_width("Start from a layout", 14.0) + self.ui.px(40.0);
            if self.ui.button(
                id("show layouts", 0),
                Rect::new(area.x, y, bw, self.ui.px(36.0)),
                "Start from a layout",
                None,
                false,
            ) {
                self.menus.show_layouts = true;
            }
        } else {
            let sel = Layout::ALL.iter().position(|l| *l == self.menus.layout);
            let (ny, hit) = self.choice_group(area, y, "Layout", "build layout", &layouts, sel);
            if let Some(k) = hit {
                self.menus.layout = Layout::ALL[k];
            }
            let sel = Wood::ALL.iter().position(|w| *w == self.menus.wood);
            let (ny, hit) = self.choice_group(area, ny, "Wood", "build wood", &woods, sel);
            if let Some(k) = hit {
                self.menus.wood = Wood::ALL[k];
                self.tending.wood = self.menus.wood;
            }
            let bw = (area.w - self.ui.px(8.0)) * 0.5;
            if self.ui.button(
                id("layout go", 0),
                Rect::new(area.x, ny + self.ui.px(4.0), bw, self.ui.px(40.0)),
                "Lay it out",
                Some(Icon::Build),
                true,
            ) {
                // Replaces what is laid so far (undo brings it back).
                let _ = self.apply(&Command::Clear);
                let _ = self.apply(&Command::Build {
                    layout: self.menus.layout,
                    wood: self.menus.wood,
                    warm: None,
                });
                self.menus.show_layouts = false;
            }
            if self.ui.button(
                id("layout go", 1),
                Rect::new(
                    area.x + bw + self.ui.px(8.0),
                    ny + self.ui.px(4.0),
                    bw,
                    self.ui.px(40.0),
                ),
                "Never mind",
                None,
                false,
            ) {
                self.menus.show_layouts = false;
            }
        }

        // Bottom: things to lay, then cancel, undo and on to lighting. Held clear of the
        // very bottom edge.
        let bw = self.ui.px(560.0).min(size.x - self.ui.px(20.0));
        let x0 = (size.x - bw) * 0.5;
        let gap = self.ui.px(8.0);
        let th = self.ui.px(60.0);
        let bh = self.ui.px(48.0);
        let y2 = size.y - bh - self.ui.px(40.0);
        let y1 = y2 - th - gap;
        let room = crate::tend::room_for_log(&self.world);
        let no_logs = self.world.logs.is_empty();
        let empty = no_logs && self.world.tinder.is_empty();
        let tiles: [(Icon, &str, &str, Option<Action>, bool); 5] = [
            (Icon::Tinder, "Tinder", "Tinder", Some(Action::Tinder), true),
            (Icon::Log, "A log", "Full", Some(Action::AddLog), room),
            (Icon::Move, "Move", "Move", Some(Action::Move), !no_logs),
            (
                Icon::Out,
                "Take out",
                "Take out",
                Some(Action::TakeOut),
                !no_logs,
            ),
            (Icon::Close, "Clear", "Clear", None, !empty),
        ];
        let tw = (bw - gap * 4.0) / 5.0;
        for (k, (icon, label, off_label, action, enabled)) in tiles.into_iter().enumerate() {
            let r = Rect::new(x0 + k as f32 * (tw + gap), y1, tw, th);
            let label = if enabled { label } else { off_label };
            if self
                .ui
                .tile(id("build tile", k as u32), r, icon, label, false, enabled)
            {
                match action {
                    Some(a) => self.begin(a),
                    None => {
                        let _ = self.apply(&Command::Clear);
                    }
                }
            }
        }
        if !room {
            self.ui.text_centered(
                Rect::new(x0, y1 - self.ui.px(24.0), bw, self.ui.px(20.0)),
                12.5,
                [1.0, 0.78, 0.68, 1.0],
                "The fire is full of wood. Light it, or take some out.",
            );
        }
        let uw = (bw - gap * 2.0) / 3.5;
        if self.ui.button(
            id("build bar", 0),
            Rect::new(x0, y2, uw, bh),
            "Cancel",
            Some(Icon::Close),
            false,
        ) {
            self.cancel_build();
            return;
        }
        if self.ui.button(
            id("build bar", 1),
            Rect::new(x0 + uw + gap, y2, uw, bh),
            "Undo",
            Some(Icon::Undo),
            false,
        ) {
            self.undo();
        }
        if self.ui.button_ex(
            id("build bar", 2),
            Rect::new(x0 + (uw + gap) * 2.0, y2, uw * 1.5, bh),
            "Light it",
            Some(Icon::Match),
            true,
            !empty,
        ) {
            self.start_lighting();
        }
    }

    /// The lighting step: light it where you like, or have it lit, then on with the fire.
    fn draw_lighting(&mut self, size: Vec2) {
        let w = self.ui.px(540.0).min(size.x - self.ui.px(16.0));
        let h = self.ui.px(70.0);
        let top = Rect::new((size.x - w) * 0.5, self.ui.px(10.0), w, h);
        self.ui.card(top);
        let pad = self.ui.px(14.0);
        self.ui.text(
            Vec2::new(top.x + pad, top.y + pad * 0.7),
            16.0,
            colors::TEXT,
            "Light your fire",
        );
        self.ui.text_wrapped(
            Vec2::new(top.x + pad, top.y + pad * 0.7 + self.ui.px(22.0)),
            w - pad * 2.0,
            12.5,
            colors::TEXT_DIM,
            "Strike a match or use a lighter where you like, or let it light for you.",
        );
        let bw = self.ui.px(560.0).min(size.x - self.ui.px(20.0));
        let x0 = (size.x - bw) * 0.5;
        let gap = self.ui.px(8.0);
        let th = self.ui.px(60.0);
        let bh = self.ui.px(48.0);
        let y2 = size.y - bh - self.ui.px(40.0);
        let y1 = y2 - th - gap;
        let tw = (bw - gap * 2.0) / 3.0;
        let tiles: [(Icon, &str); 3] = [
            (Icon::Match, "A match"),
            (Icon::Match, "A lighter"),
            (Icon::Flame, "Light it for me"),
        ];
        for (k, (icon, label)) in tiles.into_iter().enumerate() {
            let r = Rect::new(x0 + k as f32 * (tw + gap), y1, tw, th);
            if self
                .ui
                .tile(id("light tile", k as u32), r, icon, label, false, true)
            {
                match k {
                    0 | 1 => {
                        self.tending.lighter = k == 1;
                        self.begin(Action::Match);
                    }
                    _ => self.light_all(),
                }
            }
        }
        let uw = (bw - gap) / 2.0;
        if self.ui.button(
            id("light bar", 0),
            Rect::new(x0, y2, uw, bh),
            "Back to building",
            Some(Icon::Undo),
            false,
        ) {
            self.back_to_build();
            return;
        }
        let lit = !self.world.settings.paused;
        if self.ui.button_ex(
            id("light bar", 1),
            Rect::new(x0 + uw + gap, y2, uw, bh),
            "Done",
            Some(Icon::Check),
            true,
            lit,
        ) {
            self.finish_build();
        }
    }

    /// What this is, and where it lives.
    fn draw_about(&mut self, size: Vec2) {
        let area = self.panel_card(size, 160.0, "pyrenity");
        let h = self.ui.text_wrapped(
            Vec2::new(area.x, area.y),
            area.w,
            14.0,
            colors::TEXT,
            "A calm, cozy fire to watch, build and tend, by a fireplace or out under the stars.",
        );
        let bw = area.w.min(self.ui.px(300.0));
        if self.ui.button(
            id("about link", 0),
            Rect::new(area.x, area.y + h + self.ui.px(12.0), bw, self.ui.px(42.0)),
            "github.com/cretz/pyrenity",
            None,
            false,
        ) {
            self.menus.requests.push(HostRequest::Open(
                "https://github.com/cretz/pyrenity".into(),
            ));
        }
    }

    fn draw_music_panel(&mut self, size: Vec2) {
        let beach = self.world.site == pyrenity_sim::site::Site::Beach;
        let woods = self.world.site == pyrenity_sim::site::Site::Campfire;
        let (layers, fx, music, waves, night) = match self.synth.lock() {
            Ok(s) => (
                s.music
                    .layers
                    .iter()
                    .map(|l| (l.mood, l.on, l.volume, l.pace))
                    .collect::<Vec<_>>(),
                s.fx_volume,
                s.music_volume,
                s.waves_volume,
                s.night_volume,
            ),
            Err(_) => return,
        };
        // Each mood: on or off, and while on, its own loudness and pace. Several can
        // play at once.
        let sliders: Vec<(&str, f32)> = if beach {
            vec![("Fire sounds", fx), ("Waves", waves), ("All music", music)]
        } else if woods {
            vec![
                ("Fire sounds", fx),
                ("Night sounds", night),
                ("All music", music),
            ]
        } else {
            vec![("Fire sounds", fx), ("All music", music)]
        };
        let mut h = 34.0 + 20.0 + 8.0 + sliders.len() as f32 * 42.0 + 10.0;
        for &(_, on, _, _) in &layers {
            h += if on { 40.0 + 34.0 } else { 40.0 };
        }
        let area = self.panel_card(size, h, "Music and sound");
        let mut y = area.y;
        self.ui.text(
            Vec2::new(area.x, y),
            12.5,
            colors::TEXT_DIM,
            "Tap to mix moods. Each has its own loudness and pace.",
        );
        y += self.ui.px(22.0);
        let chip_w = self.ui.px(150.0).min(area.w * 0.45);
        let slider_x = area.x + chip_w + self.ui.px(14.0);
        let slider_w = area.x + area.w - slider_x - self.ui.px(8.0);
        // Changes to the mix are shared, once drawn.
        let mut mixed = false;
        for (k, &(mood, on, volume, pace)) in layers.iter().enumerate() {
            let r = Rect::new(area.x, y, chip_w, self.ui.px(32.0));
            if self.ui.chip(id("mood", k as u32), r, mood.label(), on)
                && let Ok(mut s) = self.synth.lock()
            {
                s.music.toggle(mood);
                mixed = true;
            }
            if on {
                if let Some(v) = self.ui.slider(
                    id("mood volume", k as u32),
                    Rect::new(slider_x, y + self.ui.px(1.0), slider_w, self.ui.px(30.0)),
                    volume,
                ) && let Ok(mut s) = self.synth.lock()
                {
                    s.music.layers[k].volume = v;
                    mixed = true;
                }
                y += self.ui.px(38.0);
                self.ui.text(
                    Vec2::new(area.x + self.ui.px(14.0), y + self.ui.px(6.0)),
                    12.5,
                    colors::TEXT_DIM,
                    "Pace",
                );
                let pv = ((pace - 0.5) / 1.0).clamp(0.0, 1.0);
                if let Some(v) = self.ui.slider(
                    id("mood pace", k as u32),
                    Rect::new(slider_x, y, slider_w, self.ui.px(28.0)),
                    pv,
                ) && let Ok(mut s) = self.synth.lock()
                {
                    s.music.layers[k].pace = 0.5 + v;
                    mixed = true;
                }
                y += self.ui.px(34.0);
            } else {
                y += self.ui.px(40.0);
            }
        }
        y += self.ui.px(6.0);
        let label_w = self.ui.px(110.0);
        for (k, (label, value)) in sliders.into_iter().enumerate() {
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
                match label {
                    "Fire sounds" => s.fx_volume = v,
                    "Waves" => s.waves_volume = v,
                    "Night sounds" => s.night_volume = v,
                    _ => s.music_volume = v,
                }
            }
            y += self.ui.px(42.0);
        }
        if mixed {
            self.mix_changed();
        }
    }

    fn draw_settings_panel(&mut self, size: Vec2) {
        let w = self.ui.px(560.0).min(size.x - self.ui.px(20.0)) - self.ui.px(32.0);
        let groups: [&[&str]; 5] = [
            &["Real time", "10 times", "60 times"],
            &["No, I'll tend it", "Yes please"],
            &["Soft", "Lively", "Real"],
            &["Auto", "Gentle", "Good", "Great", "Best"],
            &["Off", "30 min", "1 hour", "2 hours"],
        ];
        // Outdoors, when it is: sunrise to night.
        let outdoors = self.world.site.outdoors();
        let times_of_day: Vec<String> = TimeOfDay::ALL
            .iter()
            .map(|t| t.label().to_string())
            .collect();
        let mut h = 34.0 + 8.0;
        for g in groups {
            h += 19.0 + self.chip_rows_height(w, &strings(g)) + 4.0;
        }
        if outdoors {
            h += 19.0 + self.chip_rows_height(w, &times_of_day) + 4.0;
        }
        let area = self.panel_card(size, h, "Settings");
        let mut y = area.y;
        if outdoors {
            let now = self.world.settings.time_of_day;
            let sel = TimeOfDay::ALL.iter().position(|t| *t == now);
            let (ny, hit) =
                self.choice_group(area, y, "Time of day", "time of day", &times_of_day, sel);
            if let Some(k) = hit {
                let _ = self.apply(&Command::TimeOfDay {
                    at: TimeOfDay::ALL[k],
                });
            }
            y = ny + self.ui.px(4.0);
        }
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
