//! A small immediate mode interface, drawn by us so it looks the same everywhere: soft
//! cards, round buttons with drawn icons, chips, sliders and text. Hidden until wanted.

use std::collections::HashMap;

use bytemuck::{Pod, Zeroable};
use glam::Vec2;

/// One drawn rectangle: a box, a glyph or an icon.
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct UiQuad {
    pub rect: [f32; 4],
    pub color: [f32; 4],
    /// corner radius, kind (0 box, 1 glyph, 2 icon), icon id, edge softness
    pub style: [f32; 4],
    pub uv: [f32; 4],
}

/// Icons the shader can draw.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Icon {
    Flame = 0,
    Log = 1,
    Poker = 2,
    Paper = 3,
    Music = 4,
    Gear = 5,
    Undo = 6,
    Close = 7,
    Match = 8,
    Moon = 9,
    Sparkle = 10,
    Check = 11,
    Turn = 12,
    FullScreen = 13,
    Home = 14,
    Move = 15,
    Photo = 16,
    Marshmallow = 17,
    Bellows = 18,
    Kindling = 19,
    Out = 20,
    Tinder = 21,
    Build = 22,
    Help = 23,
    Share = 24,
}

pub const ATLAS: u32 = 1024;
const FONT: &[u8] = include_bytes!("../assets/nunito-bold.ttf");

struct Glyph {
    uv: [f32; 4],
    w: f32,
    h: f32,
    xmin: f32,
    ymin: f32,
    advance: f32,
}

/// Glyphs drawn into an atlas as they are first needed.
pub struct Font {
    font: fontdue::Font,
    glyphs: HashMap<(char, u16), Glyph>,
    pub pixels: Vec<u8>,
    pub dirty: bool,
    pen: (u32, u32),
    row_h: u32,
}

impl Font {
    fn new() -> Font {
        Font {
            font: fontdue::Font::from_bytes(FONT, fontdue::FontSettings::default()).expect("font"),
            glyphs: HashMap::new(),
            pixels: vec![0; (ATLAS * ATLAS) as usize],
            dirty: true,
            pen: (1, 1),
            row_h: 0,
        }
    }

    fn glyph(&mut self, ch: char, px: f32) -> &Glyph {
        let key = (ch, (px * 2.0).round() as u16);
        if !self.glyphs.contains_key(&key) {
            let (m, bitmap) = self.font.rasterize(ch, key.1 as f32 / 2.0);
            let (w, h) = (m.width as u32, m.height as u32);
            if self.pen.0 + w + 1 >= ATLAS {
                self.pen = (1, self.pen.1 + self.row_h + 1);
                self.row_h = 0;
            }
            if self.pen.1 + h + 1 >= ATLAS {
                // Full: start over (rare; everything is redrawn on the next frame).
                self.glyphs.clear();
                self.pixels.fill(0);
                self.pen = (1, 1);
                self.row_h = 0;
            }
            let (x0, y0) = self.pen;
            for y in 0..h {
                for x in 0..w {
                    self.pixels[((y0 + y) * ATLAS + x0 + x) as usize] =
                        bitmap[(y * w + x) as usize];
                }
            }
            self.pen.0 += w + 1;
            self.row_h = self.row_h.max(h);
            self.dirty = true;
            let a = ATLAS as f32;
            self.glyphs.insert(
                key,
                Glyph {
                    uv: [
                        x0 as f32 / a,
                        y0 as f32 / a,
                        (x0 + w) as f32 / a,
                        (y0 + h) as f32 / a,
                    ],
                    w: w as f32,
                    h: h as f32,
                    xmin: m.xmin as f32,
                    ymin: m.ymin as f32,
                    advance: m.advance_width,
                },
            );
        }
        &self.glyphs[&key]
    }

    pub fn width(&mut self, text: &str, px: f32) -> f32 {
        text.chars().map(|c| self.glyph(c, px).advance).sum()
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    pub fn new(x: f32, y: f32, w: f32, h: f32) -> Rect {
        Rect { x, y, w, h }
    }

    pub fn contains(&self, p: Vec2) -> bool {
        p.x >= self.x && p.y >= self.y && p.x <= self.x + self.w && p.y <= self.y + self.h
    }

    pub fn center(&self) -> Vec2 {
        Vec2::new(self.x + self.w * 0.5, self.y + self.h * 0.5)
    }

    pub fn shrink(&self, by: f32) -> Rect {
        Rect::new(
            self.x + by,
            self.y + by,
            self.w - by * 2.0,
            self.h - by * 2.0,
        )
    }
}

/// Warm, cozy colors for the interface.
pub mod colors {
    pub const CARD: [f32; 4] = [0.13, 0.085, 0.06, 0.86];
    pub const CARD_EDGE: [f32; 4] = [0.95, 0.72, 0.45, 0.16];
    pub const BUTTON: [f32; 4] = [0.24, 0.155, 0.10, 0.92];
    pub const BUTTON_HOT: [f32; 4] = [0.36, 0.22, 0.13, 0.96];
    pub const SELECTED: [f32; 4] = [0.86, 0.52, 0.22, 0.95];
    pub const TEXT: [f32; 4] = [0.97, 0.90, 0.80, 1.0];
    pub const TEXT_DIM: [f32; 4] = [0.85, 0.74, 0.62, 0.8];
    pub const ICON: [f32; 4] = [1.0, 0.84, 0.62, 1.0];
}

pub struct Ui {
    pub font: Font,
    pub quads: Vec<UiQuad>,
    /// Screen size in pixels and pixels per point (device scale).
    pub size: Vec2,
    pub scale: f32,
    pointer: Option<Vec2>,
    down: bool,
    pressed: bool,
    released: bool,
    /// What a press started on, so a drag off a button does not click it.
    active: Option<u64>,
    /// Whether the pointer is over something of ours (so the scene ignores it).
    pub over: bool,
    /// How shown the interface is, 0 hidden to 1.
    pub shown: f32,
    /// Seconds since the pointer last moved or pressed.
    pub idle: f32,
    alpha: f32,
    /// What took presses this frame and last (so a press can be told apart before the
    /// next frame is drawn).
    rects: Vec<Rect>,
    prev_rects: Vec<Rect>,
}

impl Ui {
    pub fn new() -> Ui {
        Ui {
            font: Font::new(),
            quads: Vec::new(),
            size: Vec2::new(1280.0, 720.0),
            scale: 1.0,
            pointer: None,
            down: false,
            pressed: false,
            released: false,
            active: None,
            over: false,
            shown: 0.0,
            idle: 100.0,
            alpha: 1.0,
            rects: Vec::new(),
            prev_rects: Vec::new(),
        }
    }

    pub fn pointer_move(&mut self, p: Vec2) {
        if self.pointer.is_none_or(|q| (q - p).length() > 1.0) {
            self.idle = 0.0;
        }
        self.pointer = Some(p);
    }

    pub fn pointer_down(&mut self, p: Vec2) {
        self.pointer = Some(p);
        self.down = true;
        self.pressed = true;
        self.idle = 0.0;
    }

    pub fn pointer_up(&mut self, p: Vec2) {
        self.pointer = Some(p);
        self.down = false;
        self.released = true;
    }

    /// The pointer left (a touch ended): nothing is hovered.
    pub fn pointer_leave(&mut self) {
        self.pointer = None;
    }

    pub fn pointer(&self) -> Option<Vec2> {
        self.pointer
    }

    pub fn pressed(&self) -> bool {
        self.pressed
    }

    pub fn released(&self) -> bool {
        self.released
    }

    pub fn is_down(&self) -> bool {
        self.down
    }

    /// Starts a frame of interface.
    pub fn begin(&mut self, size: Vec2, scale: f32, dt: f32, want_shown: bool) {
        self.size = size;
        self.scale = scale;
        self.quads.clear();
        self.over = false;
        self.idle += dt;
        let target = if want_shown { 1.0 } else { 0.0 };
        self.shown += (target - self.shown) * (dt * 6.0).min(1.0);
        if (self.shown - target).abs() < 0.01 {
            self.shown = target;
        }
        self.alpha = self.shown;
    }

    /// Whether a point is on the interface, as last drawn.
    pub fn over_at(&self, p: Vec2) -> bool {
        self.shown > 0.3 && self.prev_rects.iter().any(|r| r.contains(p))
    }

    /// Ends the frame: clears this frame's presses and releases.
    pub fn end(&mut self) {
        self.prev_rects = std::mem::take(&mut self.rects);
        self.pressed = false;
        if self.released {
            self.active = None;
        }
        self.released = false;
    }

    /// A size in points as pixels.
    pub fn px(&self, pt: f32) -> f32 {
        pt * self.scale
    }

    fn color(&self, c: [f32; 4]) -> [f32; 4] {
        [c[0], c[1], c[2], c[3] * self.alpha]
    }

    pub fn rect(&mut self, r: Rect, radius: f32, color: [f32; 4]) {
        let c = self.color(color);
        self.quads.push(UiQuad {
            rect: [r.x, r.y, r.w, r.h],
            color: c,
            style: [radius, 0.0, 0.0, 1.0],
            uv: [0.0; 4],
        });
    }

    /// A soft shadow under a card.
    pub fn shadow(&mut self, r: Rect, radius: f32) {
        let s = self.px(14.0);
        let c = self.color([0.0, 0.0, 0.0, 0.35]);
        self.quads.push(UiQuad {
            rect: [r.x - s * 0.5, r.y - s * 0.2, r.w + s, r.h + s],
            color: c,
            style: [radius + s * 0.5, 0.0, 0.0, s],
            uv: [0.0; 4],
        });
    }

    pub fn icon(&mut self, r: Rect, icon: Icon, color: [f32; 4]) {
        let c = self.color(color);
        self.quads.push(UiQuad {
            rect: [r.x, r.y, r.w, r.h],
            color: c,
            style: [0.0, 2.0, icon as u32 as f32, 0.0],
            uv: [0.0; 4],
        });
    }

    /// Text with its top left at `at`, `size` points tall. Returns its width in pixels.
    pub fn text(&mut self, at: Vec2, size: f32, color: [f32; 4], text: &str) -> f32 {
        let px = self.px(size);
        let c = self.color(color);
        let mut x = at.x;
        let baseline = at.y + px * 0.92;
        for ch in text.chars() {
            let g = self.font.glyph(ch, px);
            if g.w > 0.0 {
                self.quads.push(UiQuad {
                    rect: [
                        (x + g.xmin).round(),
                        (baseline - g.h - g.ymin).round(),
                        g.w,
                        g.h,
                    ],
                    color: c,
                    style: [0.0, 1.0, 0.0, 0.0],
                    uv: g.uv,
                });
            }
            x += g.advance;
        }
        x - at.x
    }

    pub fn text_width(&mut self, text: &str, size: f32) -> f32 {
        let px = self.px(size);
        self.font.width(text, px)
    }

    /// Text centered in a rect.
    pub fn text_centered(&mut self, r: Rect, size: f32, color: [f32; 4], text: &str) {
        let w = self.text_width(text, size);
        let px = self.px(size);
        self.text(
            Vec2::new(r.x + (r.w - w) * 0.5, r.y + (r.h - px * 1.15) * 0.5),
            size,
            color,
            text,
        );
    }

    /// Wrapped text inside a width. Returns the height used.
    pub fn text_wrapped(
        &mut self,
        at: Vec2,
        width: f32,
        size: f32,
        color: [f32; 4],
        text: &str,
    ) -> f32 {
        let px = self.px(size);
        let line_h = px * 1.3;
        let mut y = at.y;
        let mut line = String::new();
        for word in text.split_whitespace() {
            let trial = if line.is_empty() {
                word.to_string()
            } else {
                format!("{line} {word}")
            };
            if self.text_width(&trial, size) > width && !line.is_empty() {
                self.text(Vec2::new(at.x, y), size, color, &line);
                y += line_h;
                line = word.to_string();
            } else {
                line = trial;
            }
        }
        if !line.is_empty() {
            self.text(Vec2::new(at.x, y), size, color, &line);
            y += line_h;
        }
        y - at.y
    }

    /// Marks an area as ours so taps there do not reach the fire.
    pub fn claim(&mut self, r: Rect) {
        self.rects.push(r);
        if self.shown > 0.3 && self.pointer.is_some_and(|p| r.contains(p)) {
            self.over = true;
        }
    }

    /// The press and release logic of something clickable. Returns (hot, clicked).
    fn interact(&mut self, id: u64, r: Rect) -> (bool, bool) {
        self.rects.push(r);
        if self.shown < 0.5 {
            return (false, false);
        }
        let inside = self.pointer.is_some_and(|p| r.contains(p));
        if inside {
            self.over = true;
        }
        if inside && self.pressed {
            self.active = Some(id);
        }
        let clicked = inside && self.released && self.active == Some(id);
        (inside, clicked)
    }

    /// A round button with an icon and a small label under it.
    pub fn round_button(
        &mut self,
        id: u64,
        center: Vec2,
        radius: f32,
        icon: Icon,
        label: &str,
        lit: bool,
    ) -> bool {
        let r = Rect::new(
            center.x - radius,
            center.y - radius,
            radius * 2.0,
            radius * 2.0,
        );
        let (hot, clicked) = self.interact(id, r);
        let bg = if lit {
            colors::SELECTED
        } else if hot {
            colors::BUTTON_HOT
        } else {
            colors::BUTTON
        };
        self.shadow(r, radius);
        self.rect(r, radius, bg);
        let ir = r.shrink(radius * 0.52);
        let ic = if lit {
            [0.2, 0.1, 0.05, 1.0]
        } else {
            colors::ICON
        };
        self.icon(ir, icon, ic);
        if !label.is_empty() {
            let size = 11.5;
            let w = self.text_width(label, size);
            self.text(
                Vec2::new(center.x - w * 0.5, center.y + radius + self.px(4.0)),
                size,
                colors::TEXT_DIM,
                label,
            );
        }
        clicked
    }

    /// A pill shaped choice. Returns true when tapped.
    pub fn chip(&mut self, id: u64, r: Rect, label: &str, selected: bool) -> bool {
        let (hot, clicked) = self.interact(id, r);
        let bg = if selected {
            colors::SELECTED
        } else if hot {
            colors::BUTTON_HOT
        } else {
            colors::BUTTON
        };
        self.rect(r, r.h * 0.5, bg);
        let tc = if selected {
            [0.18, 0.09, 0.04, 1.0]
        } else {
            colors::TEXT
        };
        self.text_centered(r, 14.0, tc, label);
        clicked
    }

    /// A wide button with a label, and an optional icon on its left.
    pub fn button(
        &mut self,
        id: u64,
        r: Rect,
        label: &str,
        icon: Option<Icon>,
        strong: bool,
    ) -> bool {
        self.button_ex(id, r, label, icon, strong, true)
    }

    /// A button that may be off (drawn faint, not pressable).
    pub fn button_ex(
        &mut self,
        id: u64,
        r: Rect,
        label: &str,
        icon: Option<Icon>,
        strong: bool,
        enabled: bool,
    ) -> bool {
        let (hot, clicked) = self.interact(id, r);
        let (hot, clicked) = (hot && enabled, clicked && enabled);
        let keep = self.alpha;
        if !enabled {
            self.alpha *= 0.45;
        }
        let bg = if strong {
            if hot {
                [0.95, 0.6, 0.27, 1.0]
            } else {
                colors::SELECTED
            }
        } else if hot {
            colors::BUTTON_HOT
        } else {
            colors::BUTTON
        };
        self.rect(r, self.px(12.0), bg);
        let tc = if strong {
            [0.18, 0.09, 0.04, 1.0]
        } else {
            colors::TEXT
        };
        match icon {
            Some(ic) => {
                let s = r.h * 0.5;
                self.icon(Rect::new(r.x + r.h * 0.3, r.y + r.h * 0.25, s, s), ic, tc);
                let label_r = Rect::new(r.x + r.h * 0.6, r.y, r.w - r.h * 0.6, r.h);
                self.text_centered(label_r, 15.0, tc, label);
            }
            None => self.text_centered(r, 15.0, tc, label),
        }
        self.alpha = keep;
        clicked
    }

    /// A square tile: an icon above a short label. Returns true when tapped.
    pub fn tile(
        &mut self,
        id: u64,
        r: Rect,
        icon: Icon,
        label: &str,
        lit: bool,
        enabled: bool,
    ) -> bool {
        let (hot, clicked) = self.interact(id, r);
        let (hot, clicked) = (hot && enabled, clicked && enabled);
        let keep = self.alpha;
        if !enabled {
            self.alpha *= 0.4;
        }
        let bg = if lit {
            colors::SELECTED
        } else if hot {
            colors::BUTTON_HOT
        } else {
            colors::BUTTON
        };
        self.rect(r, self.px(12.0), bg);
        let fg = if lit {
            [0.18, 0.09, 0.04, 1.0]
        } else {
            colors::ICON
        };
        let s = (r.h * 0.42).min(r.w * 0.5);
        self.icon(
            Rect::new(r.x + (r.w - s) * 0.5, r.y + r.h * 0.12, s, s),
            icon,
            fg,
        );
        let tc = if lit { fg } else { colors::TEXT };
        self.text_centered(
            Rect::new(r.x, r.y + r.h * 0.56, r.w, r.h * 0.4),
            12.5,
            tc,
            label,
        );
        self.alpha = keep;
        clicked
    }

    /// A small round button with just an icon.
    pub fn icon_button(&mut self, id: u64, center: Vec2, radius: f32, icon: Icon) -> bool {
        let r = Rect::new(
            center.x - radius,
            center.y - radius,
            radius * 2.0,
            radius * 2.0,
        );
        let (hot, clicked) = self.interact(id, r);
        self.rect(
            r,
            radius,
            if hot {
                colors::BUTTON_HOT
            } else {
                colors::BUTTON
            },
        );
        self.icon(r.shrink(radius * 0.5), icon, colors::ICON);
        clicked
    }

    /// A slider from 0 to 1. Returns the new value while being dragged.
    pub fn slider(&mut self, id: u64, r: Rect, value: f32) -> Option<f32> {
        let (_, _) = self.interact(id, r);
        let track = Rect::new(r.x, r.y + r.h * 0.5 - self.px(3.0), r.w, self.px(6.0));
        self.rect(track, self.px(3.0), colors::BUTTON_HOT);
        let fill = Rect::new(track.x, track.y, track.w * value.clamp(0.0, 1.0), track.h);
        self.rect(fill, self.px(3.0), colors::SELECTED);
        let knob = self.px(11.0);
        let kx = r.x + r.w * value.clamp(0.0, 1.0);
        self.rect(
            Rect::new(kx - knob, r.y + r.h * 0.5 - knob, knob * 2.0, knob * 2.0),
            knob,
            colors::TEXT,
        );
        if self.active == Some(id) && self.down {
            let p = self.pointer?;
            return Some(((p.x - r.x) / r.w).clamp(0.0, 1.0));
        }
        None
    }

    /// A card: shadow, warm translucent body and a faint edge.
    pub fn card(&mut self, r: Rect) {
        let radius = self.px(18.0);
        self.shadow(r, radius);
        self.rect(r.shrink(-1.0), radius + 1.0, colors::CARD_EDGE);
        self.rect(r, radius, colors::CARD);
        self.claim(r);
    }
}

impl Default for Ui {
    fn default() -> Ui {
        Ui::new()
    }
}

/// A stable id from a name and a number.
pub fn id(name: &str, n: u32) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in name.bytes() {
        h ^= b as u64;
        h = h.wrapping_mul(0x1000_0000_01b3);
    }
    h ^ (n as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15)
}
